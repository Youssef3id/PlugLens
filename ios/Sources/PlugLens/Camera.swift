import AVFoundation
import CoreMotion
import VideoToolbox

/// Captures one of the cameras and compresses it as HEVC, or as H.264 on phones without an HEVC encoder.
final class Camera: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate {
    struct Frame {
        var data: Data
        var isKeyframe: Bool
        var timestampUs: UInt64
    }

    private struct Failure: LocalizedError {
        var errorDescription: String?
        init(_ text: String) { errorDescription = text }
    }

    private struct Mode: Equatable {
        var resolution: String
        var fps: Int

        var size: CMVideoDimensions {
            switch resolution {
            case "4k": .init(width: 3840, height: 2160)
            case "720p": .init(width: 1280, height: 720)
            default: .init(width: 1920, height: 1080)
            }
        }

        static let all = ["720p", "1080p", "4k"].flatMap { name in
            [24, 30, 60].map { Mode(resolution: name, fps: $0) }
        }
        static let fallback = Mode(resolution: "1080p", fps: 30)
    }

    private static let stabilizations: [(id: String, mode: AVCaptureVideoStabilizationMode)] = [
        ("off", .off), ("standard", .standard), ("cinematic", .cinematic),
    ]
    private static let lenses: [(id: String, name: String, type: AVCaptureDevice.DeviceType, position: AVCaptureDevice.Position)] = [
        ("ultrawide", "Ultra wide", .builtInUltraWideCamera, .back),
        ("wide", "Main", .builtInWideAngleCamera, .back),
        ("tele", "Telephoto", .builtInTelephotoCamera, .back),
        ("front", "Front", .builtInWideAngleCamera, .front),
    ]

    /// Owns `session`, `device` and the settings; starting it blocks, so it is separate from `videoQueue`.
    private let sessionQueue = DispatchQueue(label: "pluglens.session")
    /// Owns `encoder`, `onFrame` and `needsKeyframe`.
    private let videoQueue = DispatchQueue(label: "pluglens.video", qos: .userInteractive)

    /// Shared with the preview on the phone's screen.
    let session = AVCaptureSession()
    /// Called with the camera in use, or nil when it stops. Set once, before `start`.
    var onDevice: ((AVCaptureDevice?) -> Void)?
    private let output = AVCaptureVideoDataOutput()
    /// An `AVCaptureDevice.RotationCoordinator`, which needs iOS 17.
    private var rotation: AnyObject?
    private var rotationObserver: NSKeyValueObservation?
    /// Tells which way is down before iOS 17. Unlike the screen, it ignores the rotation lock.
    private let motion = CMMotionManager()
    private var side = AVCaptureVideoOrientation.landscapeRight

    private var device: AVCaptureDevice?
    private var lens = ""
    private var mode = Mode.fallback
    /// The modes of the current lens; looking them up is too slow to repeat for every report.
    private var modes: [Mode] = []
    private var settings = CameraSettings()
    /// What the device was last told; nil means everything must be sent again.
    private var applied: CameraSettings?
    private var onInfo: ((CameraInfo) -> Void)?
    private var infoTimer: DispatchSourceTimer?

    private var encoder: VTCompressionSession?
    private var onFrame: ((Frame) -> Void)?
    private var needsKeyframe = false
    private var paused = false
    /// The most the connection can take, in bits per second. Owned by `sessionQueue`.
    private var bitrateLimit = Int.max

    /// The callbacks are called on private queues.
    func start(onFrame: @escaping (Frame) -> Void, onInfo: @escaping (CameraInfo) -> Void,
               onError: @escaping (String) -> Void) {
        AVCaptureDevice.requestAccess(for: .video) { [self] allowed in
            guard allowed else {
                return onError("Camera access is off. Turn it on in Settings, under PlugLens.")
            }
            sessionQueue.async { [self] in
                do {
                    if session.outputs.isEmpty { try configure() }
                    try selectCamera()
                    try replaceEncoder()
                    videoQueue.sync {
                        self.onFrame = onFrame
                        paused = false
                    }
                    if !session.isRunning { session.startRunning() }
                    self.onInfo = onInfo
                    // Stopping the session turns the torch off, so send everything again.
                    applied = nil
                    applyControls()
                    onDevice?(device)
                    startInfoTimer()
                    if #unavailable(iOS 17) { watchTilt() }
                } catch {
                    onError("Camera problem: \(error.localizedDescription)")
                }
            }
        }
    }

    func stop() {
        sessionQueue.async { [self] in
            infoTimer?.cancel()
            infoTimer = nil
            motion.stopAccelerometerUpdates()
            onInfo = nil
            if session.isRunning { session.stopRunning() }
            onDevice?(nil)
            videoQueue.sync {
                onFrame = nil
                closeEncoder()
            }
        }
    }

    func apply(_ new: CameraSettings) {
        sessionQueue.async { [self] in
            settings = new
            guard session.isRunning else { return }
            if (try? selectCamera()) == true { try? replaceEncoder() }
            applyControls()
            onDevice?(device)
        }
    }

    /// Skips new pictures until the connection has caught up. They are never encoded, so the
    /// ones that follow still fit together.
    func pause(_ on: Bool) {
        videoQueue.async { self.paused = on }
    }

    func limitBitrate(_ limit: Int) {
        sessionQueue.async { [self] in
            bitrateLimit = limit
            sendBitrate()
        }
    }

    private var bitrate: Int { min(Self.bitrate(settings), bitrateLimit) }

    private func sendBitrate() {
        let wanted = bitrate
        videoQueue.async { [self] in
            guard let encoder else { return }
            Self.setBitrate(wanted, on: encoder)
        }
    }

    private static func setBitrate(_ bitrate: Int, on encoder: VTCompressionSession) {
        VTSessionSetProperty(encoder, key: kVTCompressionPropertyKey_AverageBitRate, value: bitrate as CFNumber)
        // Limits bursts: at most 1.5 times the average in any quarter of a second.
        let burst = [bitrate / 8 * 3 / 8, 0.25] as [Any]
        VTSessionSetProperty(encoder, key: kVTCompressionPropertyKey_DataRateLimits, value: burst as CFArray)
    }

    /// Makes the next frame decodable without earlier ones.
    func requestKeyframe() {
        videoQueue.async { self.needsKeyframe = true }
    }

    // MARK: Capture

    private func configure() throws {
        session.beginConfiguration()
        defer { session.commitConfiguration() }
        session.automaticallyConfiguresCaptureDeviceForWideColor = false
        guard session.canAddOutput(output) else { throw Failure("no video output") }

        output.videoSettings = [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        ]
        output.alwaysDiscardsLateVideoFrames = true
        output.setSampleBufferDelegate(self, queue: videoQueue)
        session.addOutput(output)
    }

    private static func device(for lens: String) -> AVCaptureDevice? {
        lenses.first { $0.id == lens }.flatMap { .default($0.type, for: .video, position: $0.position) }
    }

    /// Switches to the lens and mode in `settings`, or to the closest thing this phone has.
    /// Returns true if the mode changed, which needs a new encoder.
    @discardableResult
    private func selectCamera() throws -> Bool {
        try selectLens()
        guard let device else { return false }
        let asked = Mode(resolution: settings.resolution, fps: settings.fps)
        // Some old front cameras only have 720p.
        guard let wanted = [asked, .fallback, Mode(resolution: "720p", fps: 30)].first(where: modes.contains)
        else { throw Failure("this lens has no usable video mode") }
        guard let format = Self.format(for: wanted, on: device) else { return false }
        let duration = CMTime(value: 1, timescale: Int32(wanted.fps))
        // `Recorder` uses the same device and resets the frame rate.
        guard wanted != mode || device.activeFormat != format || device.activeVideoMinFrameDuration != duration
        else { return false }

        session.beginConfiguration()
        defer { session.commitConfiguration() }
        try device.lockForConfiguration()
        defer { device.unlockForConfiguration() }
        device.activeFormat = format
        // Plain Rec. 709 colour, which is what webcam apps expect.
        if format.supportedColorSpaces.contains(.sRGB) { device.activeColorSpace = .sRGB }
        device.activeVideoMinFrameDuration = duration
        device.activeVideoMaxFrameDuration = duration
        mode = wanted
        applied = nil
        return true
    }

    /// 8-bit formats only, because that is what the encoder and the webcam use.
    private static func format(for mode: Mode, on device: AVCaptureDevice) -> AVCaptureDevice.Format? {
        let fitting = device.formats.filter { format in
            let size = CMVideoFormatDescriptionGetDimensions(format.formatDescription)
            return size.width == mode.size.width && size.height == mode.size.height
                && CMFormatDescriptionGetMediaSubType(format.formatDescription)
                    == kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
                && format.videoSupportedFrameRateRanges.contains {
                    $0.minFrameRate <= Double(mode.fps) && $0.maxFrameRate >= Double(mode.fps)
                }
        }
        // Formats made for slow motion have a worse picture, so take the slowest that fits.
        func top(_ format: AVCaptureDevice.Format) -> Double {
            format.videoSupportedFrameRateRanges.map(\.maxFrameRate).max() ?? 0
        }
        return fitting.min { top($0) < top($1) }
    }

    /// An unknown lens falls back to the main one.
    private func selectLens() throws {
        let wanted = Self.device(for: settings.lens) == nil ? "wide" : settings.lens
        guard wanted != lens || device == nil else { return }
        guard let device = Self.device(for: wanted) else { throw Failure("no camera found") }
        let input = try AVCaptureDeviceInput(device: device)

        session.beginConfiguration()
        defer { session.commitConfiguration() }
        let old = session.inputs
        old.forEach(session.removeInput)
        guard session.canAddInput(input) else {
            old.filter(session.canAddInput).forEach(session.addInput)
            throw Failure("this lens is not available")
        }
        session.addInput(input)
        self.device = device
        lens = wanted
        modes = Mode.all.filter { Self.format(for: $0, on: device) != nil }
        applied = nil

        guard #available(iOS 17, *) else { return turn(to: side) }
        let coordinator = AVCaptureDevice.RotationCoordinator(device: device, previewLayer: nil)
        rotation = coordinator
        rotationObserver = coordinator.observe(
            \.videoRotationAngleForHorizonLevelCapture, options: [.initial, .new]
        ) { [weak self] coordinator, _ in
            let angle = coordinator.videoRotationAngleForHorizonLevelCapture
            self?.sessionQueue.async { self?.rotate(to: angle) }
        }
    }

    // MARK: Controls

    /// Sends only what changed. AVFoundation raises an exception for values out of range,
    /// so everything is clamped to what this lens allows.
    private func applyControls() {
        guard let device, (try? device.lockForConfiguration()) != nil else { return }
        defer { device.unlockForConfiguration() }
        let s = settings
        let old = applied
        applied = s
        func changed<T: Equatable>(_ key: KeyPath<CameraSettings, T>) -> Bool {
            old.map { $0[keyPath: key] != s[keyPath: key] } ?? true
        }

        if changed(\.zoom) {
            device.videoZoomFactor = min(max(s.zoom, device.minAvailableVideoZoomFactor), Self.maxZoom(device))
        }
        if changed(\.autoFocus) || (!s.autoFocus && changed(\.focus)) {
            if s.autoFocus {
                if device.isFocusModeSupported(.continuousAutoFocus) { device.focusMode = .continuousAutoFocus }
            } else if device.isLockingFocusWithCustomLensPositionSupported {
                device.setFocusModeLocked(lensPosition: Float(min(max(s.focus, 0), 1)))
            }
        }
        if changed(\.autoExposure) || (!s.autoExposure && (changed(\.iso) || changed(\.shutterUs))) {
            if s.autoExposure {
                if device.isExposureModeSupported(.continuousAutoExposure) {
                    device.exposureMode = .continuousAutoExposure
                }
            } else if device.isExposureModeSupported(.custom) {
                let (shortest, longest) = shutterRange(device)
                let format = device.activeFormat
                device.setExposureModeCustom(
                    duration: CMTime(seconds: min(max(s.shutterUs / 1e6, shortest), longest),
                                     preferredTimescale: 1_000_000_000),
                    iso: min(max(Float(s.iso), format.minISO), format.maxISO))
            }
        }
        if changed(\.stabilization), let connection = output.connection(with: .video),
           connection.isVideoStabilizationSupported {
            let wanted = Self.stabilizations.first { $0.id == s.stabilization }?.mode ?? .off
            let works = wanted == .off || device.activeFormat.isVideoStabilizationModeSupported(wanted)
            connection.preferredVideoStabilizationMode = works ? wanted : .off
        }
        if changed(\.hdr), device.activeFormat.isVideoHDRSupported {
            device.automaticallyAdjustsVideoHDREnabled = false
            device.isVideoHDREnabled = s.hdr
        }
        if changed(\.exposureBias) {
            device.setExposureTargetBias(
                min(max(Float(s.exposureBias), device.minExposureTargetBias), device.maxExposureTargetBias))
        }
        if changed(\.autoWhiteBalance) || (!s.autoWhiteBalance && (changed(\.temperature) || changed(\.tint))) {
            if s.autoWhiteBalance {
                if device.isWhiteBalanceModeSupported(.continuousAutoWhiteBalance) {
                    device.whiteBalanceMode = .continuousAutoWhiteBalance
                }
            } else if device.isLockingWhiteBalanceWithCustomDeviceGainsSupported {
                var gains = device.deviceWhiteBalanceGains(for: .init(
                    temperature: Float(min(max(s.temperature, 2500), 9000)),
                    tint: Float(min(max(s.tint, -100), 100))))
                let top = device.maxWhiteBalanceGain
                gains.redGain = min(max(gains.redGain, 1), top)
                gains.greenGain = min(max(gains.greenGain, 1), top)
                gains.blueGain = min(max(gains.blueGain, 1), top)
                device.setWhiteBalanceModeLocked(with: gains)
            }
        }
        if changed(\.torch), device.hasTorch {
            if s.torch <= 0 {
                device.torchMode = .off
            } else if device.isTorchAvailable {
                try? device.setTorchModeOn(level: Float(min(max(s.torch, 0.01), 1)))
            }
        }
        if changed(\.bitrateMbps) {
            sendBitrate()
        }
    }

    private static func bitrate(_ s: CameraSettings) -> Int {
        Int(min(max(s.bitrateMbps, 2), 120) * 1_000_000)
    }

    private static func maxZoom(_ device: AVCaptureDevice) -> CGFloat {
        min(device.maxAvailableVideoZoomFactor, 10)
    }

    /// Seconds. A shutter slower than one frame would lower the frame rate.
    private func shutterRange(_ device: AVCaptureDevice) -> (Double, Double) {
        let format = device.activeFormat
        return (format.minExposureDuration.seconds,
                min(format.maxExposureDuration.seconds, 1 / Double(mode.fps)))
    }

    private func startInfoTimer() {
        infoTimer?.cancel()
        let timer = DispatchSource.makeTimerSource(queue: sessionQueue)
        timer.schedule(deadline: .now(), repeating: .milliseconds(400))
        timer.setEventHandler { [weak self] in
            guard let self, let info = self.info() else { return }
            self.onInfo?(info)
        }
        infoTimer = timer
        timer.resume()
    }

    private func info() -> CameraInfo? {
        guard let device else { return nil }
        let format = device.activeFormat
        let (shortest, longest) = shutterRange(device)
        // Reading the colour raises an exception while the gains are still settling below 1.
        var gains = device.deviceWhiteBalanceGains
        let top = device.maxWhiteBalanceGain
        gains.redGain = min(max(gains.redGain, 1), top)
        gains.greenGain = min(max(gains.greenGain, 1), top)
        gains.blueGain = min(max(gains.blueGain, 1), top)
        let colour = device.temperatureAndTintValues(for: gains)
        return CameraInfo(
            lenses: Self.lenses.filter { Self.device(for: $0.id) != nil }.map { .init(id: $0.id, name: $0.name) },
            modes: modes.map { .init(resolution: $0.resolution, fps: $0.fps) },
            mode: .init(resolution: mode.resolution, fps: mode.fps),
            stabilizations: Self.stabilizations.filter {
                $0.mode == .off || format.isVideoStabilizationModeSupported($0.mode)
            }.map(\.id),
            canHdr: format.isVideoHDRSupported,
            lens: lens, maxZoom: Self.maxZoom(device),
            canFocus: device.isLockingFocusWithCustomLensPositionSupported,
            canSetWhiteBalance: device.isLockingWhiteBalanceWithCustomDeviceGainsSupported,
            hasTorch: device.hasTorch,
            minIso: Double(format.minISO), maxIso: Double(format.maxISO),
            minShutterUs: shortest * 1e6, maxShutterUs: longest * 1e6,
            minBias: Double(max(device.minExposureTargetBias, -4)),
            maxBias: Double(min(device.maxExposureTargetBias, 4)),
            focus: Double(device.lensPosition), iso: Double(device.iso),
            shutterUs: device.exposureDuration.seconds * 1e6,
            temperature: Double(colour.temperature), tint: Double(colour.tint),
            heat: ProcessInfo.processInfo.thermalState.rawValue,
            bitrateMbps: Double(bitrate) / 1_000_000)
    }

    /// The webcam is always landscape, so upright positions keep the last landscape one.
    @available(iOS 17, *)
    private func rotate(to angle: CGFloat) {
        guard angle == 0 || angle == 180, let connection = output.connection(with: .video),
              connection.isVideoRotationAngleSupported(angle) else { return }
        connection.videoRotationAngle = angle
    }

    /// The same as `rotate`, before iOS 17.
    private func turn(to new: AVCaptureVideoOrientation) {
        side = new
        guard let connection = output.connection(with: .video), connection.isVideoOrientationSupported,
              connection.videoOrientation != new else { return }
        connection.videoOrientation = new
    }

    private func watchTilt() {
        guard motion.isAccelerometerAvailable, !motion.isAccelerometerActive else { return }
        motion.accelerometerUpdateInterval = 0.3
        let queue = OperationQueue()
        queue.underlyingQueue = sessionQueue
        motion.startAccelerometerUpdates(to: queue) { [weak self] data, _ in
            // Between the two sides, such as upright or flat, keep the last one.
            guard let self, let x = data?.acceleration.x, abs(x) > 0.6 else { return }
            self.turn(to: x < 0 ? .landscapeRight : .landscapeLeft)
        }
    }

    func captureOutput(_: AVCaptureOutput, didOutput sample: CMSampleBuffer, from _: AVCaptureConnection) {
        guard !paused, let encoder, let onFrame, let image = CMSampleBufferGetImageBuffer(sample) else { return }
        let options = needsKeyframe ? [kVTEncodeFrameOptionKey_ForceKeyFrame: true] as CFDictionary : nil
        needsKeyframe = false
        VTCompressionSessionEncodeFrame(
            encoder, imageBuffer: image,
            presentationTimeStamp: CMSampleBufferGetPresentationTimeStamp(sample),
            duration: .invalid, frameProperties: options, infoFlagsOut: nil
        ) { status, _, encoded in
            guard status == noErr, let encoded, let frame = Self.frame(from: encoded) else { return }
            onFrame(frame)
        }
    }

    // MARK: Encoding

    /// The iPhone 6s, 6s Plus and first SE (all "iPhone8,x") have no HEVC encoder.
    static let usesHEVC: Bool = {
        if LinkServer.modelIdentifier().hasPrefix("iPhone8,") { return false }
        guard let test = try? makeEncoder(.fallback, bitrate: 10_000_000, hevc: true) else { return false }
        defer { VTCompressionSessionInvalidate(test) }
        return VTCompressionSessionPrepareToEncodeFrames(test) == noErr
    }()

    private func replaceEncoder() throws {
        let new = try Self.makeEncoder(mode, bitrate: bitrate, hevc: Self.usesHEVC)
        videoQueue.sync {
            closeEncoder()
            encoder = new
            needsKeyframe = true
        }
    }

    private static func makeEncoder(_ mode: Mode, bitrate: Int, hevc: Bool) throws -> VTCompressionSession {
        var created: VTCompressionSession?
        let status = VTCompressionSessionCreate(
            allocator: nil, width: mode.size.width, height: mode.size.height,
            codecType: hevc ? kCMVideoCodecType_HEVC : kCMVideoCodecType_H264,
            encoderSpecification: nil, imageBufferAttributes: nil, compressedDataAllocator: nil,
            outputCallback: nil, refcon: nil, compressionSessionOut: &created)
        guard status == noErr, let encoder = created else { throw Failure("encoder error \(status)") }
        let properties: [CFString: Any] = [
            kVTCompressionPropertyKey_RealTime: true,
            // Reordering would make the PC wait for later frames.
            kVTCompressionPropertyKey_AllowFrameReordering: false,
            kVTCompressionPropertyKey_ProfileLevel:
                hevc ? kVTProfileLevel_HEVC_Main_AutoLevel : kVTProfileLevel_H264_High_AutoLevel,
            kVTCompressionPropertyKey_ExpectedFrameRate: mode.fps,
            // Nothing gets lost on the way, so these large frames are rarely needed.
            kVTCompressionPropertyKey_MaxKeyFrameInterval: mode.fps * 10,
        ]
        let set = VTSessionSetProperties(encoder, propertyDictionary: properties as CFDictionary)
        guard set == noErr else { throw Failure("encoder setting error \(set)") }
        setBitrate(bitrate, on: encoder)
        return encoder
    }

    private func closeEncoder() {
        if let encoder { VTCompressionSessionInvalidate(encoder) }
        encoder = nil
    }

    /// Converts VideoToolbox output (length-prefixed units) to Annex B (start codes).
    private static func frame(from sample: CMSampleBuffer) -> Frame? {
        guard let format = CMSampleBufferGetFormatDescription(sample),
              let block = CMSampleBufferGetDataBuffer(sample),
              let units = try? block.dataBytes() else { return nil }
        let startCode: [UInt8] = [0, 0, 0, 1]
        let attachments = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false) as? [[CFString: Any]]
        let isKeyframe = !(attachments?.first?[kCMSampleAttachmentKey_NotSync] as? Bool ?? false)

        var out = Data(capacity: units.count + 256)
        if isKeyframe {
            let read = CMFormatDescriptionGetMediaSubType(format) == kCMVideoCodecType_HEVC
                ? CMVideoFormatDescriptionGetHEVCParameterSetAtIndex
                : CMVideoFormatDescriptionGetH264ParameterSetAtIndex
            var count = 0
            _ = read(format, 0, nil, nil, &count, nil)
            for i in 0..<count {
                var pointer: UnsafePointer<UInt8>?
                var size = 0
                guard read(format, i, &pointer, &size, nil, nil) == noErr, let pointer else { return nil }
                out.append(contentsOf: startCode)
                out.append(pointer, count: size)
            }
        }
        var i = units.startIndex
        while i + 4 <= units.endIndex {
            let length = units[i..<i + 4].reduce(0) { $0 << 8 | Int($1) }
            i += 4
            guard length <= units.endIndex - i else { return nil }
            out.append(contentsOf: startCode)
            out.append(units[i..<i + length])
            i += length
        }
        let seconds = CMSampleBufferGetPresentationTimeStamp(sample).seconds
        return Frame(data: out, isKeyframe: isKeyframe, timestampUs: UInt64(max(0, seconds) * 1_000_000))
    }
}

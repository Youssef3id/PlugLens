import AVFoundation
import Photos
import UIKit

/// Records video on the phone itself, for when there is no computer. It has its own capture
/// session, so `LinkServer` must be stopped while this one is in use.
final class Recorder: NSObject, ObservableObject, AVCaptureFileOutputRecordingDelegate {
    @Published private(set) var device: AVCaptureDevice?
    @Published private(set) var started: Date?
    /// False while the camera is starting, or a recording is starting, ending or being saved.
    @Published private(set) var ready = false
    @Published private(set) var message: String?
    /// Recordings that are not in Photos yet.
    @Published private(set) var unsaved: [URL] = []
    @Published private(set) var canUse4K = false
    @Published private(set) var torch = false

    let session = AVCaptureSession()
    private let output = AVCaptureMovieFileOutput()
    /// Owns `session`.
    private let queue = DispatchQueue(label: "pluglens.recorder")
    /// Owned by `queue`. A late answer to a permission question must not start the camera again.
    private var closed = false
    /// An `AVCaptureDevice.RotationCoordinator`, which needs iOS 17.
    private var level: AnyObject?

    /// Not the temporary folder, which the system may empty.
    private static let folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        .appendingPathComponent("Recordings", isDirectory: true)

    // MARK: Camera. Call everything on the main thread.

    func open(front: Bool, use4K: Bool) {
        findUnsaved()
        AVCaptureDevice.requestAccess(for: .video) { [weak self] video in
            guard video else {
                return self?.show("Camera access is off. Turn it on in Settings, under PlugLens.") ?? ()
            }
            AVCaptureDevice.requestAccess(for: .audio) { sound in
                if !sound { self?.show("Recording without sound. Allow the microphone in Settings, under PlugLens.") }
                self?.use(front: front, use4K: use4K, sound: sound)
            }
        }
    }

    func use(front: Bool, use4K: Bool) {
        use(front: front, use4K: use4K, sound: AVCaptureDevice.authorizationStatus(for: .audio) == .authorized)
    }

    private func use(front: Bool, use4K: Bool, sound: Bool) {
        DispatchQueue.main.async { self.ready = false }
        queue.async { [self] in
            guard !closed else { return }
            do {
                let camera = try configure(front: front, use4K: use4K, sound: sound)
                if !session.isRunning { session.startRunning() }
                let has4K = camera.supportsSessionPreset(.hd4K3840x2160)
                DispatchQueue.main.async { [self] in
                    device = camera
                    if #available(iOS 17, *) {
                        level = AVCaptureDevice.RotationCoordinator(device: camera, previewLayer: nil)
                    }
                    canUse4K = has4K
                    torch = false
                    ready = true
                }
            } catch {
                show("Camera problem: \(error.localizedDescription)")
            }
        }
    }

    private func configure(front: Bool, use4K: Bool, sound: Bool) throws -> AVCaptureDevice {
        guard let camera = AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: front ? .front : .back)
        else { throw CocoaError(.featureUnsupported) }
        let input = try AVCaptureDeviceInput(device: camera)

        session.beginConfiguration()
        defer { session.commitConfiguration() }
        session.automaticallyConfiguresCaptureDeviceForWideColor = false
        // The next camera may not support the last one's size.
        session.sessionPreset = .high
        session.inputs.forEach(session.removeInput)
        guard session.canAddInput(input) else { throw CocoaError(.featureUnsupported) }
        session.addInput(input)
        if sound, let microphone = AVCaptureDevice.default(for: .audio),
           let audio = try? AVCaptureDeviceInput(device: microphone), session.canAddInput(audio) {
            session.addInput(audio)
        }
        if session.outputs.isEmpty, session.canAddOutput(output) { session.addOutput(output) }
        let sizes: [AVCaptureSession.Preset] = use4K ? [.hd4K3840x2160, .hd1920x1080] : [.hd1920x1080]
        if let size = sizes.first(where: session.canSetSessionPreset) { session.sessionPreset = size }

        // The computer may have left manual settings behind.
        try camera.lockForConfiguration()
        defer { camera.unlockForConfiguration() }
        camera.videoZoomFactor = max(1, camera.minAvailableVideoZoomFactor)
        if camera.isFocusModeSupported(.continuousAutoFocus) { camera.focusMode = .continuousAutoFocus }
        if camera.isExposureModeSupported(.continuousAutoExposure) { camera.exposureMode = .continuousAutoExposure }
        camera.setExposureTargetBias(0)
        if camera.isWhiteBalanceModeSupported(.continuousAutoWhiteBalance) {
            camera.whiteBalanceMode = .continuousAutoWhiteBalance
        }
        return camera
    }

    /// Waits, so that the webcam can use the camera right after this.
    func close() {
        device = nil
        ready = false
        queue.sync {
            closed = true
            if output.isRecording { output.stopRecording() }
            if session.isRunning { session.stopRunning() }
        }
    }

    func toggleTorch() {
        guard let device, device.hasTorch, device.isTorchAvailable, (try? device.lockForConfiguration()) != nil else { return }
        device.torchMode = torch ? .off : .on
        device.unlockForConfiguration()
        torch.toggle()
    }

    // MARK: Recording

    func toggle(screen: UIInterfaceOrientation) {
        guard ready, device != nil else { return }
        ready = false
        if started != nil {
            queue.async { self.output.stopRecording() }
            return
        }
        message = nil
        var angle: CGFloat?
        if #available(iOS 17, *) {
            angle = (level as? AVCaptureDevice.RotationCoordinator)?.videoRotationAngleForHorizonLevelCapture
        }
        queue.async { [self, angle] in
            guard session.isRunning, let connection = output.connection(with: .video) else {
                return show("The camera is not running. Close this screen and open it again.", ready: true)
            }
            if #available(iOS 17, *) {
                if let angle, connection.isVideoRotationAngleSupported(angle) { connection.videoRotationAngle = angle }
            } else if let side = AVCaptureVideoOrientation(rawValue: screen.rawValue),
                      connection.isVideoOrientationSupported {
                connection.videoOrientation = side
            }
            if connection.isVideoStabilizationSupported { connection.preferredVideoStabilizationMode = .auto }
            try? FileManager.default.createDirectory(at: Self.folder, withIntermediateDirectories: true)
            let file = Self.folder.appendingPathComponent(UUID().uuidString + ".mov")
            output.startRecording(to: file, recordingDelegate: self)
        }
    }

    func fileOutput(_: AVCaptureFileOutput, didStartRecordingTo _: URL, from _: [AVCaptureConnection]) {
        DispatchQueue.main.async { [self] in
            started = Date()
            ready = true
        }
    }

    func fileOutput(_: AVCaptureFileOutput, didFinishRecordingTo file: URL, from _: [AVCaptureConnection], error: Error?) {
        // A full disk or a phone call also ends up here, usually with a good file.
        let failure = error as NSError?
        let usable = failure == nil || failure?.userInfo[AVErrorRecordingSuccessfullyFinishedKey] as? Bool == true
        if !usable { try? FileManager.default.removeItem(at: file) }
        DispatchQueue.main.async { [self] in
            started = nil
            ready = device != nil
            if let failure { message = "Recording stopped: \(failure.localizedDescription)" }
            findUnsaved()
            if usable { save() }
        }
    }

    // MARK: Saving

    private func findUnsaved() {
        let files = try? FileManager.default.contentsOfDirectory(at: Self.folder, includingPropertiesForKeys: nil)
        unsaved = files ?? []
    }

    /// Moves every finished recording to Photos. What fails stays, so it can be tried again.
    func save() {
        guard started == nil, !unsaved.isEmpty else { return }
        let files = unsaved
        let task = UIApplication.shared.beginBackgroundTask()
        PHPhotoLibrary.requestAuthorization(for: .addOnly) { [weak self] access in
            var problem: String?
            if access == .authorized || access == .limited {
                for file in files {
                    do {
                        try PHPhotoLibrary.shared().performChangesAndWait {
                            let options = PHAssetResourceCreationOptions()
                            options.shouldMoveFile = true
                            PHAssetCreationRequest.forAsset().addResource(with: .video, fileURL: file, options: options)
                        }
                    } catch {
                        problem = "Could not save to Photos: \(error.localizedDescription)"
                    }
                }
            } else {
                problem = "Allow Photos in Settings, under PlugLens, then tap Save."
            }
            DispatchQueue.main.async {
                if let self {
                    self.findUnsaved()
                    self.message = problem ?? "Saved to Photos"
                }
                UIApplication.shared.endBackgroundTask(task)
            }
        }
    }

    func deleteUnsaved() {
        guard started == nil else { return }
        unsaved.forEach { try? FileManager.default.removeItem(at: $0) }
        findUnsaved()
        message = nil
    }

    private func show(_ text: String, ready: Bool = false) {
        DispatchQueue.main.async { [self] in
            message = text
            if ready { self.ready = true }
        }
    }
}

import AVFoundation
import ImageIO
import Network
import ReplayKit
import UIKit

/// Sends the screen and its sound to the PC, the same way `LinkServer` sends the camera: the PC
/// calls over USB, and the phone calls the paired PC over Wi-Fi.
final class ScreenLink {
    /// Owns everything below.
    private let queue = DispatchQueue(label: "pluglens.screen", qos: .userInteractive)
    private var listener: NWListener?
    private var connection: NWConnection?
    private var wifi = false
    private let target = Pairing.load()
    private var timer: DispatchSourceTimer?
    private var ticks = 0

    /// The PC asked for video.
    private var sending = false
    private var wantsSound = false
    private var options = ShareOptions.load()
    /// `Flow` wants to know the bitrate and the frame rate.
    private var settings: CameraSettings {
        var s = CameraSettings()
        s.bitrateMbps = options.quality.mbps
        s.fps = options.smooth ? 60 : 30
        return s
    }
    private var flow = Flow()
    private var paused = false
    private var needsKeyframe = false
    private var compressor: Compressor?
    private var size = CMVideoDimensions(width: 0, height: 0)
    /// iOS only sends a picture when something moves, so the last one is kept to repeat it.
    private var picture: CVImageBuffer?
    private var turn: UInt16 = 0
    private var lastTime = CMTime.zero
    /// Sound handed to the network and not sent yet, in bytes.
    private var soundWaiting = 0

    private static let tick = 0.2

    func start() {
        SharingSignal.observe(.question) { SharingSignal.post(.on) }
        SharingSignal.observe(.changed) { [weak self] in
            self?.queue.async { self?.reload() }
        }
        SharingSignal.post(.on)
        queue.async { [self] in
            listen()
            let timer = DispatchSource.makeTimerSource(queue: queue)
            timer.schedule(deadline: .now() + Self.tick, repeating: Self.tick)
            timer.setEventHandler { [weak self] in self?.ticked() }
            self.timer = timer
            timer.resume()
        }
    }

    func stop() {
        queue.sync {
            timer?.cancel()
            listener?.cancel()
            listener = nil
            drop()
            picture = nil
        }
        SharingSignal.post(.off)
    }

    private func reload() {
        options = ShareOptions.load()
        flow.use(settings)
        compressor?.setBitrate(flow.bitrate)
        // A new one starts with a keyframe when the picture comes back.
        if !options.hasPicture { compressor = nil }
    }

    private func ticked() {
        ticks += 1
        // Give the cable two seconds to be first, then try the paired PC every two seconds.
        if connection == nil, ticks % 10 == 0 { dial() }
        guard sending else { return }
        if !options.hasPicture { sayNoPicture() } else if now().seconds - lastTime.seconds > Self.tick { compress() }
    }

    /// Tells the PC that there is only sound, and that the phone is still there when it is quiet.
    private func sayNoPicture() {
        connection?.send(content: Packet(kind: .audio).encoded(), completion: .contentProcessed { _ in })
    }

    private func now() -> CMTime { CMClockGetTime(CMClockGetHostTimeClock()) }

    // MARK: Connection

    private func listen() {
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let parameters = NWParameters(tls: nil, tcp: tcp)
        parameters.allowLocalEndpointReuse = true
        parameters.requiredLocalEndpoint = .hostPort(
            host: .ipv4(.loopback), port: NWEndpoint.Port(rawValue: Packet.screenPort)!)
        guard let new = try? NWListener(using: parameters) else { return }
        new.newConnectionHandler = { [weak self] in self?.accept($0) }
        listener = new
        new.start(queue: queue)
    }

    private func dial() {
        guard let target else { return }
        let new = target.connection(on: queue)
        accept(new, first: Packet(kind: .auth, payload: target.token).encoded())
        // Without an answer, make room for the next try.
        queue.asyncAfter(deadline: .now() + 7) { [weak self, weak new] in
            guard let self, let new, new === self.connection, new.state != .ready else { return }
            self.drop()
        }
    }

    private func drop() {
        connection?.cancel()
        connection = nil
        sending = false
        compressor = nil
        soundWaiting = 0
    }

    private func accept(_ new: NWConnection, first: Data = Data()) {
        drop()
        wifi = !first.isEmpty
        connection = new
        new.stateUpdateHandler = { [weak self, weak new] state in
            guard let self, let new, new === self.connection else { return }
            switch state {
            case .ready:
                let system = UIDevice.current
                let name = "\(Compressor.phoneModel), \(system.systemName) \(system.systemVersion)"
                let flags = Packet.acksFlag | Packet.screenFlag | (Compressor.usesHEVC ? 0 : Packet.h264Flag)
                let hello = Packet(kind: .hello, flags: flags, payload: Data(name.utf8))
                new.send(content: first + hello.encoded(), completion: .contentProcessed { _ in })
                self.readHeader(new)
            case .failed, .cancelled: self.drop()
            default: break
            }
        }
        new.start(queue: queue)
    }

    private func readHeader(_ c: NWConnection) {
        let n = Packet.headerLength
        c.receive(minimumIncompleteLength: n, maximumLength: n) { [weak self] data, _, _, _ in
            // The PC only sends small packets; refusing others protects the little memory there is.
            guard let self, let data, let header = Packet.parseHeader(data), header.length <= 64 * 1024
            else { return c.cancel() }
            guard header.length > 0 else { return self.handle(header, Data(), c) }
            c.receive(minimumIncompleteLength: header.length, maximumLength: header.length) { body, _, _, _ in
                guard let body, body.count == header.length else { return c.cancel() }
                self.handle(header, body, c)
            }
        }
    }

    private func handle(_ header: Packet.Header, _ payload: Data, _ c: NWConnection) {
        guard c === connection else { return }
        switch header.kind {
        case .start:
            flow = Flow(settings: settings, acks: header.flags & Packet.acksFlag != 0, wifi: wifi)
            wantsSound = header.flags & Packet.soundFlag != 0
            paused = false
            sending = true
            needsKeyframe = true
            compress()
        case .ack: if flow.acks { arrived(upTo: header.timestampUs) }
        case .ping:
            let pong = Packet(kind: .pong, flags: header.flags, timestampUs: header.timestampUs, payload: payload)
            c.send(content: pong.encoded(), completion: .contentProcessed { _ in })
        default: break
        }
        readHeader(c)
    }

    // MARK: Picture

    func video(_ sample: CMSampleBuffer) {
        guard let image = CMSampleBufferGetImageBuffer(sample) else { return }
        let key = RPVideoSampleOrientationKey as CFString
        let number = CMGetAttachment(sample, key: key, attachmentModeOut: nil) as? NSNumber
        let side = number.flatMap { CGImagePropertyOrientation(rawValue: $0.uint32Value) } ?? .up
        // Waiting keeps pictures from piling up in memory.
        queue.sync {
            picture = image
            turn = Self.turn(side)
            // The timer sends a skipped picture if no other one follows.
            if !options.smooth, now().seconds - lastTime.seconds < 0.028 { return }
            compress()
        }
    }

    /// Quarter turns clockwise that make the picture upright.
    private static func turn(_ side: CGImagePropertyOrientation) -> UInt16 {
        switch side {
        case .left, .leftMirrored: 1
        case .down, .downMirrored: 2
        case .right, .rightMirrored: 3
        default: 0
        }
    }

    private func compress() {
        guard sending, options.hasPicture, !paused, let picture, let c = connection else { return }
        let new = CMVideoDimensions(width: Int32(CVPixelBufferGetWidth(picture)),
                                    height: Int32(CVPixelBufferGetHeight(picture)))
        if compressor == nil || new.width != size.width || new.height != size.height {
            compressor = try? Compressor(size: new, fps: 60, bitrate: flow.bitrate)
            size = new
            needsKeyframe = true
        }
        // The time of sending, because a repeated picture has an old one of its own.
        let time = now()
        guard let compressor, time > lastTime else { return }
        lastTime = time
        let turn = turn << Packet.turnShift
        compressor.compress(picture, at: time, keyframe: needsKeyframe) { [weak self] frame in
            self?.queue.async { self?.send(frame, turn: turn, c) }
        }
        needsKeyframe = false
    }

    private func send(_ frame: Compressor.Frame, turn: UInt16, _ c: NWConnection) {
        guard c === connection else { return }
        flow.waiting.append(frame.timestampUs)
        adjust()
        let packet = Packet(kind: .video, flags: turn | (frame.isKeyframe ? Packet.keyframeFlag : 0),
                            timestampUs: frame.timestampUs, payload: frame.data)
        c.send(content: packet.encoded(), completion: .contentProcessed { [weak self] error in
            guard let self, c === self.connection else { return }
            if error != nil { return c.cancel() }
            if !self.flow.acks { self.arrived(upTo: frame.timestampUs) }
        })
    }

    private func arrived(upTo timestamp: UInt64) {
        flow.waiting.removeAll { $0 <= timestamp }
        adjust()
    }

    private func adjust() {
        let change = flow.update(now: ProcessInfo.processInfo.systemUptime)
        if let bitrate = change.bitrate { compressor?.setBitrate(bitrate) }
        if let paused = change.paused { self.paused = paused }
    }

    // MARK: Sound

    func sound(_ sample: CMSampleBuffer) {
        guard let format = CMSampleBufferGetFormatDescription(sample),
              let about = CMAudioFormatDescriptionGetStreamBasicDescription(format)?.pointee,
              about.mFormatID == kAudioFormatLinearPCM, about.mBitsPerChannel == 16,
              about.mFormatFlags & kAudioFormatFlagIsFloat == 0,
              about.mFormatFlags & kAudioFormatFlagIsNonInterleaved == 0 || about.mChannelsPerFrame == 1,
              (1...2).contains(about.mChannelsPerFrame),
              var samples = try? CMSampleBufferGetDataBuffer(sample)?.dataBytes() else { return }
        if about.mFormatFlags & kAudioFormatFlagIsBigEndian != 0 {
            samples.withUnsafeMutableBytes { raw in
                let numbers = raw.bindMemory(to: UInt16.self)
                for i in numbers.indices { numbers[i] = numbers[i].byteSwapped }
            }
        }
        let payload = withUnsafeBytes(of: UInt32(about.mSampleRate).bigEndian) { Data($0) } + samples
        let packet = Packet(kind: .audio, flags: UInt16(about.mChannelsPerFrame), payload: payload).encoded()
        queue.async { [self] in
            // On a stuck connection, losing sound is better than running out of memory.
            guard sending, wantsSound, options.hasSound, let c = connection, soundWaiting < 256 * 1024 else { return }
            soundWaiting += packet.count
            c.send(content: packet, completion: .contentProcessed { [weak self] _ in
                guard let self, c === self.connection else { return }
                self.soundWaiting -= packet.count
            })
        }
    }
}

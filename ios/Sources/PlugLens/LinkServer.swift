import AVFoundation
import Foundation
import Network
import UIKit

/// Talks to the PC. Over USB the PC connects to a port on the phone's loopback interface,
/// which nothing on Wi-Fi can reach. Over Wi-Fi the phone calls the PC whose code it scanned.
final class LinkServer: ObservableObject {
    @Published private(set) var status = "Starting…"
    @Published private(set) var dimmed = false
    /// The camera in use; nil while it is off.
    @Published private(set) var device: AVCaptureDevice?
    /// The PC to use over Wi-Fi; nil until its code is scanned.
    @Published private(set) var pairing = Pairing.load()
    var session: AVCaptureSession { camera.session }

    private let queue = DispatchQueue(label: "pluglens.link", qos: .userInteractive)
    private var listener: NWListener?
    private var connection: NWConnection?
    private var hello = Data()
    /// Copy of `pairing` for `queue`.
    private var target: Pairing?
    /// Whether `connection` goes over Wi-Fi.
    private var wifi = false
    private var dialTimer: DispatchSourceTimer?
    private let camera = Camera()
    private var flow = Flow()
    private var settings = CameraSettings()
    private var announced = false

    init() {
        camera.onDevice = { [weak self] device in
            DispatchQueue.main.async {
                guard let self, self.device !== device else { return }
                self.device = device
            }
        }
    }

    /// Call on the main thread. Safe to call again when the app returns to the foreground.
    func start() {
        let device = UIDevice.current
        let text = Data("\(Self.modelIdentifier()), \(device.systemName) \(device.systemVersion)".utf8)
        let known = pairing
        queue.async { [self] in
            hello = text
            target = known
            startDialing()
            connection?.cancel()
            connection = nil
            camera.stop()
            dim(false)
            listener?.cancel()
            listen()
        }
    }

    /// Call when the app leaves the screen. A paused app would still accept the PC's calls
    /// and never answer them, so it must stop listening first.
    func stop() {
        let task = UIApplication.shared.beginBackgroundTask()
        queue.async { [self] in
            dialTimer?.cancel()
            dialTimer = nil
            listener?.cancel()
            listener = nil
            connection?.cancel()
            connection = nil
            camera.stop()
            dim(false)
            // A moment for the system to really close them.
            queue.asyncAfter(deadline: .now() + 0.5) {
                DispatchQueue.main.async { UIApplication.shared.endBackgroundTask(task) }
            }
        }
    }

    /// Call on the main thread; nil forgets the PC.
    func pair(with new: Pairing?) {
        pairing = new
        if let new { new.save() } else { Pairing.forget() }
        queue.async { [self] in
            target = new
            if connection == nil { showWaiting() }
            if new != nil { dial() }
        }
    }

    private func startDialing() {
        dialTimer?.cancel()
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 0.5, repeating: 2)
        timer.setEventHandler { [weak self] in self?.dial() }
        dialTimer = timer
        timer.resume()
    }

    /// Calls the paired PC, unless there is a connection already.
    private func dial() {
        guard listener != nil, connection == nil, let target else { return }
        let new = target.connection(on: queue)
        accept(new, first: Packet(kind: .auth, payload: target.token).encoded())
        // Without an answer, make room for USB and for the next try.
        queue.asyncAfter(deadline: .now() + 7) { [weak self, weak new] in
            guard let self, let new, new === self.connection, new.state != .ready else { return }
            self.connection = nil
            new.cancel()
        }
    }

    private func listen() {
        do {
            let tcp = NWProtocolTCP.Options()
            tcp.noDelay = true
            let params = NWParameters(tls: nil, tcp: tcp)
            params.allowLocalEndpointReuse = true
            params.requiredLocalEndpoint = .hostPort(
                host: .ipv4(.loopback), port: NWEndpoint.Port(rawValue: Packet.port)!)
            let new = try NWListener(using: params)
            new.stateUpdateHandler = { [weak self] state in
                switch state {
                case .ready: self?.showWaiting()
                case .failed(let error): self?.show("Could not start: \(error.localizedDescription)")
                default: break
                }
            }
            new.newConnectionHandler = { [weak self] in self?.accept($0) }
            listener = new
            new.start(queue: queue)
        } catch {
            show("Could not start: \(error.localizedDescription)")
        }
    }

    /// `first` is sent before anything else.
    private func accept(_ new: NWConnection, first: Data = Data()) {
        wifi = !first.isEmpty
        if connection != nil { camera.stop() }
        connection?.cancel()
        connection = new
        new.stateUpdateHandler = { [weak self, weak new] state in
            guard let self, let new, new === self.connection else { return }
            switch state {
            case .ready:
                self.show("Connected")
                let flags = Packet.acksFlag | (Camera.usesHEVC ? 0 : Packet.h264Flag)
                new.send(content: first + Packet(kind: .hello, flags: flags, payload: self.hello).encoded(),
                         completion: .contentProcessed { _ in })
                self.readHeader(new)
            case .failed, .cancelled:
                self.connection = nil
                self.camera.stop()
                self.dim(false)
                self.showWaiting()
                // Changing the video mode reconnects, so be quick.
                self.queue.asyncAfter(deadline: .now() + 0.3) { [weak self] in self?.dial() }
            default: break
            }
        }
        new.start(queue: queue)
    }

    private func readHeader(_ c: NWConnection) {
        let n = Packet.headerLength
        c.receive(minimumIncompleteLength: n, maximumLength: n) { [weak self] data, _, _, _ in
            guard let self, let data, let header = Packet.parseHeader(data) else { return c.cancel() }
            guard header.length > 0 else { return self.handle(header, Data(), c) }
            c.receive(minimumIncompleteLength: header.length, maximumLength: header.length) { body, _, _, _ in
                guard let body, body.count == header.length else { return c.cancel() }
                self.handle(header, body, c)
            }
        }
    }

    private func handle(_ header: Packet.Header, _ payload: Data, _ c: NWConnection) {
        if header.kind == .start { startVideo(c, acks: header.flags & Packet.acksFlag != 0) }
        if header.kind == .ack, flow.acks { arrived(upTo: header.timestampUs) }
        if header.kind == .control, let new = try? JSONDecoder().decode(CameraSettings.self, from: payload) {
            settings = new
            flow.use(new)
            camera.limitBitrate(flow.bitrate)
            camera.apply(new)
            dim(new.dimScreen)
        }
        guard header.kind == .ping else { return readHeader(c) }
        let pong = Packet(kind: .pong, flags: header.flags, timestampUs: header.timestampUs, payload: payload)
        // Read the next packet only once this one is sent, so data cannot pile up in memory.
        c.send(content: pong.encoded(), completion: .contentProcessed { [weak self] error in
            if error == nil { self?.readHeader(c) } else { c.cancel() }
        })
    }

    private func startVideo(_ c: NWConnection, acks: Bool) {
        flow = Flow(settings: settings, acks: acks, wifi: wifi)
        camera.limitBitrate(flow.bitrate)
        announced = false
        show("Starting the camera…")
        camera.start(
            onFrame: { [weak self] frame in self?.queue.async { self?.send(frame, c) } },
            onInfo: { [weak self] info in
                self?.queue.async {
                    guard let self, c === self.connection, let json = try? JSONEncoder().encode(info) else { return }
                    c.send(content: Packet(kind: .info, payload: json).encoded(), completion: .contentProcessed { _ in })
                }
            },
            onError: { [weak self] text in
                self?.queue.async {
                    guard let self, c === self.connection else { return }
                    self.show(text)
                    c.send(content: Packet(kind: .notice, payload: Data(text.utf8)).encoded(),
                           completion: .contentProcessed { _ in })
                }
            })
    }

    private func send(_ frame: Camera.Frame, _ c: NWConnection) {
        guard c === connection else { return }
        if !announced {
            announced = true
            show("Camera is on")
        }
        flow.waiting.append(frame.timestampUs)
        adjust()
        let packet = Packet(kind: .video, flags: frame.isKeyframe ? Packet.keyframeFlag : 0,
                            timestampUs: frame.timestampUs, payload: frame.data)
        c.send(content: packet.encoded(), completion: .contentProcessed { [weak self] error in
            guard let self, c === self.connection else { return }
            if error != nil { return c.cancel() }
            // An old PC app sends no acks; then this is the best sign there is.
            if !self.flow.acks { self.arrived(upTo: frame.timestampUs) }
        })
    }

    private func arrived(upTo timestamp: UInt64) {
        flow.waiting.removeAll { $0 <= timestamp }
        adjust()
    }

    private func adjust() {
        let change = flow.update(now: ProcessInfo.processInfo.systemUptime)
        if let paused = change.paused { camera.pause(paused) }
        if let bitrate = change.bitrate { camera.limitBitrate(bitrate) }
    }

    private func dim(_ on: Bool) {
        DispatchQueue.main.async { if self.dimmed != on { self.dimmed = on } }
    }

    private func showWaiting() {
        guard let target else { return show("Waiting for the computer") }
        show("Looking for \(target.name)…\nOpen PlugLens on that computer.")
    }

    private func show(_ text: String) {
        DispatchQueue.main.async { self.status = text }
    }

    static func modelIdentifier() -> String {
        var info = utsname()
        uname(&info)
        return withUnsafeBytes(of: &info.machine) { raw in
            String(decoding: raw.prefix { $0 != 0 }, as: UTF8.self)
        }
    }
}

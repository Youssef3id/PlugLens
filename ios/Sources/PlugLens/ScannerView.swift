import AVFoundation
import SwiftUI

/// Looks for a PlugLens QR code with the back camera.
struct ScannerView: View {
    let onFound: (Pairing) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var message = "Point the camera at the QR code in PlugLens on your computer"

    var body: some View {
        ZStack {
            Scanner { code in
                guard let pairing = Pairing(code: code) else {
                    message = "That is not a PlugLens code"
                    return false
                }
                onFound(pairing)
                dismiss()
                return true
            }
            .ignoresSafeArea()
            VStack {
                Text(message)
                    .multilineTextAlignment(.center)
                    .padding()
                    .background(.black.opacity(0.7), in: RoundedRectangle(cornerRadius: 14))
                Spacer()
                Button { dismiss() } label: { Text("Cancel").foregroundStyle(Brand.ink) }
                    .buttonStyle(.borderedProminent)
                    .tint(Brand.coral)
            }
            .padding()
        }
        .background(Color.black.ignoresSafeArea())
        .preferredColorScheme(.dark)
    }

    private struct Scanner: UIViewRepresentable {
        /// Returns true when the code was right, which ends the scan.
        let onCode: (String) -> Bool

        func makeUIView(context: Context) -> ScannerLayerView { ScannerLayerView(onCode: onCode) }
        func updateUIView(_: ScannerLayerView, context: Context) {}
        static func dismantleUIView(_ view: ScannerLayerView, coordinator: ()) { view.stop() }
    }
}

final class ScannerLayerView: UIView, AVCaptureMetadataOutputObjectsDelegate {
    override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }

    private let session = AVCaptureSession()
    private let queue = DispatchQueue(label: "pluglens.scanner")
    private let onCode: (String) -> Bool
    private var done = false

    init(onCode: @escaping (String) -> Bool) {
        self.onCode = onCode
        super.init(frame: .zero)
        let layer = layer as! AVCaptureVideoPreviewLayer
        layer.videoGravity = .resizeAspectFill
        layer.session = session
        AVCaptureDevice.requestAccess(for: .video) { [weak self] allowed in
            guard allowed, let self else { return }
            self.queue.async { self.start() }
        }
    }

    required init?(coder: NSCoder) { nil }

    private func start() {
        guard let device = AVCaptureDevice.default(for: .video), let input = try? AVCaptureDeviceInput(device: device),
              session.canAddInput(input) else { return }
        let output = AVCaptureMetadataOutput()
        guard session.canAddOutput(output) else { return }
        session.beginConfiguration()
        session.addInput(input)
        session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: .main)
        if output.availableMetadataObjectTypes.contains(.qr) { output.metadataObjectTypes = [.qr] }
        session.commitConfiguration()
        session.startRunning()
    }

    /// Waits, so that the webcam can use the camera right after this.
    func stop() { queue.sync { if session.isRunning { session.stopRunning() } } }

    func metadataOutput(_: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from _: AVCaptureConnection) {
        guard !done, let code = objects.lazy.compactMap({ ($0 as? AVMetadataMachineReadableCodeObject)?.stringValue }).first
        else { return }
        done = onCode(code)
    }
}

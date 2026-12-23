import AVFoundation
import SwiftUI

/// Shows what the camera sees, level with the horizon however the phone is held.
struct PreviewView: UIViewRepresentable {
    let session: AVCaptureSession
    /// The camera in use; nil while it is off.
    let device: AVCaptureDevice?

    final class LayerView: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        var preview: AVCaptureVideoPreviewLayer { layer as! AVCaptureVideoPreviewLayer }

        private var device: AVCaptureDevice?
        private var rotation: AVCaptureDevice.RotationCoordinator?
        private var observer: NSKeyValueObservation?

        func follow(_ new: AVCaptureDevice?) {
            guard new !== device else { return }
            device = new
            observer = nil
            rotation = nil
            guard let new else { return }
            let coordinator = AVCaptureDevice.RotationCoordinator(device: new, previewLayer: preview)
            rotation = coordinator
            // Changes arrive on the main thread, as the layer needs.
            observer = coordinator.observe(
                \.videoRotationAngleForHorizonLevelPreview, options: [.initial, .new]
            ) { [weak self] coordinator, _ in
                let angle = coordinator.videoRotationAngleForHorizonLevelPreview
                guard let connection = self?.preview.connection,
                      connection.isVideoRotationAngleSupported(angle) else { return }
                connection.videoRotationAngle = angle
            }
        }
    }

    func makeUIView(context: Context) -> LayerView {
        let view = LayerView()
        view.preview.videoGravity = .resizeAspect
        view.preview.session = session
        return view
    }

    func updateUIView(_ view: LayerView, context: Context) { view.follow(device) }
}

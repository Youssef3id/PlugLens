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
        /// An `AVCaptureDevice.RotationCoordinator`, which needs iOS 17.
        private var rotation: AnyObject?
        private var observer: NSKeyValueObservation?

        func follow(_ new: AVCaptureDevice?) {
            guard new !== device else { return }
            device = new
            observer = nil
            rotation = nil
            guard let new else { return }
            guard #available(iOS 17, *) else { return followScreen() }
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

        // MARK: Before iOS 17

        override init(frame: CGRect) {
            super.init(frame: frame)
            if #available(iOS 17, *) { return }
            UIDevice.current.beginGeneratingDeviceOrientationNotifications()
            NotificationCenter.default.addObserver(
                self, selector: #selector(turned), name: UIDevice.orientationDidChangeNotification, object: nil)
        }

        required init?(coder: NSCoder) { nil }

        /// Turning from one landscape side to the other changes no sizes, so there is no layout.
        @objc private func turned() {
            // The screen turns a moment after the phone does.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { [weak self] in self?.followScreen() }
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            if #unavailable(iOS 17) { followScreen() }
        }

        private func followScreen() {
            guard let screen = window?.windowScene?.interfaceOrientation,
                  let wanted = AVCaptureVideoOrientation(rawValue: screen.rawValue),
                  let connection = preview.connection, connection.isVideoOrientationSupported else { return }
            connection.videoOrientation = wanted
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

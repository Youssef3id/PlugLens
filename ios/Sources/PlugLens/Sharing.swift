import ReplayKit
import SwiftUI

/// Knows whether `ScreenShare` is running. The camera must be off then, because the PC shows only one.
final class Sharing: ObservableObject {
    @Published private(set) var on = false
    private var unanswered = 0
    private var timer: Timer?

    init() {
        SharingSignal.observe(.on) { [weak self] in self?.set(true) }
        SharingSignal.observe(.off) { [weak self] in self?.set(false) }
    }

    /// Asks now, and keeps asking while it is on, in case iOS ended `ScreenShare` without a word.
    func check() {
        SharingSignal.post(.question)
        guard timer == nil else { return }
        timer = .scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            guard let self, self.on else { return }
            self.unanswered += 1
            if self.unanswered > 3 { self.set(false) } else { SharingSignal.post(.question) }
        }
    }

    private func set(_ new: Bool) {
        unanswered = 0
        if on != new { on = new }
    }
}

/// Apple's button for starting and stopping, invisible, to lay over a label of our own.
struct ShareButton: UIViewRepresentable {
    let title: String

    final class Holder: UIView {
        let picker = RPSystemBroadcastPickerView()

        override func layoutSubviews() {
            super.layoutSubviews()
            picker.frame = bounds
            picker.subviews.forEach { $0.frame = picker.bounds }
        }
    }

    func makeUIView(context: Context) -> Holder {
        let view = Holder()
        // Signing for tests changes the first part of the name.
        view.picker.preferredExtension = (Bundle.main.bundleIdentifier ?? "") + ".ScreenShare"
        view.picker.showsMicrophoneButton = false
        for case let button as UIButton in view.picker.subviews { button.setImage(nil, for: .normal) }
        view.addSubview(view.picker)
        return view
    }

    func updateUIView(_ view: Holder, context: Context) {
        for case let button as UIButton in view.picker.subviews { button.accessibilityLabel = title }
    }
}

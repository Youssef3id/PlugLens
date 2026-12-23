import MediaPlayer
import UIKit

/// Turns the volume of the phone to zero while its sound plays on the computer. iOS shares the
/// sound of apps at full strength whatever the volume is, and has no other way to silence them.
final class PhoneVolume {
    /// Kept on disk, because the app may be closed before it can give the volume back.
    private let store = UserDefaults(suiteName: AppGroup.name)
    private let key = "volumeBefore"
    private var wanted = false
    private var view: MPVolumeView?

    private var before: Float? { store?.object(forKey: key) as? Float }

    func silence(_ on: Bool) {
        wanted = on
        // Only an open app can change the volume. `App` calls again when it opens.
        guard view == nil, on != (before != nil), let window = Self.window else { return }
        // Apple's volume slider, outside the visible part. It is the only way to set the volume.
        let new = MPVolumeView(frame: CGRect(x: -400, y: -400, width: 200, height: 40))
        window.addSubview(new)
        view = new
        // It learns the current volume a moment after it appears.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [self] in
            if let slider = new.subviews.lazy.compactMap({ $0 as? UISlider }).first { apply(to: slider) }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { [self] in
                new.removeFromSuperview()
                view = nil
                if wanted != on { silence(wanted) }
            }
        }
    }

    private func apply(to slider: UISlider) {
        guard UIApplication.shared.applicationState != .background else { return }
        if wanted, before == nil, slider.value > 0 {
            store?.set(slider.value, forKey: key)
            slider.value = 0
        } else if !wanted, let before {
            store?.removeObject(forKey: key)
            // Otherwise the user has chosen another volume since.
            if slider.value == 0 { slider.value = before }
        }
    }

    private static var window: UIWindow? {
        guard UIApplication.shared.applicationState != .background else { return nil }
        return UIApplication.shared.connectedScenes.lazy.compactMap { ($0 as? UIWindowScene)?.windows.first }.first
    }
}

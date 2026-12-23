import Foundation

/// Short messages between the app and `ScreenShare`, which are separate programs.
enum SharingSignal: String {
    /// From `ScreenShare`: the screen is being shared.
    case on = "dev.pluglens.screen.on"
    case off = "dev.pluglens.screen.off"
    /// From the app: read `ShareOptions` again.
    case changed = "dev.pluglens.screen.changed"
    /// From the app: is the screen being shared? Nobody answers if it is not.
    case question = "dev.pluglens.screen.question"

    private static var actions: [String: () -> Void] = [:]

    static func post(_ signal: SharingSignal) {
        CFNotificationCenterPostNotification(
            CFNotificationCenterGetDarwinNotifyCenter(), CFNotificationName(signal.rawValue as CFString), nil, nil, true)
    }

    /// Call once per signal, before any can arrive. The action runs on the main thread.
    static func observe(_ signal: SharingSignal, action: @escaping () -> Void) {
        DispatchQueue.main.async { actions[signal.rawValue] = action }
        CFNotificationCenterAddObserver(
            CFNotificationCenterGetDarwinNotifyCenter(), nil,
            { _, _, name, _, _ in
                guard let name = name?.rawValue as String? else { return }
                DispatchQueue.main.async { SharingSignal.actions[name]?() }
            }, signal.rawValue as CFString, nil, .deliverImmediately)
    }
}

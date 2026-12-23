import Foundation

/// What the user chose for sharing the screen. The app writes it and `ScreenShare` reads it.
struct ShareOptions: Equatable {
    enum Quality: String, CaseIterable, Identifiable {
        case light, high, best
        var id: String { rawValue }

        var name: String {
            switch self {
            case .light: "Light"
            case .high: "High"
            case .best: "Best"
            }
        }

        var hint: String {
            switch self {
            case .light: "For slow Wi-Fi."
            case .high: "Sharp, for cable and good Wi-Fi."
            case .best: "Sharpest, also in fast games. Use the cable."
            }
        }

        var mbps: Double {
            switch self {
            case .light: 6
            case .high: 25
            case .best: 60
            }
        }
    }

    enum Content: String, CaseIterable, Identifiable {
        case both, picture, sound
        var id: String { rawValue }

        var name: String {
            switch self {
            case .both: "Screen and sound"
            case .picture: "Screen"
            case .sound: "Sound"
            }
        }
    }

    var content = Content.both
    var quality = Quality.high
    /// 60 pictures per second instead of 30.
    var smooth = true
    /// Turns the volume of the phone to zero while it shares, so only the computer is heard.
    var silent = true

    var hasPicture: Bool { content != .sound }
    var hasSound: Bool { content != .picture }

    private static let store = UserDefaults(suiteName: AppGroup.name)

    static func load() -> ShareOptions {
        var options = ShareOptions()
        guard let store else { return options }
        options.quality = store.string(forKey: "quality").flatMap(Quality.init) ?? options.quality
        options.smooth = store.object(forKey: "smooth") as? Bool ?? options.smooth
        options.content = store.string(forKey: "content").flatMap(Content.init) ?? options.content
        options.silent = store.object(forKey: "silent") as? Bool ?? options.silent
        return options
    }

    func save() {
        guard let store = Self.store else { return }
        store.set(quality.rawValue, forKey: "quality")
        store.set(smooth, forKey: "smooth")
        store.set(content.rawValue, forKey: "content")
        store.set(silent, forKey: "silent")
        SharingSignal.post(.changed)
    }
}

/// Where the app and `ScreenShare` can both read. It is the app's own name with "group." before
/// it, also when signing for tests has changed that name.
enum AppGroup {
    static let name: String = {
        var app = Bundle.main.bundleIdentifier ?? ""
        if app.hasSuffix(".ScreenShare") { app.removeLast(".ScreenShare".count) }
        return "group." + app
    }()
}

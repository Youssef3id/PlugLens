import Foundation

/// Everything the PC can set. It always sends the whole set, so applying it twice is harmless.
/// Keep in step with `Settings` in `crates/cli/src/settings.rs`.
struct CameraSettings: Codable, Equatable {
    var lens = "wide"
    var zoom = 1.0
    var autoFocus = true
    /// 0 is the closest focus, 1 the farthest.
    var focus = 0.5
    var autoExposure = true
    var exposureBias = 0.0
    var iso = 100.0
    var shutterUs = 16_667.0
    var autoWhiteBalance = true
    var temperature = 5000.0
    var tint = 0.0
    var torch = 0.0
    var bitrateMbps = 20.0
    var dimScreen = false
    /// "720p", "1080p" or "4k".
    var resolution = "1080p"
    var fps = 30
    /// "off", "standard" or "cinematic". The last one is smoothest but adds delay.
    var stabilization = "off"
    var hdr = false
}

/// What the current lens can do, and what the camera is doing right now.
struct CameraInfo: Codable {
    struct Lens: Codable {
        var id: String
        var name: String
    }

    struct Mode: Codable {
        var resolution: String
        var fps: Int
    }

    var lenses: [Lens]
    /// What this lens can record.
    var modes: [Mode]
    /// What it is recording now, which can differ from what was asked.
    var mode: Mode
    var stabilizations: [String]
    var canHdr: Bool
    var lens: String
    var maxZoom: Double
    var canFocus: Bool
    var canSetWhiteBalance: Bool
    var hasTorch: Bool
    var minIso: Double
    var maxIso: Double
    var minShutterUs: Double
    var maxShutterUs: Double
    var minBias: Double
    var maxBias: Double

    var focus: Double
    var iso: Double
    var shutterUs: Double
    var temperature: Double
    var tint: Double
    /// 0 normal, 1 warm, 2 hot, 3 critical.
    var heat: Int
    /// What is sent now; less than asked when the connection is slow.
    var bitrateMbps: Double
}

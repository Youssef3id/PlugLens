import Foundation

/// Keeps the delay short on a slow connection: it holds back new pictures while too many are
/// still on their way, and lowers the bitrate until that stops happening.
struct Flow {
    struct Change {
        var paused: Bool?
        var bitrate: Int?
    }

    var acks = false
    /// Timestamps of the frames that have not arrived yet.
    var waiting: [UInt64] = []
    /// Bits per second the connection seems to manage.
    private(set) var bitrate: Int
    /// What the user chose. Never climbs above it, so that a cut always has an effect.
    private var most: Int
    private var maxWaiting: Int

    private static let least = 1_500_000

    private var paused = false
    private var last: TimeInterval?
    /// The bitrate is judged once per second, by how much of it was spent waiting. A short
    /// Wi-Fi hiccup is a small part of that; a connection that is too slow is a large one.
    private var windowStart = 0.0
    private var timePaused = 0.0

    init(settings: CameraSettings = .init(), acks: Bool = false, wifi: Bool = false) {
        self.acks = acks
        most = max(Self.least, Int(settings.bitrateMbps * 1_000_000))
        // Start low on Wi-Fi and climb, instead of starting with a jam.
        bitrate = wifi ? min(most, 10_000_000) : most
        // About a tenth of a second.
        maxWaiting = max(4, settings.fps / 10)
    }

    mutating func use(_ settings: CameraSettings) {
        let old = most
        most = max(Self.least, Int(settings.bitrateMbps * 1_000_000))
        bitrate = bitrate == old ? most : min(bitrate, most)
    }

    mutating func update(now: TimeInterval) -> Change {
        var change = Change()
        if let last {
            if paused { timePaused += now - last }
        } else {
            windowStart = now
        }
        last = now

        if !paused, waiting.count >= maxWaiting {
            paused = true
            change.paused = true
        } else if paused, waiting.count <= 1 {
            paused = false
            change.paused = false
        }

        let window = now - windowStart
        if window >= 1 {
            let share = timePaused / window
            let old = bitrate
            if share > 0.15 {
                bitrate = max(Self.least, Int(Double(bitrate) * max(0.5, 1 - share)))
            } else if share < 0.05 {
                bitrate = min(most, bitrate * 107 / 100)
            }
            if bitrate != old { change.bitrate = bitrate }
            windowStart = now
            timePaused = 0
        }
        return change
    }
}

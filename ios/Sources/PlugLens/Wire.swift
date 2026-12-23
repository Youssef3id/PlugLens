import Foundation

/// Wire format shared with the PC. Keep in step with `crates/protocol/src/lib.rs`.
struct Packet: Equatable {
    enum Kind: UInt8 { case hello = 1, ping = 2, pong = 3, start = 4, video = 5, notice = 6, info = 7, control = 8, auth = 9, ack = 10, audio = 11 }

    static let keyframeFlag: UInt16 = 1
    /// On `hello`: the phone wants an `ack` per frame. On `start`: the PC sends them.
    static let acksFlag: UInt16 = 1
    /// On `hello`: the video is H.264, because this phone cannot compress HEVC.
    static let h264Flag: UInt16 = 2
    /// On `hello`: the video is the screen, not the camera.
    static let screenFlag: UInt16 = 4
    /// On `start`: the PC can play `audio`.
    static let soundFlag: UInt16 = 2
    /// Where the flags of a `video` packet hold the quarter turns clockwise that make it upright.
    static let turnShift: UInt16 = 4

    struct Header: Equatable {
        var kind: Kind
        var flags: UInt16
        var timestampUs: UInt64
        var length: Int
    }

    static let port: UInt16 = 7797
    /// Open only while the screen is shared.
    static let screenPort: UInt16 = 7796
    static let version: UInt8 = 1
    static let headerLength = 20
    static let maxPayload = 16 * 1024 * 1024
    private static let magic = Data("IPCM".utf8)

    var kind: Kind
    var flags: UInt16 = 0
    var timestampUs: UInt64 = 0
    var payload = Data()

    func encoded() -> Data {
        var out = Data(capacity: Self.headerLength + payload.count)
        out.append(Self.magic)
        out.append(Self.version)
        out.append(kind.rawValue)
        withUnsafeBytes(of: flags.bigEndian) { out.append(contentsOf: $0) }
        withUnsafeBytes(of: timestampUs.bigEndian) { out.append(contentsOf: $0) }
        withUnsafeBytes(of: UInt32(payload.count).bigEndian) { out.append(contentsOf: $0) }
        out.append(payload)
        return out
    }

    /// Returns nil if the bytes are not a valid header.
    static func parseHeader(_ data: Data) -> Header? {
        let b = [UInt8](data)
        guard b.count == headerLength, Data(b[0..<4]) == magic, b[4] == version,
              let kind = Kind(rawValue: b[5]) else { return nil }
        func integer(_ range: Range<Int>) -> UInt64 { b[range].reduce(0) { $0 << 8 | UInt64($1) } }
        let length = Int(integer(16..<20))
        guard length <= maxPayload else { return nil }
        return Header(kind: kind, flags: UInt16(integer(6..<8)), timestampUs: integer(8..<16), length: length)
    }
}

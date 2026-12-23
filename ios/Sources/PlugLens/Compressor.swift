import Foundation
import VideoToolbox

/// Compresses pictures as HEVC, or as H.264 on phones without an HEVC encoder.
/// Used by the app for the camera, and by `ScreenShare` for the screen.
final class Compressor {
    struct Frame {
        var data: Data
        var isKeyframe: Bool
        var timestampUs: UInt64
    }

    private struct Failure: LocalizedError {
        var errorDescription: String?
    }

    /// The iPhone 6s, 6s Plus and first SE (all "iPhone8,x") have no HEVC encoder.
    static let usesHEVC: Bool = {
        if phoneModel.hasPrefix("iPhone8,") { return false }
        let size = CMVideoDimensions(width: 1920, height: 1080)
        guard let test = try? open(size, fps: 30, hevc: true) else { return false }
        defer { VTCompressionSessionInvalidate(test) }
        return VTCompressionSessionPrepareToEncodeFrames(test) == noErr
    }()

    static let phoneModel: String = {
        var info = utsname()
        uname(&info)
        return withUnsafeBytes(of: &info.machine) { raw in
            String(decoding: raw.prefix { $0 != 0 }, as: UTF8.self)
        }
    }()

    private let session: VTCompressionSession

    init(size: CMVideoDimensions, fps: Int, bitrate: Int) throws {
        session = try Self.open(size, fps: fps, hevc: Self.usesHEVC)
        setBitrate(bitrate)
    }

    deinit { VTCompressionSessionInvalidate(session) }

    private static func open(_ size: CMVideoDimensions, fps: Int, hevc: Bool) throws -> VTCompressionSession {
        var created: VTCompressionSession?
        let status = VTCompressionSessionCreate(
            allocator: nil, width: size.width, height: size.height,
            codecType: hevc ? kCMVideoCodecType_HEVC : kCMVideoCodecType_H264,
            encoderSpecification: nil, imageBufferAttributes: nil, compressedDataAllocator: nil,
            outputCallback: nil, refcon: nil, compressionSessionOut: &created)
        guard status == noErr, let session = created else { throw Failure(errorDescription: "encoder error \(status)") }
        let properties: [CFString: Any] = [
            kVTCompressionPropertyKey_RealTime: true,
            // Reordering would make the PC wait for later frames.
            kVTCompressionPropertyKey_AllowFrameReordering: false,
            kVTCompressionPropertyKey_ProfileLevel:
                hevc ? kVTProfileLevel_HEVC_Main_AutoLevel : kVTProfileLevel_H264_High_AutoLevel,
            kVTCompressionPropertyKey_ExpectedFrameRate: fps,
            // Nothing gets lost on the way, so these large frames are rarely needed.
            kVTCompressionPropertyKey_MaxKeyFrameInterval: fps * 10,
        ]
        let set = VTSessionSetProperties(session, propertyDictionary: properties as CFDictionary)
        guard set == noErr else { throw Failure(errorDescription: "encoder setting error \(set)") }
        return session
    }

    func setBitrate(_ bitrate: Int) {
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_AverageBitRate, value: bitrate as CFNumber)
        // Limits bursts: at most 1.5 times the average in any quarter of a second.
        let burst = [bitrate / 8 * 3 / 8, 0.25] as [Any]
        VTSessionSetProperty(session, key: kVTCompressionPropertyKey_DataRateLimits, value: burst as CFArray)
    }

    /// A keyframe can be decoded without earlier ones. `done` is called on a private queue.
    func compress(_ image: CVImageBuffer, at time: CMTime, keyframe: Bool, done: @escaping (Frame) -> Void) {
        let options = keyframe ? [kVTEncodeFrameOptionKey_ForceKeyFrame: true] as CFDictionary : nil
        VTCompressionSessionEncodeFrame(
            session, imageBuffer: image, presentationTimeStamp: time,
            duration: .invalid, frameProperties: options, infoFlagsOut: nil
        ) { status, _, encoded in
            guard status == noErr, let encoded, let frame = Self.frame(from: encoded) else { return }
            done(frame)
        }
    }

    /// Converts VideoToolbox output (length-prefixed units) to Annex B (start codes).
    fileprivate static func frame(from sample: CMSampleBuffer) -> Frame? {
        guard let format = CMSampleBufferGetFormatDescription(sample),
              let block = CMSampleBufferGetDataBuffer(sample),
              let units = try? block.dataBytes() else { return nil }
        let startCode: [UInt8] = [0, 0, 0, 1]
        let attachments = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false) as? [[CFString: Any]]
        let isKeyframe = !(attachments?.first?[kCMSampleAttachmentKey_NotSync] as? Bool ?? false)

        var out = Data(capacity: units.count + 256)
        if isKeyframe {
            let read = CMFormatDescriptionGetMediaSubType(format) == kCMVideoCodecType_HEVC
                ? CMVideoFormatDescriptionGetHEVCParameterSetAtIndex
                : CMVideoFormatDescriptionGetH264ParameterSetAtIndex
            var count = 0
            _ = read(format, 0, nil, nil, &count, nil)
            for i in 0..<count {
                var pointer: UnsafePointer<UInt8>?
                var size = 0
                guard read(format, i, &pointer, &size, nil, nil) == noErr, let pointer else { return nil }
                out.append(contentsOf: startCode)
                out.append(pointer, count: size)
            }
        }
        var i = units.startIndex
        while i + 4 <= units.endIndex {
            let length = units[i..<i + 4].reduce(0) { $0 << 8 | Int($1) }
            i += 4
            guard length <= units.endIndex - i else { return nil }
            out.append(contentsOf: startCode)
            out.append(units[i..<i + length])
            i += length
        }
        let seconds = CMSampleBufferGetPresentationTimeStamp(sample).seconds
        return Frame(data: out, isKeyframe: isKeyframe, timestampUs: UInt64(max(0, seconds) * 1_000_000))
    }
}

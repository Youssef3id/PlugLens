import ReplayKit

/// Started by iOS when the user shares the screen, as a separate program inside the app. It keeps
/// running while other apps are open. iOS ends it if it uses more than about 50 MB.
@objc(SampleHandler)
final class SampleHandler: RPBroadcastSampleHandler {
    private let link = ScreenLink()

    override func broadcastStarted(withSetupInfo _: [String: NSObject]?) { link.start() }
    override func broadcastFinished() { link.stop() }

    override func processSampleBuffer(_ sample: CMSampleBuffer, with type: RPSampleBufferType) {
        switch type {
        case .video: link.video(sample)
        case .audioApp: link.sound(sample)
        // The PC would play the user's own voice back to them.
        case .audioMic: break
        @unknown default: break
        }
    }
}

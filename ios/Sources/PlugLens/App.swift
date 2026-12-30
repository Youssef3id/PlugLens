import SwiftUI
import UIKit

enum Page { case home, webcam, share, record }

@main
struct PlugLensApp: App {
    @StateObject private var server = LinkServer()
    @StateObject private var sharing = Sharing()
    @StateObject private var ads = Ads()
    @State private var volume = PhoneVolume()
    @State private var page = Page.home
    @State private var scanning = false
    @State private var savedBrightness: CGFloat?
    @Environment(\.scenePhase) private var scenePhase

    var body: some Scene {
        WindowGroup {
            Group {
                switch page {
                case .home:
                    HomeView(ads: ads, sharing: sharing.on, pairing: server.pairing, open: { page = $0 },
                             scan: { scanning = true }, forget: { server.pair(with: nil) })
                case .webcam:
                    WebcamView(server: server, back: { page = .home }, scan: { scanning = true })
                case .share:
                    ShareView(sharing: sharing.on, back: { page = .home }, changed: setVolume)
                case .record:
                    RecorderView { page = .home }
                }
            }
            .foregroundStyle(Brand.text)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Brand.back.ignoresSafeArea())
            .fullScreenCover(isPresented: $scanning) {
                ScannerView { server.pair(with: $0) }
            }
            // `onChange` does not report the first phase.
            .onAppear { if scenePhase == .active { entered(.active) } }
        }
        .onChange(of: server.dimmed) { dimmed in setBrightness(dimmed && scenePhase == .active) }
        .onChange(of: page) { new in
            UIApplication.shared.isIdleTimerDisabled = new == .webcam || new == .record
            // The PC can only call while the webcam page is open.
            if new == .webcam { server.start() } else { server.stop() }
        }
        .onChange(of: sharing.on) { on in
            setVolume()
            // It can also be started from Control Center. The PC shows only one of the two.
            if on, page != .share { page = .share }
        }
        .onChange(of: scenePhase) { phase in entered(phase) }
    }

    private func entered(_ phase: ScenePhase) {
        // iOS keeps our brightness after the app closes, so give it back first.
        if phase != .active { setBrightness(false) }
        if phase == .background { server.stop() }
        guard phase == .active else { return }
        sharing.check()
        ads.start()
        // By then `ScreenShare` has answered whether it is running.
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { setVolume() }
        if page == .webcam { server.start() }
    }

    private func setVolume() {
        let options = ShareOptions.load()
        volume.silence(sharing.on && options.hasSound && options.silent)
    }

    private func setBrightness(_ dimmed: Bool) {
        if dimmed, savedBrightness == nil {
            savedBrightness = UIScreen.main.brightness
            UIScreen.main.brightness = 0
        } else if !dimmed, let saved = savedBrightness {
            UIScreen.main.brightness = saved
            savedBrightness = nil
        }
    }
}

import SwiftUI
import UIKit

@main
struct PlugLensApp: App {
    @StateObject private var server = LinkServer()
    @State private var scanning = false
    @State private var recording = false
    @State private var savedBrightness: CGFloat?
    @Environment(\.scenePhase) private var scenePhase

    /// "web.camera" is missing on the oldest systems.
    private static let symbol = UIImage(systemName: "web.camera") == nil ? "camera" : "web.camera"

    var body: some Scene {
        WindowGroup {
            ZStack {
                PreviewView(session: server.session, device: server.device)
                    .ignoresSafeArea()
                    .opacity(server.device == nil ? 0 : 1)
                if server.device == nil {
                    VStack(spacing: 12) {
                        Image(systemName: Self.symbol).font(.system(size: 56)).foregroundStyle(Brand.coral)
                        Text("PlugLens").font(.title.bold())
                        Text(server.status).foregroundStyle(.secondary).multilineTextAlignment(.center)
                        Button { scanning = true } label: {
                            Label(server.pairing == nil ? "Connect by Wi-Fi: scan QR code" : "Scan a new QR code",
                                  systemImage: "qrcode.viewfinder")
                                .foregroundStyle(Brand.ink)
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(Brand.coral)
                        .padding(.top, 16)
                        if server.pairing == nil {
                            Text("Or plug in the USB cable").font(.footnote).foregroundStyle(.secondary)
                        } else {
                            Button("Use only the cable") { server.pair(with: nil) }.font(.footnote).tint(Brand.text)
                        }
                        Button {
                            // Only one of them can have the camera.
                            server.stop()
                            recording = true
                        } label: { Label("Record a video on this iPhone", systemImage: "video") }
                            .tint(Brand.text)
                            .padding(.top, 16)
                        HStack(spacing: 24) {
                            Link("Help", destination: Brand.site)
                            Link("Privacy", destination: Brand.site.appendingPathComponent("privacy.html"))
                        }
                        .font(.footnote)
                        .tint(Brand.text)
                    }
                    .foregroundStyle(Brand.text)
                    .padding()
                } else {
                    Label("Live on your computer", systemImage: "circle.fill")
                        .font(.footnote)
                        .foregroundStyle(Brand.ink)
                        .padding(.horizontal, 12)
                        .padding(.vertical, 6)
                        .background(Brand.coral, in: Capsule())
                        .frame(maxHeight: .infinity, alignment: .bottom)
                        .padding(.bottom, 8)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background((server.device == nil ? Brand.back : .black).ignoresSafeArea())
            .fullScreenCover(isPresented: $scanning) {
                ScannerView { server.pair(with: $0) }
            }
            .fullScreenCover(isPresented: $recording) {
                RecorderView {
                    recording = false
                    if scenePhase == .active { server.start() }
                }
            }
            .overlay { if server.dimmed { Color.black.ignoresSafeArea() } }
            .statusBarHidden(server.dimmed)
            // `onChange` does not report the first phase.
            .onAppear { if scenePhase == .active { entered(.active) } }
        }
        .onChange(of: server.dimmed) { dimmed in setBrightness(dimmed && scenePhase == .active) }
        .onChange(of: scenePhase) { phase in entered(phase) }
    }

    private func entered(_ phase: ScenePhase) {
        // iOS keeps our brightness after the app closes, so give it back first.
        if phase != .active { setBrightness(false) }
        if phase == .background { server.stop() }
        guard phase == .active else { return }
        UIApplication.shared.isIdleTimerDisabled = true
        if !recording { server.start() }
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

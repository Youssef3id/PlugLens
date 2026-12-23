import SwiftUI

/// Waits for the computer, then shows what it sees.
struct WebcamView: View {
    @ObservedObject var server: LinkServer
    let back: () -> Void
    let scan: () -> Void

    var body: some View {
        ZStack {
            PreviewView(session: server.session, device: server.device)
                .ignoresSafeArea()
                .opacity(server.device == nil ? 0 : 1)
            if server.device == nil {
                VStack(spacing: 0) {
                    PageBar(title: "Webcam", back: back)
                    Spacer()
                    VStack(spacing: 12) {
                        ProgressView().padding(.bottom, 8)
                        Text(server.status).font(.headline)
                        Text("Open PlugLens on your computer. Plug in the USB cable, or use Wi-Fi.")
                            .foregroundStyle(.secondary)
                        Button(action: scan) {
                            Label(server.pairing == nil ? "Scan the QR code" : "Scan a new code", systemImage: "qrcode.viewfinder")
                        }
                        .padding(.top, 12)
                    }
                    .multilineTextAlignment(.center)
                    .frame(maxWidth: 420)
                    .padding(24)
                    Spacer()
                }
                .tint(Brand.text)
            } else {
                VStack {
                    HStack {
                        // The page is black around the picture, so both need colours that show on black.
                        Button(action: back) {
                            HStack(spacing: 8) {
                                Image(systemName: "stop.fill").font(.footnote)
                                Text("Stop").font(.headline)
                            }
                            .foregroundStyle(Brand.ink)
                            .padding(.horizontal, 20)
                            .frame(minHeight: 44)
                            .background(.white, in: Capsule())
                        }
                        .buttonStyle(.plain)
                        Spacer()
                        HStack(spacing: 6) {
                            Circle().fill(Brand.coral).frame(width: 8, height: 8)
                            Text("Live").font(.footnote.weight(.semibold)).foregroundStyle(.white)
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 7)
                        .background(Brand.ink.opacity(0.85), in: Capsule())
                        .overlay(Capsule().strokeBorder(.white.opacity(0.25), lineWidth: 1))
                        .accessibilityElement(children: .combine)
                    }
                    Spacer()
                }
                .padding()
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background((server.device == nil ? Brand.back : .black).ignoresSafeArea())
        .overlay { if server.dimmed { Color.black.ignoresSafeArea() } }
        .statusBarHidden(server.dimmed)
    }
}

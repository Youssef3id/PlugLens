import SwiftUI

/// The first screen: what to do. Nothing uses the camera before the user chooses.
struct HomeView: View {
    @ObservedObject var ads: Ads
    let sharing: Bool
    let pairing: Pairing?
    let open: (Page) -> Void
    let scan: () -> Void
    let forget: () -> Void

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text("PlugLens").font(.largeTitle.bold()).padding(.top, 24)
                Text("What do you want to do?").foregroundStyle(.secondary).padding(.bottom, 12)

                choice(.webcam, "Webcam", "web.camera", "Use this iPhone as the camera of your computer")
                    .disabled(sharing)
                choice(.share, sharing ? "Sharing" : "Share screen or sound", "rectangle.on.rectangle",
                       sharing ? "Tap to change the options or stop" : "Show this iPhone on your computer, or only play its sound there",
                       live: sharing)
                choice(.record, "Record video", "video", "Save a video to Photos, without a computer")
                    .disabled(sharing)

                connection.padding(.top, 20)
                HStack(spacing: 24) {
                    Link("Help", destination: Brand.site)
                    Link("Privacy", destination: Brand.site.appendingPathComponent("privacy.html"))
                    if ads.hasChoices { Button("Ad choices") { ads.showChoices() } }
                }
                .font(.footnote)
                .padding(.top, 12)
            }
            .frame(maxWidth: 520)
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
            .frame(maxWidth: .infinity)
        }
        .tint(Brand.text)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            // Not while sharing: the ad would be on the computer's screen too.
            if ads.ready, !sharing {
                AdBanner().frame(maxWidth: .infinity).padding(.vertical, 6).background(Brand.back)
            }
        }
    }

    private func choice(_ page: Page, _ title: String, _ symbol: String, _ text: String, live: Bool = false) -> some View {
        Button { open(page) } label: {
            HStack(spacing: 16) {
                Image(systemName: Brand.symbol(symbol)).font(.title2).frame(width: 36)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.title3.bold())
                    Text(text).font(.subheadline).opacity(0.75).multilineTextAlignment(.leading)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.right").font(.footnote.bold()).opacity(0.5)
            }
            .foregroundStyle(live ? Brand.ink : Brand.text)
            .padding(18)
            .background(live ? Brand.coral : Brand.text.opacity(0.07), in: RoundedRectangle(cornerRadius: 18))
        }
        .buttonStyle(CardStyle())
    }

    private var connection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Connection").font(.headline)
            if let pairing {
                Text("USB cable, or Wi-Fi with \(pairing.name)").foregroundStyle(.secondary)
                HStack(spacing: 24) {
                    Button("Scan a new code", action: scan)
                    Button("Use only the cable", action: forget)
                }
                .disabled(sharing)
            } else {
                Text("Plug in the USB cable, or connect by Wi-Fi once with the code that PlugLens shows on your computer.")
                    .foregroundStyle(.secondary)
                Button(action: scan) { Label("Scan the QR code", systemImage: "qrcode.viewfinder") }
                    .disabled(sharing)
            }
        }
        .font(.subheadline)
    }
}

private struct CardStyle: ButtonStyle {
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(!enabled ? 0.4 : configuration.isPressed ? 0.6 : 1)
    }
}

/// The title and the way back, the same on every page.
struct PageBar: View {
    let title: String
    let back: () -> Void

    var body: some View {
        HStack {
            Button(action: back) { Label("Back", systemImage: "chevron.left") }
            Spacer()
        }
        .overlay(Text(title).font(.headline))
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
    }
}

import SwiftUI

/// Options for sharing the screen or only its sound, and Apple's button that starts and stops it.
struct ShareView: View {
    let sharing: Bool
    let back: () -> Void
    /// Called after an option has been saved.
    let changed: () -> Void
    @State private var options = ShareOptions.load()

    var body: some View {
        VStack(spacing: 0) {
            PageBar(title: "Share screen or sound", back: back)
            ScrollView {
                VStack(alignment: .leading, spacing: 20) {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("What to share").font(.headline)
                        Picker("What to share", selection: $options.content) {
                            ForEach(ShareOptions.Content.allCases) { Text($0.name).tag($0) }
                        }
                        .pickerStyle(.segmented)
                    }
                    if options.hasSound {
                        Toggle(isOn: $options.silent) {
                            label("Hear it only on the computer",
                                  "Turns this iPhone's volume to zero. It comes back when you stop and open PlugLens.")
                        }
                    }
                    if options.hasPicture {
                        VStack(alignment: .leading, spacing: 8) {
                            Text("Quality").font(.headline)
                            Picker("Quality", selection: $options.quality) {
                                ForEach(ShareOptions.Quality.allCases) { Text($0.name).tag($0) }
                            }
                            .pickerStyle(.segmented)
                            Text(options.quality.hint).font(.footnote).foregroundStyle(.secondary)
                        }
                        Toggle(isOn: $options.smooth) { label("Smooth motion", "60 pictures per second instead of 30") }
                    }

                    Text(help)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                .frame(maxWidth: 520)
                .padding(20)
                .frame(maxWidth: .infinity)
            }
            .tint(Brand.coral)

            let title = sharing ? "Stop sharing" : options.hasPicture ? "Share the screen" : "Share the sound"
            Label(title, systemImage: sharing ? "stop.fill" : options.hasPicture ? "rectangle.on.rectangle" : "speaker.wave.2.fill")
                .font(.headline)
                .foregroundStyle(Brand.ink)
                .frame(maxWidth: 480)
                .padding(.vertical, 16)
                .background(Brand.coral, in: RoundedRectangle(cornerRadius: 16))
                .accessibilityHidden(true)
                .overlay(ShareButton(title: title))
                .padding(20)
        }
        .tint(Brand.text)
        .onChange(of: options) {
            $0.save()
            changed()
        }
    }

    private var help: String {
        switch (sharing, options.hasPicture) {
        case (true, true): "Your screen is on the computer. You can open other apps now."
        case (true, false): "Your sound is on the computer, without the screen. You can open other apps now."
        case (false, true):
            "Open PlugLens on your computer first. Then tap the button below and choose Start Broadcast. Everything on the screen is shown, also notifications."
        case (false, false):
            "Open PlugLens on your computer first. Then tap the button below and choose Start Broadcast. iOS calls it a screen broadcast, but PlugLens sends only the sound."
        }
    }

    private func label(_ title: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(title)
            Text(text).font(.footnote).foregroundStyle(.secondary)
        }
    }
}

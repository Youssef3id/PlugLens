import SwiftUI

/// Records video without a computer.
struct RecorderView: View {
    /// Called when the camera is free again.
    let onClose: () -> Void
    @StateObject private var recorder = Recorder()
    @Environment(\.dismiss) private var dismiss
    @State private var front = false
    @State private var use4K = false
    @State private var deleting = false

    private var recording: Bool { recorder.started != nil }

    var body: some View {
        ZStack {
            PreviewView(session: recorder.session, device: recorder.device).ignoresSafeArea()
            VStack(spacing: 12) {
                HStack {
                    Button("Close") { dismiss() }.disabled(recording)
                    Spacer()
                    if let started = recorder.started {
                        Label { Text(started, style: .timer).monospacedDigit() } icon: { Image(systemName: "circle.fill") }
                            .foregroundStyle(Brand.ink)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 6)
                            .background(Brand.coral, in: Capsule())
                    }
                    Spacer()
                    Button(use4K ? "4K" : "1080p") {
                        use4K.toggle()
                        recorder.use(front: front, use4K: use4K)
                    }
                    .accessibilityLabel(use4K ? "Size: 4K" : "Size: 1080p")
                    .disabled(recording || !recorder.ready || !recorder.canUse4K)
                }
                Spacer()
                if let message = recorder.message {
                    Text(message).font(.footnote).multilineTextAlignment(.center)
                        .padding(10)
                        .background(.black.opacity(0.7), in: RoundedRectangle(cornerRadius: 10))
                }
                if !recorder.unsaved.isEmpty, !recording {
                    HStack(spacing: 24) {
                        Button("Save \(recorder.unsaved.count) to Photos") { recorder.save() }
                        Button("Delete", role: .destructive) { deleting = true }
                    }
                }
                HStack {
                    Button { recorder.toggleTorch() } label: {
                        Image(systemName: recorder.torch ? "bolt.fill" : "bolt.slash").frame(width: 56, height: 56)
                    }
                    .accessibilityLabel(recorder.torch ? "Turn the light off" : "Turn the light on")
                    .disabled(recorder.device?.hasTorch != true)
                    Spacer()
                    Button { recorder.toggle(screen: Self.screen) } label: {
                        ZStack {
                            Circle().strokeBorder(.white, lineWidth: 4)
                            RoundedRectangle(cornerRadius: recording ? 6 : 30)
                                .fill(Brand.coral)
                                .frame(width: recording ? 30 : 58, height: recording ? 30 : 58)
                        }
                        .frame(width: 72, height: 72)
                    }
                    .accessibilityLabel(recording ? "Stop recording" : "Start recording")
                    .disabled(!recorder.ready)
                    Spacer()
                    Button {
                        front.toggle()
                        use4K = false
                        recorder.use(front: front, use4K: use4K)
                    } label: {
                        Image(systemName: "arrow.triangle.2.circlepath.camera").frame(width: 56, height: 56)
                    }
                    .accessibilityLabel("Switch camera")
                    .disabled(recording || !recorder.ready)
                }
                .font(.title2)
            }
            .tint(.white)
            .foregroundStyle(.white)
            .padding()
        }
        .background(Color.black.ignoresSafeArea())
        .preferredColorScheme(.dark)
        .confirmationDialog("Delete the videos that are not in Photos?", isPresented: $deleting, titleVisibility: .visible) {
            Button("Delete", role: .destructive) { recorder.deleteUnsaved() }
        }
        .onAppear { recorder.open(front: front, use4K: use4K) }
        .onDisappear {
            recorder.close()
            onClose()
        }
    }

    private static var screen: UIInterfaceOrientation {
        UIApplication.shared.connectedScenes.lazy.compactMap { ($0 as? UIWindowScene)?.interfaceOrientation }.first ?? .portrait
    }
}

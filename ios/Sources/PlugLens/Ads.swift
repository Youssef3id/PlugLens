import SwiftUI
#if canImport(GoogleMobileAds)
import GoogleMobileAds
import UserMessagingPlatform
#endif

/// Ads exist only in the App Store version: `store.yml` adds Google's library. Every other build
/// leaves it out, and then nothing in the app mentions ads.
///
/// They do not follow anyone: Google is told not to personalise them, and the app never asks for
/// the advertising number of the phone.
@MainActor
final class Ads: ObservableObject {
    @Published private(set) var ready = false
    /// In some countries the user must be able to change their answer later.
    @Published private(set) var hasChoices = false
    private var started = false

    #if canImport(GoogleMobileAds)
    /// Asks for consent where the law wants it, then allows ads. Can be called again, for example
    /// when the internet was off the first time.
    func start() {
        guard !started else { return }
        started = true
        Task {
            // Without internet this fails. The answer from last time still counts then.
            try? await ConsentInformation.shared.requestConsentInfoUpdate(with: RequestParameters())
            try? await ConsentForm.loadAndPresentIfRequired(from: nil)
            hasChoices = ConsentInformation.shared.privacyOptionsRequirementStatus == .required
            guard ConsentInformation.shared.canRequestAds else {
                started = false
                return
            }
            let google = MobileAds.shared
            google.requestConfiguration.maxAdContentRating = .general
            google.requestConfiguration.publisherPrivacyPersonalizationState = .disabled
            google.requestConfiguration.setPublisherFirstPartyIDEnabled(false)
            google.requestConfiguration.coarseLocationCollectionEnabled = false
            google.isApplicationMuted = true
            await google.start()
            ready = true
        }
    }

    func showChoices() {
        Task { try? await ConsentForm.presentPrivacyOptionsForm(from: nil) }
    }
    #else
    func start() {}
    func showChoices() {}
    #endif
}

/// One small ad. Its place stays the same size, so nothing jumps under the user's finger.
struct AdBanner: View {
    var body: some View {
        #if canImport(GoogleMobileAds)
        Banner().frame(width: 320, height: 50)
        #else
        EmptyView()
        #endif
    }
}

#if canImport(GoogleMobileAds)
private struct Banner: UIViewRepresentable {
    func makeUIView(context: Context) -> BannerView {
        let view = BannerView(adSize: AdSizeBanner)
        view.adUnitID = Bundle.main.object(forInfoDictionaryKey: "PlugLensBannerID") as? String
        view.load(Request())
        return view
    }

    func updateUIView(_ view: BannerView, context: Context) {}
}
#endif

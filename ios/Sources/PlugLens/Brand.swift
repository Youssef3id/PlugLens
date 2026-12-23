import SwiftUI
import UIKit

/// The three brand colours, the same as in the PC app and the icon.
enum Brand {
    /// The pages in `site/`: help, and the privacy policy that Apple wants to see in the app.
    static let site = URL(string: "https://youssef3id.github.io/pluglens-site/")!

    /// Some symbols are missing on the oldest systems.
    static func symbol(_ name: String) -> String { UIImage(systemName: name) == nil ? "camera" : name }

    static let ink = Color(uiColor: inkColor)
    /// Only for what is live or the main button. Text on it is always `ink`.
    static let coral = Color(red: 244 / 255, green: 81 / 255, blue: 44 / 255)

    /// These two swap in dark mode.
    static let back = Color(uiColor: UIColor { $0.userInterfaceStyle == .dark ? inkColor : paperColor })
    static let text = Color(uiColor: UIColor { $0.userInterfaceStyle == .dark ? paperColor : inkColor })

    private static let inkColor = UIColor(red: 20 / 255, green: 23 / 255, blue: 31 / 255, alpha: 1)
    private static let paperColor = UIColor(red: 247 / 255, green: 244 / 255, blue: 238 / 255, alpha: 1)
}

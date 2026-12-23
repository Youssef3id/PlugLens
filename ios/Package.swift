// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "PlugLens",
    platforms: [.iOS(.v17)],
    products: [.library(name: "PlugLens", targets: ["PlugLens"])],
    targets: [.target(name: "PlugLens")],
    swiftLanguageModes: [.v5]
)

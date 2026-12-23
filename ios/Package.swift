// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "PlugLens",
    platforms: [.iOS(.v15)],
    products: [
        .library(name: "PlugLens", targets: ["PlugLens"]),
        .library(name: "ScreenShare", targets: ["ScreenShare"]),
    ],
    targets: [
        .target(name: "PlugLens"),
        // Shares some files with the app through links in its folder.
        .target(
            name: "ScreenShare",
            // iOS finds the main class by its name. Nothing in the code refers to it, so without
            // this the linker would leave everything out.
            linkerSettings: [.unsafeFlags(["-Xlinker", "-ObjC"])]
        ),
    ],
    swiftLanguageModes: [.v5]
)

// swift-tools-version: 5.9
// Droid Eyes: the phone app. A phone on a stand is a screen, a voice, ears and eyes for
// Claude on the Mac it is paired with (Droid Ears, "Receive from other computers").
//
// EyesKit is the whole app, for iPhone and for the Mac: the same code runs in a Mac window
// as a pretend phone (`eyes-mac`), which is how it is tried without a phone. The iPhone app
// is an Xcode project around EyesKit (see docs/IPHONE-PLAN.md).
import PackageDescription

let package = Package(
    name: "eyes",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "EyesKit", targets: ["EyesKit"])],
    dependencies: [.package(path: "../ears")],
    targets: [
        .target(name: "EyesKit", dependencies: [.product(name: "DroidCore", package: "ears")], path: "Sources/EyesKit"),
        .executableTarget(name: "eyes-mac", dependencies: ["EyesKit"], path: "Sources/eyes-mac"),
    ]
)

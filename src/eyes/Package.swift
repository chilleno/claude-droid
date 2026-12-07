// swift-tools-version: 5.9
// Droid Eyes: the phone app. A phone on a stand is a screen, a voice, ears and eyes for
// Claude on the Mac it is paired with (Droid Ears, "Receive from other computers").
//
// EyesKit is the whole app, for iPhone and for the Mac: the same code runs in a Mac window
// as a pretend phone (`eyes-mac`), which is how it is tried without a phone. The iPhone app
// is the Xcode project in ios/, around EyesKit.
import Foundation
import PackageDescription

// The Rust core built for the iPhone and for the simulator (`droidctl eyes ios` makes it).
// Build output: not in the repository. Without it the package still builds for the Mac.
let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent().path
let coreForPhones = FileManager.default.fileExists(atPath: here + "/build/DroidCoreLib.xcframework")

let package = Package(
    name: "eyes",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "EyesKit", targets: ["EyesKit"])],
    dependencies: [.package(path: "../ears")],
    targets: [
        .target(name: "EyesKit",
                dependencies: [.product(name: "DroidCore", package: "ears")]
                    + (coreForPhones ? [.target(name: "DroidCoreLib", condition: .when(platforms: [.iOS]))] : []),
                path: "Sources/EyesKit",
                // What the core needs on a phone beside Bluetooth.
                linkerSettings: [.linkedFramework("Security", .when(platforms: [.iOS])), .linkedFramework("SystemConfiguration", .when(platforms: [.iOS]))]),
        .executableTarget(name: "eyes-mac", dependencies: ["EyesKit"], path: "Sources/eyes-mac"),
    ] + (coreForPhones ? [.binaryTarget(name: "DroidCoreLib", path: "build/DroidCoreLib.xcframework")] : [])
)

// swift-tools-version: 5.9
// Droid Eyes: the phone app. A phone on a stand is a screen, a voice, ears and eyes for
// Claude on the Mac it is paired with (Droid Ears, "Receive from other computers").
//
// EyesKit is the whole app, for iPhone and for the Mac: the same code runs in a Mac window
// as a pretend phone (`eyes-mac`), which is how it is tried without a phone. The iPhone app
// is the Xcode project in ios/, around EyesKit.
import Foundation
import PackageDescription

// libeyes_app — this app's part of the Rust core (../../core): the phone's side of its
// connection to the Mac, and nothing of the droid. On the Mac it is a library `droidctl`
// builds and names (DROID_CORE_LIB); for an iPhone it is a framework holding the builds for
// the phone and for the simulator (`bin/build eyes ios` makes it; not in the repository).
let coreLibrary = ProcessInfo.processInfo.environment["DROID_CORE_LIB"]
    ?? NSHomeDirectory() + "/.claude-droid/build-core/lib"
let here = URL(fileURLWithPath: #filePath).deletingLastPathComponent().path
let coreForPhones = FileManager.default.fileExists(atPath: here + "/build/EyesAppLib.xcframework")

let package = Package(
    name: "eyes",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [.library(name: "EyesKit", targets: ["EyesKit"])],
    dependencies: [
        // The home session's terminal (MIT), as on the Mac: pinned to the same release.
        .package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.11.2")
    ],
    targets: [
        // The Rust core as this app sees it: the C headers, then the Swift bindings made
        // from them. Both are build output (see `core_for` in bin/droidctl).
        .target(name: "AppCoreFFI", path: "Sources/AppCoreFFI"),
        .target(name: "AppCore",
                dependencies: ["AppCoreFFI"] + (coreForPhones ? [.target(name: "EyesAppLib", condition: .when(platforms: [.iOS]))] : []),
                path: "Sources/AppCore",
                linkerSettings: [.unsafeFlags(["-L", coreLibrary], .when(platforms: [.macOS])),
                                 .linkedLibrary("eyes_app", .when(platforms: [.macOS]))]),
        // Licences: the notices of what it is built with (SwiftTerm), shipped inside the app.
        .target(name: "EyesKit", dependencies: ["AppCore", .product(name: "SwiftTerm", package: "SwiftTerm")], path: "Sources/EyesKit",
                resources: [.copy("Licences")]),
        .executableTarget(name: "eyes-mac", dependencies: ["EyesKit"], path: "Sources/eyes-mac"),
    ] + (coreForPhones ? [.binaryTarget(name: "EyesAppLib", path: "build/EyesAppLib.xcframework")] : [])
)

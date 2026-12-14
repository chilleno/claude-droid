// swift-tools-version: 5.9
// The droid's ears: push-to-talk / wake-name dictation with a live preview, on Parakeet v3
// through FluidAudio (CoreML). Built by `droidctl` with `swift build`.
import Foundation
import PackageDescription

// libears_app.a — this app's part of the Rust core (../../core): the crates Droid Ears is
// made of, in one library. `droidctl` builds it and says where it is (DROID_CORE_LIB, a
// folder in ~/.claude-droid/build-core): build output stays out of this folder, which is
// copied whole on every plugin install.
let coreLibrary = ProcessInfo.processInfo.environment["DROID_CORE_LIB"]
    ?? NSHomeDirectory() + "/.claude-droid/build-core/lib"

let package = Package(
    name: "ears",
    platforms: [.macOS(.v14)],
    dependencies: [
        // What this app shares with Droid Link: finding Claude Code, opening at login.
        .package(path: "../common"),
        // Pinned to a known-good commit; FluidAudio has no version tags we can rely on.
        .package(url: "https://github.com/FluidInference/FluidAudio.git", revision: "16780f04d2ece24f67d0fc00efccd0296491c1a8"),
        // The home session's terminal in the Sessions window (MIT). Pinned to a release: the
        // last one before its Metal renderer, whose shaders need Xcode's separately installed
        // Metal toolchain to build.
        .package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.11.2")
    ],
    targets: [
        // The Rust core as this app sees it: the C headers, then the Swift bindings made
        // from them, one file for each crate the app is made of. Both are build output
        // (see `core_for` in bin/droidctl) and are not edited by hand.
        .target(name: "AppCoreFFI", path: "Sources/AppCoreFFI"),
        .target(name: "AppCore", dependencies: ["AppCoreFFI"], path: "Sources/AppCore",
                linkerSettings: [.unsafeFlags(["-L", coreLibrary]), .linkedLibrary("ears_app"),
                                 // The droid is reached over Bluetooth.
                                 .linkedFramework("CoreBluetooth")]),
        // The Mac's translator, asked from a small program of its own (see Sources/translate).
        .executableTarget(name: "ears-translate", path: "Sources/translate"),
        .executableTarget(
            name: "ears",
            dependencies: [.product(name: "FluidAudio", package: "FluidAudio"), .product(name: "SwiftTerm", package: "SwiftTerm"), "AppCore",
                           .product(name: "ClaudeSetup", package: "common"), .product(name: "OpenAtLogin", package: "common")],
            path: "Sources/ears",
            linkerSettings: [
                // Embed Info.plist (microphone usage text) into the binary.
                .unsafeFlags(["-Xlinker", "-sectcreate", "-Xlinker", "__TEXT",
                              "-Xlinker", "__info_plist", "-Xlinker", "Info.plist"])
            ]
        )
    ]
)

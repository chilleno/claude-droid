// swift-tools-version: 5.9
// The droid's ears: push-to-talk / wake-name dictation with a live preview, on Parakeet v3
// through FluidAudio (CoreML). Built by `droidctl` with `swift build`.
import Foundation
import PackageDescription

// libdroid_core.a — the Rust core (../../core). `droidctl` builds it and says where it is
// (DROID_CORE_LIB, a folder in ~/.claude-droid/build-core): build output stays out of this
// folder, which is copied whole on every plugin install.
let coreLibrary = ProcessInfo.processInfo.environment["DROID_CORE_LIB"]
    ?? NSHomeDirectory() + "/.claude-droid/build-core/lib"

let package = Package(
    name: "ears",
    platforms: [.macOS(.v14), .iOS(.v17)],
    // The core, for the phone app's package (../eyes), which is built from the same core.
    products: [.library(name: "DroidCore", targets: ["DroidCore"])],
    dependencies: [
        // Pinned to a known-good commit; FluidAudio has no version tags we can rely on.
        .package(url: "https://github.com/FluidInference/FluidAudio.git", revision: "16780f04d2ece24f67d0fc00efccd0296491c1a8")
    ],
    targets: [
        // The Rust core: C header, then the Swift bindings generated from it. Both are build
        // output (see `build_core` in bin/droidctl) and are not edited by hand.
        .target(name: "droid_coreFFI", path: "Sources/droid_coreFFI"),
        .target(name: "DroidCore", dependencies: ["droid_coreFFI"], path: "Sources/DroidCore",
                linkerSettings: [// On the Mac the core is the library droidctl built. For an iPhone it
                                 // comes from the phone app's package (../eyes), as a framework
                                 // holding the builds for the phone and for the simulator.
                                 .unsafeFlags(["-L", coreLibrary], .when(platforms: [.macOS])),
                                 .linkedLibrary("droid_core", .when(platforms: [.macOS])),
                                 // The core talks to the droid over Bluetooth.
                                 .linkedFramework("CoreBluetooth")]),
        // The Mac's translator, asked from a small program of its own (see Sources/translate).
        .executableTarget(name: "ears-translate", path: "Sources/translate"),
        .executableTarget(
            name: "ears",
            dependencies: [.product(name: "FluidAudio", package: "FluidAudio"), "DroidCore"],
            path: "Sources/ears",
            linkerSettings: [
                // Embed Info.plist (microphone usage text) into the binary.
                .unsafeFlags(["-Xlinker", "-sectcreate", "-Xlinker", "__TEXT",
                              "-Xlinker", "__info_plist", "-Xlinker", "Info.plist"])
            ]
        )
    ]
)

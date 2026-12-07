// swift-tools-version: 5.9
// Droid Link: the small app for computers where Claude runs but nobody sits. It hands their
// questions, permissions and notices to the Mac where you answer, and brings the answers
// back. A program of its own: nothing of the droid, of Bluetooth or of dictation is in it.
import Foundation
import PackageDescription

// liblink_app.a — this app's part of the Rust core (../../core): Claude's questions,
// pairing, handing on. `droidctl` builds it and says where it is (DROID_CORE_LIB).
let coreLibrary = ProcessInfo.processInfo.environment["DROID_CORE_LIB"]
    ?? NSHomeDirectory() + "/.claude-droid/build-core/lib"

let package = Package(
    name: "link",
    platforms: [.macOS(.v14)],
    dependencies: [.package(path: "../common")],
    targets: [
        // The Rust core as this app sees it: the C headers, then the Swift bindings made
        // from them. Both are build output (see `core_for` in bin/droidctl).
        .target(name: "AppCoreFFI", path: "Sources/AppCoreFFI"),
        .target(name: "AppCore", dependencies: ["AppCoreFFI"], path: "Sources/AppCore",
                linkerSettings: [.unsafeFlags(["-L", coreLibrary]), .linkedLibrary("link_app")]),
        .executableTarget(name: "link",
                          dependencies: ["AppCore", .product(name: "ClaudeSetup", package: "common"), .product(name: "OpenAtLogin", package: "common")],
                          path: "Sources/link"),
    ]
)

// swift-tools-version: 5.9
// What more than one app needs, and neither owns: finding Claude Code and adding an app's
// plugin to it (ClaudeSetup), and opening an app at login (OpenAtLogin). Two small
// libraries, each with one job; an app takes the one it uses.
import PackageDescription

let package = Package(
    name: "common",
    platforms: [.macOS(.v14)],
    products: [
        .library(name: "ClaudeSetup", targets: ["ClaudeSetup"]),
        .library(name: "OpenAtLogin", targets: ["OpenAtLogin"]),
    ],
    targets: [
        .target(name: "ClaudeSetup", path: "Sources/ClaudeSetup"),
        .target(name: "OpenAtLogin", path: "Sources/OpenAtLogin"),
    ]
)

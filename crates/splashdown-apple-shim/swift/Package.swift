// swift-tools-version:5.9
// Static library exposing Apple's on-device speech and language models to
// Rust through a small C ABI. Built by ../build.rs.
import PackageDescription

let package = Package(
    name: "SplashdownAppleShim",
    platforms: [.macOS(.v12)],
    products: [
        .library(name: "SplashdownAppleShim", type: .static, targets: ["SplashdownAppleShim"]),
    ],
    targets: [
        .target(
            name: "SplashdownAppleShim",
            swiftSettings: [
                // FoundationModels (macOS 26+), AppIntents (macOS 13+), and
                // ScreenCaptureKit (macOS 12.3+) don't exist on macOS 12.0.
                // Don't let Swift emit strong autolink entries; .cargo/config.toml
                // weak-links them so the app still launches on macOS 12.
                .unsafeFlags([
                    "-Xfrontend", "-disable-autolink-framework", "-Xfrontend", "FoundationModels",
                    "-Xfrontend", "-disable-autolink-framework", "-Xfrontend", "AppIntents",
                    "-Xfrontend", "-disable-autolink-framework", "-Xfrontend", "ScreenCaptureKit",
                ]),
            ]
        ),
    ]
)

// swift-tools-version: 6.0
// The macOS search panel (section 13, WD3).
import PackageDescription

// The Rust tray icon renderer's static library, which
// scripts/build-rust-library.sh builds with cargo and places here before any
// swift build, named for its profile. SwiftPM cannot run cargo itself, so the
// library is found in this fixed folder under the package's own ignored
// build folder (README.md).
let rustLibraryDirectory = Context.packageDirectory + "/.build/tfii-drawn-panel-ffi"

let package = Package(
  name: "TfiiPanel",
  // The oldest macOS the panel compiles for and CI tests on (WD11).
  platforms: [.macOS("15.0")],
  targets: [
    // The protocol types, generated from shared/protocol by tfii-swift-codegen.
    .target(name: "TfiiProtocol"),
    // Pure logic with no AppKit: the double tap detector, trigger parsing and themes.
    .target(name: "TfiiPanelCore"),
    // The C ABI of shared/rust/tfii-drawn-panel-ffi: the tray icon renderer.
    .systemLibrary(name: "CTfiiDrawnPanelFFI"),
    .systemLibrary(name: "CTfiiDrawnPanelFFIDebugLink"),
    .systemLibrary(name: "CTfiiDrawnPanelFFIReleaseLink"),
    // What the panel does, with no AppKit: the daemon client, the view model,
    // the summon link, the tray menu, the settings, and the bundled resources.
    // It links the Rust library too, for the displayable text rule
    // ProviderText.swift calls, chosen by profile as the interface's is.
    .target(
      name: "TfiiPanelModel",
      dependencies: [
        "TfiiProtocol", "TfiiPanelCore", "CTfiiDrawnPanelFFI", "CTfiiDrawnPanelFFIDebugLink",
        "CTfiiDrawnPanelFFIReleaseLink",
      ],
      resources: [.copy("Themes"), .copy("Fonts")],
      linkerSettings: [.unsafeFlags(["-L", rustLibraryDirectory])]
    ),
    // The AppKit side: the panel window, the tray icon, and the summon monitors.
    .target(
      name: "TfiiPanelInterface",
      dependencies: [
        "TfiiProtocol", "TfiiPanelCore", "TfiiPanelModel", "CTfiiDrawnPanelFFI",
        "CTfiiDrawnPanelFFIDebugLink", "CTfiiDrawnPanelFFIReleaseLink",
      ],
      // The search path is one folder for both profiles. SwiftPM's default
      // build system ignores a configuration condition on linker settings,
      // so the profile's library is chosen by which link module
      // TrayIconRenderer.swift imports (scripts/check-release-link.sh).
      linkerSettings: [.unsafeFlags(["-L", rustLibraryDirectory])]
    ),
    .executableTarget(name: "TfiiPanel", dependencies: ["TfiiPanelInterface"]),
    .testTarget(name: "TfiiProtocolTests", dependencies: ["TfiiProtocol"]),
    .testTarget(name: "TfiiPanelCoreTests", dependencies: ["TfiiPanelCore"]),
    .testTarget(
      name: "TfiiPanelModelTests",
      dependencies: ["TfiiProtocol", "TfiiPanelCore", "TfiiPanelModel"]
    ),
    .testTarget(
      name: "TfiiPanelInterfaceTests",
      dependencies: ["TfiiProtocol", "TfiiPanelCore", "TfiiPanelModel", "TfiiPanelInterface"]
    ),
  ]
)

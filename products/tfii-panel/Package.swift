// swift-tools-version: 6.0
// The macOS search panel (section 13, WD3).
import PackageDescription

let package = Package(
  name: "TfiiPanel",
  // The only macOS version verified so far (WD11).
  platforms: [.macOS("27.2")],
  targets: [
    // The protocol types, generated from shared/protocol by tfii-swift-codegen.
    .target(name: "TfiiProtocol"),
    // Pure logic with no AppKit: the double tap detector and trigger parsing.
    .target(name: "TfiiPanelCore"),
    .executableTarget(name: "TfiiPanel", dependencies: ["TfiiProtocol", "TfiiPanelCore"]),
    .testTarget(name: "TfiiProtocolTests", dependencies: ["TfiiProtocol"]),
    .testTarget(name: "TfiiPanelCoreTests", dependencies: ["TfiiPanelCore"]),
  ]
)

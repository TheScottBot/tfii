// swift-tools-version: 6.0
// The macOS search panel (section 13, WD3). Empty until WE9; WE1 builds it so
// the formatter and compiler run in CI from the first phase.
import PackageDescription

let package = Package(
  name: "TfiiPanel",
  // The only macOS version verified so far (WD11).
  platforms: [.macOS("27.2")],
  targets: [
    .executableTarget(name: "TfiiPanel")
  ]
)

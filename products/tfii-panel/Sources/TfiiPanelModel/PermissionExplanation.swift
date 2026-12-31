// What the panel says about the one permission tfii needs, before macOS shows
// its own warnings (section 13, The permission window). What is said, and when,
// is decided here and in the coordinator; the interface layer only shows it.

import Foundation
import TfiiProtocol

/// How macOS gives the permission, which changed in 27.3. The one place that
/// tells the versions apart.
public enum MacOSPermission {
  /// Whether macOS calls it System & App Protection Override, lets a person
  /// choose applications one at a time, and gives modifier changes to an
  /// application allowed nothing. Seen on 27.3.1, and not on 27.2.1.
  public static func isProtectionOverride(on version: OperatingSystemVersion) -> Bool {
    (version.majorVersion, version.minorVersion) >= (27, 3)
  }
}

public struct PermissionExplanation: Equatable, Sendable {
  /// The page of System Settings with the permission: the one address the
  /// panel ever opens, and only when its button is pressed (WR1).
  public static let settingsAddress =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"

  public let title: String
  public let message: String
  /// The default button.
  public let openSettingsButton: String
  public let notNowButton: String

  public static func forMacOS(_ version: OperatingSystemVersion) -> PermissionExplanation {
    PermissionExplanation(
      title: "Let tfii see your windows",
      message: (MacOSPermission.isProtectionOverride(on: version)
        ? protectionOverride : accessibility).joined(separator: "\n\n"),
      openSettingsButton: "Open System Settings", notNowButton: "Not Now")
  }

  private static let protectionOverride = [
    "tfii needs one permission, to see your windows and bring them to the front. "
      + "macOS calls it System & App Protection Override.",
    "In System Settings, press the plus button and choose tfii-provider-macos-windows, "
      + "under Recently Requested.",
    "macOS then shows several red warnings, the same for any app that asks for this. "
      + "They list everything such an app could do, not what tfii does. "
      + "The permission is wide, so give it only to an app you trust.",
    "tfii uses it to read the titles of windows and to bring a window to the front. "
      + "It sends nothing off your Mac.",
    "Choose Apps works too: tfii then lists each other app by its name alone. "
      + "An app you choose is allowed until tomorrow, unless you set it to At Any Time. "
      + "To change your choice later, open the same entry on that page.",
  ]

  private static let accessibility = [
    "tfii needs one permission, Accessibility, to see your windows and bring them to the front.",
    "In System Settings, under Accessibility, switch on tfii-provider-macos-windows. "
      + "Switch on tfii too, or its double tap does nothing.",
    "The permission is wide: an app that has it can read and control other apps. "
      + "tfii uses it to read the titles of windows and to bring a window to the front. "
      + "It sends nothing off your Mac.",
  ]
}

/// What a person did in the permission window.
public enum PermissionExplanationAnswer: Equatable, Sendable {
  /// The window stays open, since its steps are for System Settings.
  case openSettings
  /// Not Now, or the window closed: it is no longer shown.
  case notNow
}

/// Shows the explanation: a window in the interface layer, a double in tests.
@MainActor
public protocol PermissionExplanationPresenter: AnyObject {
  /// Shows it in front of other windows, again if it is already open.
  func show(
    _ explanation: PermissionExplanation,
    onAnswer: @escaping @MainActor (PermissionExplanationAnswer) -> Void)
  /// Closes it, giving no answer.
  func close()
}

/// What the daemon says of the window provider's permission.
enum WindowPermission: Equatable {
  /// Every session of the provider works.
  case granted
  /// Missing for every application, or for some.
  case missing
  /// Not told: no daemon, no provider, or another fault.
  case unknown

  static let providerIdentifier = "macos-windows"

  init(_ linkState: DaemonLinkState) {
    guard case .connected(let providers?) = linkState else {
      self = .unknown
      return
    }
    let statuses =
      providers
      .filter { provider in provider.providerId.value == Self.providerIdentifier }
      .flatMap { provider in provider.sessions.elements.map(\.status) }
    let isMissing = statuses.contains { status in
      if case .degraded(.permissionMissing, _) = status { true } else { false }
    }
    if isMissing {
      self = .missing
    } else if !statuses.isEmpty, statuses.allSatisfy({ status in status == .healthy }) {
      self = .granted
    } else {
      self = .unknown
    }
  }
}

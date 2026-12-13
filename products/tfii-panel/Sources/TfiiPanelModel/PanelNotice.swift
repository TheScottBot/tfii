// The panel's notices and the words for the protocol's reasons, each written
// once (datum 0.7). A notice is shown as text beside an icon, never by colour
// alone (datum 0.16), and announced to assistive technology.

import TfiiProtocol

/// A failure or refusal the panel shows until the next search succeeds.
public enum PanelNotice: Equatable, Sendable {
  case daemonUnreachable(explanation: String)
  case daemonCallFailed(explanation: String)
  case queryTooLong(maximumCharacters: Int)
  case queryRefused(message: String)
  case focusFailed(reason: FocusFailure, detail: String?)
  case thingGone
  case panelNotFocused

  public var text: String {
    switch self {
    case .daemonUnreachable(let explanation):
      "tfiid cannot be reached: \(explanation)"
    case .daemonCallFailed(let explanation):
      "tfiid did not complete the request: \(explanation)"
    case .queryTooLong(let maximumCharacters):
      "The search is longer than \(maximumCharacters) characters, so it was not sent."
    case .queryRefused(let message):
      "The search was refused: \(message)"
    case .focusFailed(let reason, let detail):
      "Could not focus it: \(ReasonText.focusFailure(reason))."
        + (detail.map { text in text.isEmpty ? "" : " \(text)" } ?? "")
    case .thingGone:
      "It is no longer open."
    case .panelNotFocused:
      "The panel could not take keyboard focus, so typing goes to the window behind it."
    }
  }
}

/// The words for each reason the protocol carries.
public enum ReasonText {
  static let permissionMissing = "a permission is missing"

  public static func focusFailure(_ reason: FocusFailure) -> String {
    switch reason {
    case .timedOut: "the provider did not answer in time"
    case .applicationNotActivated: "the application did not come forward"
    case .foregroundRefused: "the system refused to bring it forward"
    case .elevatedTarget: "it belongs to a program running with higher rights"
    case .permissionMissing: permissionMissing
    case .providerUnavailable: "its provider is not running"
    case .other: "its provider could not focus it"
    }
  }

  public static func notFocusable(_ reason: NotFocusableReason) -> String {
    switch reason {
    case .permissionMissing: permissionMissing
    case .providerDegraded: "its provider is degraded"
    case .unsupported: "its provider cannot focus it"
    case .other: "its provider says so"
    }
  }

  public static func degraded(_ reason: DegradedReason) -> String {
    switch reason {
    case .permissionMissing: permissionMissing
    case .apiUnavailable: "a system interface is unavailable"
    case .internalError: "an internal error"
    case .other: "another problem"
    }
  }
}

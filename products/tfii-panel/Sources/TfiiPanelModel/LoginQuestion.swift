// The question the panel asks once, on its first launch, about Start at
// login (DM1, T27). The installer changes no login setting, so the panel
// asks, and registers itself only on a yes, through the tray menu's own
// Start at login. What is asked, and when, is decided here and in the
// coordinator; the interface layer only shows the question.

/// What the panel asks.
public struct LoginQuestion: Equatable, Sendable {
  public static let standard = LoginQuestion(
    title: "Start tfii at login?",
    message:
      "The panel is then ready to summon whenever you log in. "
      + "Start at login in the tray menu changes this at any time.",
    startButton: "Start at login", notNowButton: "Not now")

  public let title: String
  public let message: String
  /// The default button: a yes.
  public let startButton: String
  /// The other button: a no.
  public let notNowButton: String
}

/// How the question ended.
public enum LoginQuestionAnswer: Equatable, Sendable {
  case startAtLogin
  case notNow
  /// Closed without either button: counted as answered, so not asked again.
  case dismissed
}

/// Shows the question and waits for its answer without blocking the app:
/// a window in the interface layer, a double in tests.
@MainActor
public protocol LoginQuestionPresenter: AnyObject {
  func ask(_ question: LoginQuestion) async -> LoginQuestionAnswer
}

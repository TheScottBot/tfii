// Which panel a summon shows (section 13, WD21): the `native` or `drawn`
// setting, decided at each summon so a change takes effect at the next one.
// The native panel is forced while VoiceOver runs, since its controls are
// AppKit's own, and the reason is shown (WE14).

/// A summon's panel, and why it is not the one chosen when it is not.
public struct PanelStyleDecision: Equatable, Sendable {
  public let style: PanelStyle
  public let notice: String?

  public init(style: PanelStyle, notice: String?) {
    self.style = style
    self.notice = notice
  }
}

public enum PanelStyleChoice {
  public static let screenReaderNotice =
    "VoiceOver is running, so the native panel is shown in place of the drawn panel"

  public static func decide(
    setting: PanelStyle, screenReaderRunning: Bool, drawnPanelAvailable: Bool
  ) -> PanelStyleDecision {
    switch setting {
    case .native:
      return PanelStyleDecision(style: .native, notice: nil)
    case .drawn:
      if !drawnPanelAvailable {
        return PanelStyleDecision(
          style: .native, notice: PanelCoordinator.drawnPanelNotBuiltNotice)
      }
      if screenReaderRunning {
        return PanelStyleDecision(style: .native, notice: screenReaderNotice)
      }
      return PanelStyleDecision(style: .drawn, notice: nil)
    }
  }
}

// Which panel presents the view model (section 13, WD21): the native or the
// drawn, chosen at each summon and kept until the panel is dismissed, so a
// change of the setting, or VoiceOver starting, takes effect at the next
// summon and never swaps a panel under the person typing in it.

import TfiiPanelModel

/// A panel that shows the view model: the native panel or the drawn one.
@MainActor
public protocol PanelPresenter: AnyObject {
  /// Brings the panel into line with the view model, shown or hidden.
  func render()
  /// Gives back whatever the panel keeps only while shown.
  func releaseWhileHidden()
  /// Why the panel could not show the view model, when it could not.
  var presentationProblem: String? { get }
}

@MainActor
public final class PanelPresenterRouter {
  /// The panel shown, while one is.
  public private(set) var activeStyle: PanelStyle?

  private let native: any PanelPresenter
  private let drawn: any PanelPresenter
  private let chooseStyle: @MainActor () -> PanelStyle
  private let reportProblem: @MainActor (String) -> Void
  /// Set while a style is being chosen: choosing may change the view
  /// model's standing notices, and that change is drawn once the choice is
  /// made rather than by a panel not yet chosen.
  private var choosing = false

  public init(
    viewModel: PanelViewModel, native: any PanelPresenter, drawn: any PanelPresenter,
    chooseStyle: @escaping @MainActor () -> PanelStyle,
    reportProblem: @escaping @MainActor (String) -> Void = { _ in }
  ) {
    self.native = native
    self.drawn = drawn
    self.chooseStyle = chooseStyle
    self.reportProblem = reportProblem
    viewModel.onChange = { [weak self] changed in
      self?.viewModelChanged(changed)
    }
  }

  /// Renders the panel shown, if one is, such as after a restyle.
  public func renderShown() {
    guard let activeStyle else { return }
    presenter(for: activeStyle).render()
  }

  private func presenter(for style: PanelStyle) -> any PanelPresenter {
    switch style {
    case .native: native
    case .drawn: drawn
    }
  }

  private func viewModelChanged(_ viewModel: PanelViewModel) {
    guard !choosing else { return }
    if activeStyle == nil {
      guard viewModel.isShown else { return }
      choosing = true
      activeStyle = chooseStyle()
      choosing = false
    }
    guard let style = activeStyle else { return }
    let shown = presenter(for: style)
    shown.render()
    // A drawn panel that cannot draw stays up until the native panel has
    // taken its place, so the panel never vanishes; then it is hidden, and
    // the reason is passed on to be shown.
    if style == .drawn, viewModel.isShown, let problem = shown.presentationProblem {
      activeStyle = .native
      choosing = true
      reportProblem(problem)
      choosing = false
      native.render()
      shown.releaseWhileHidden()
      return
    }
    if !viewModel.isShown {
      shown.releaseWhileHidden()
      activeStyle = nil
    }
  }
}

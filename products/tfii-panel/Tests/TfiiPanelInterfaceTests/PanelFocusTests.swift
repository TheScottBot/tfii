import AppKit
import TfiiPanelCore
import TfiiPanelInterface
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// A window double: records what the controller asks and reports the key
/// status the test sets, since a real window's key status needs a running
/// app with a screen.
@MainActor
final class PanelSurfaceDouble: PanelSurface {
  var isVisible = false
  var isKeyWindow = false
  /// Whether asking for focus makes it key, as it does on the Mac.
  var becomesKeyWhenAsked = true
  private(set) var presentations = 0
  private(set) var focusRequests = 0
  private(set) var hides = 0

  func present() {
    presentations += 1
    isVisible = true
    isKeyWindow = becomesKeyWhenAsked
  }

  func takeFocus() {
    focusRequests += 1
    isKeyWindow = becomesKeyWhenAsked
  }

  func hide() {
    hides += 1
    isVisible = false
    isKeyWindow = false
  }
}

/// Section 13: the link and the trigger summon the panel with focus, also
/// when it is already shown without it, and a panel that could not take
/// focus says so.
@MainActor
final class PanelFocusTests: UnseenWindowsTestCase {
  private func makeController(surface: PanelSurfaceDouble) throws -> (
    PanelWindowController, PanelViewModel
  ) {
    _ = NSApplication.shared
    let viewModel = PanelViewModel(client: FixedClient(results: []), log: PanelLog { _ in })
    let thyme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let controller = PanelWindowController(
      viewModel: viewModel, styleSheet: PanelStyleSheet(theme: thyme, preferences: .none),
      announce: { _ in }, makeSurface: { _, _ in surface })
    return (controller, viewModel)
  }

  func testAHiddenPanelIsPresentedOnceAndHiddenOnDismissal() async throws {
    let surface = PanelSurfaceDouble()
    let (controller, viewModel) = try makeController(surface: surface)
    await viewModel.summon(by: .trigger)
    XCTAssertEqual(surface.presentations, 1)
    XCTAssertEqual(surface.focusRequests, 0)
    XCTAssertNil(viewModel.notice)
    viewModel.dismiss(.escape)
    XCTAssertEqual(surface.hides, 1)
    withExtendedLifetime(controller) {}
  }

  func testASummonOfAShownPanelWithoutFocusTakesFocusAgain() async throws {
    let surface = PanelSurfaceDouble()
    let (controller, viewModel) = try makeController(surface: surface)
    await viewModel.summon(by: .trigger)
    surface.isKeyWindow = false
    await viewModel.summon(by: .link)
    XCTAssertEqual(surface.presentations, 1)
    XCTAssertEqual(surface.focusRequests, 1)
    XCTAssertTrue(surface.isKeyWindow)
    surface.isKeyWindow = false
    await viewModel.summon(by: .trayMenu)
    XCTAssertEqual(surface.focusRequests, 2)
    withExtendedLifetime(controller) {}
  }

  func testOnlyASummonAsksForFocusNeverAnotherChange() async throws {
    let surface = PanelSurfaceDouble()
    let (controller, viewModel) = try makeController(surface: surface)
    await viewModel.summon(by: .link)
    surface.isKeyWindow = false
    await viewModel.queryChanged(to: "notes")
    viewModel.setStandingNotices(["something"])
    XCTAssertEqual(surface.focusRequests, 0)
    surface.isKeyWindow = true
    await viewModel.summon(by: .link)
    XCTAssertEqual(surface.focusRequests, 0, "a panel that has focus is left as it is")
    withExtendedLifetime(controller) {}
  }

  func testAPanelThatCannotTakeFocusIsShownSayingSo() async throws {
    let surface = PanelSurfaceDouble()
    surface.becomesKeyWhenAsked = false
    let (controller, viewModel) = try makeController(surface: surface)
    await viewModel.summon(by: .link)
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
    XCTAssertTrue(viewModel.isShown)
    XCTAssertEqual(controller.noticeLines.map(\.text), [PanelNotice.panelNotFocused.text])
    await viewModel.summon(by: .link)
    XCTAssertEqual(surface.focusRequests, 1)
    XCTAssertEqual(viewModel.notice, .panelNotFocused)
  }
}

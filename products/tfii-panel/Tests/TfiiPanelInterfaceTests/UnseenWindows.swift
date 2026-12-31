import AppKit
import TfiiPanelInterface
import TfiiPanelModel
import XCTest

/// In seconds, what stands behind a wait, only to end a test that would
/// otherwise never end. It is never how a test passes.
let interfaceBackstop = 30.0

/// The interface tests show real panels and a real status item, which must
/// never reach the screen of whoever runs the tests (T21): they once left a
/// block of search panels down the author's screen on every push.
///
/// A panel here is fully transparent, so the window server composites
/// nothing for it, and lets every click through, so it can take no click
/// meant for a window beneath it. It is ordered in without being given the
/// keyboard: a panel that takes it, seen or not, takes the keys typed into
/// whatever application is in use. Everything else is as shown for real: it
/// is ordered in on the screen with the pointer, takes its frame, its scale
/// and its first responder, and reports itself visible. A window moved off
/// every screen would also be unseen, but its scale would then come from no
/// screen, which the drawn panel's tests compare with the pointer's screen.
@MainActor
enum UnseenWindows {
  /// The real surface for a panel no one sees.
  static func surface(
    panel: PanelWindow, firstResponder: NSResponder,
    pointerLocation: @escaping @MainActor () -> NSPoint = { NSEvent.mouseLocation }
  ) -> PanelWindowSurface {
    makeUnseen(panel)
    return PanelWindowSurface(
      panel: panel, firstResponder: firstResponder,
      bringToFront: { panel in panel.orderFrontRegardless() }, pointerLocation: pointerLocation)
  }

  /// The middle of the screen with the most pixels to a unit, where a panel
  /// costs the most to draw, so that a cost measured there is the same
  /// wherever the pointer happens to be.
  static func sharpestScreenMiddle() -> NSPoint {
    let sharpest = NSScreen.screens.max { one, other in
      one.backingScaleFactor < other.backingScaleFactor
    }
    let frame = sharpest?.frame ?? .zero
    return NSPoint(x: frame.midX, y: frame.midY)
  }

  /// The real surface for a native panel no one sees.
  static func surface(panel: PanelWindow, queryField: NSTextField) -> PanelWindowSurface {
    surface(panel: panel, firstResponder: queryField)
  }

  /// A drawn panel in Thyme that no one sees, drawn again as its view model
  /// changes.
  static func drawnPanel(
    viewModel: PanelViewModel,
    pointerLocation: @escaping @MainActor () -> NSPoint = { NSEvent.mouseLocation }
  ) throws -> DrawnPanelController {
    let theme = try PanelResources.loadBuiltInTheme(.thyme).get().theme
    let controller = DrawnPanelController(
      viewModel: viewModel, styleSheet: PanelStyleSheet(theme: theme, preferences: .none),
      announce: { _ in },
      makeSurface: { panel, firstResponder in
        KeyedWindowSurface(
          surface(
            panel: panel, firstResponder: firstResponder, pointerLocation: pointerLocation))
      })
    viewModel.onChange = { [weak controller] _ in controller?.render() }
    return controller
  }

  /// A status item whose window in the menu bar is fully transparent. The
  /// menu bar still makes room for it while the test runs, which is the one
  /// trace a test leaves: the item is removed when the test ends.
  static func statusItemController(target: TrayMenuTarget) -> StatusItemController {
    let controller = StatusItemController(target: target)
    if let window = controller.button?.window {
      makeUnseen(window)
    }
    return controller
  }

  /// The first launch question about Start at login, whose window is made
  /// unseen before it is ever ordered in, and brought to the front by
  /// `bringToFront`, which in a test must not activate the test runner.
  static func loginQuestion(
    bringToFront: @escaping @MainActor (NSWindow) -> Void
  ) -> LoginQuestionWindow {
    LoginQuestionWindow(prepareWindow: makeUnseen, bringToFront: bringToFront)
  }

  /// The window that explains the permission, unseen in the same way.
  static func permission(
    bringToFront: @escaping @MainActor (NSWindow) -> Void
  ) -> PermissionWindow {
    PermissionWindow(prepareWindow: makeUnseen, bringToFront: bringToFront)
  }

  /// A window with nothing in it, for what is drawn while a panel is hidden.
  /// Every interface test case orders it out at the end of the test.
  static func emptyWindow() -> NSWindow {
    let window = EmptyWindow(
      contentRect: NSRect(origin: sharpestScreenMiddle(), size: NSSize(width: 1, height: 1)),
      styleMask: .borderless, backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    makeUnseen(window)
    return window
  }

  final class EmptyWindow: NSWindow {}

  private static func makeUnseen(_ window: NSWindow) {
    window.alphaValue = 0
    window.ignoresMouseEvents = true
  }

  /// What decides whether a person could see a window.
  struct WindowFacts: Equatable {
    let isVisible: Bool
    let alphaValue: CGFloat
    let frame: NSRect
  }

  /// The windows a person could see: ordered in, not fully transparent,
  /// and over some screen. Pure, so it is tested on described windows.
  nonisolated static func seen(_ windows: [WindowFacts], screenFrames: [NSRect]) -> [WindowFacts] {
    windows.filter { window in
      window.isVisible && window.alphaValue > 0
        && screenFrames.contains { screenFrame in screenFrame.intersects(window.frame) }
    }
  }

  /// This process's windows a person could see now.
  static func seenNow() -> [NSWindow] {
    let screenFrames = NSScreen.screens.map(\.frame)
    return (NSApp?.windows ?? []).filter { window in
      !seen(
        [
          WindowFacts(
            isVisible: window.isVisible, alphaValue: window.alphaValue, frame: window.frame)
        ],
        screenFrames: screenFrames
      ).isEmpty
    }
  }
}

/// Every interface test case: each test ends with no window of this
/// process that a person could see, or fails naming it, and with no panel
/// left ordered in for the next test.
@MainActor
class UnseenWindowsTestCase: XCTestCase {
  override func tearDown() async throws {
    for window in UnseenWindows.seenNow() {
      XCTFail("a window could be seen on the screen: \(type(of: window)) at \(window.frame)")
    }
    for window in NSApp?.windows ?? []
    where (window is PanelWindow || window is UnseenWindows.EmptyWindow) && window.isVisible {
      window.orderOut(nil)
    }
    try await super.tearDown()
  }
}

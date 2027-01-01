import AppKit
import Carbon.HIToolbox
import TfiiPanelCore
import TfiiPanelInterface
import TfiiPanelModel
import XCTest

/// The tray menu as AppKit shows it, from the tested presentation data, and
/// the menu bar keyboard and screen reader route to it (section 13).
@MainActor
final class TrayMenuBuilderTests: UnseenWindowsTestCase {
  override func setUp() async throws {
    try await super.setUp()
    // A menu sends its actions through the shared application.
    _ = NSApplication.shared
  }

  private func presentation(standingProblems: [String] = []) -> TrayPresentation {
    TrayMenu.presentation(
      for: TrayMenuInputs(
        linkState: .unreachable(explanation: "no such file or directory"), trigger: .standard,
        panelStyle: .native, themeNames: ["Thyme", "System"], currentThemeName: "System",
        startAtLogin: .on, standingProblems: standingProblems))
  }

  func testEveryEntryBecomesAMenuItemInOrderWithStatusLinesNotChosen() {
    var performed: [TrayMenuCommand] = []
    let target = TrayMenuTarget { command in performed.append(command) }
    let menu = TrayMenuBuilder.menu(for: presentation(), target: target)
    XCTAssertEqual(
      menu.items.map(\.title),
      [
        "tfiid cannot be reached: no such file or directory", "", "Search (double right-command)",
        "", "Panel style", "Theme", "Start at login", "", "Quit",
      ])
    XCTAssertFalse(menu.items[0].isEnabled)
    XCTAssertNil(menu.items[0].action)
    XCTAssertTrue(menu.items[1].isSeparatorItem)
    XCTAssertEqual(menu.items[6].state, .on)
    let themes = try? XCTUnwrap(menu.items[5].submenu)
    XCTAssertEqual(themes?.items.map(\.title), ["Thyme", "System"])
    XCTAssertEqual(themes?.items.map(\.state), [.off, .on])
  }

  func testChoosingAnItemPerformsItsCommand() throws {
    var performed: [TrayMenuCommand] = []
    let target = TrayMenuTarget { command in performed.append(command) }
    let menu = TrayMenuBuilder.menu(for: presentation(), target: target)
    menu.performActionForItem(at: 2)
    menu.performActionForItem(at: 8)
    let themes = try XCTUnwrap(menu.items[5].submenu)
    themes.performActionForItem(at: 0)
    XCTAssertEqual(performed, [.search, .quit, .chooseTheme("Thyme")])
  }

  func testQuitHasItsStandardKeyEquivalent() {
    let menu = TrayMenuBuilder.menu(for: presentation(), target: TrayMenuTarget { _ in })
    XCTAssertEqual(menu.items.last?.keyEquivalent, "q")
    XCTAssertEqual(menu.items.last?.keyEquivalentModifierMask, .command)
  }

  func testTheStatusItemCarriesTheAccessibleDescriptionAsLabelAndTooltip() throws {
    let controller = UnseenWindows.statusItemController(target: TrayMenuTarget { _ in })
    defer { controller.remove() }
    let shown = presentation(standingProblems: ["Accessibility is not granted"])
    controller.update(presentation: shown, style: .template, visible: true)
    let button = try XCTUnwrap(controller.button)
    XCTAssertEqual(button.accessibilityLabel(), shown.accessibleDescription)
    XCTAssertEqual(button.toolTip, shown.accessibleDescription)
    XCTAssertTrue(shown.accessibleDescription.contains("cannot be reached"))
    XCTAssertTrue(button.image?.isTemplate ?? false)
    XCTAssertEqual(controller.drawnState, .muted)
    XCTAssertTrue(controller.isVisible)
  }

  /// macOS moves a tooltip already showing to the pointer each time it is
  /// set, and the icon is brought up to date every 30 seconds.
  func testTheTooltipIsSetOnlyWhenItSaysSomethingElse() throws {
    let controller = UnseenWindows.statusItemController(target: TrayMenuTarget { _ in })
    defer { controller.remove() }
    controller.update(presentation: presentation(), style: .template, visible: true)
    let button = try XCTUnwrap(controller.button)
    var tooltipsSet: [String?] = []
    let observation = button.observe(\.toolTip, options: [.new]) { _, change in
      tooltipsSet.append(change.newValue ?? nil)
    }
    defer { observation.invalidate() }
    controller.update(presentation: presentation(), style: .template, visible: true)
    XCTAssertEqual(tooltipsSet, [])
    let changed = presentation(standingProblems: ["Accessibility is not granted"])
    controller.update(presentation: changed, style: .template, visible: true)
    XCTAssertEqual(tooltipsSet, [nil, changed.accessibleDescription])
  }

  func testHidingTheIconHidesOnlyTheIcon() {
    let controller = UnseenWindows.statusItemController(target: TrayMenuTarget { _ in })
    defer { controller.remove() }
    controller.update(presentation: presentation(), style: .template, visible: false)
    XCTAssertFalse(controller.isVisible)
  }

  func testAChordIsRegisteredWithCarbonsModifierBitsAndTheKeysVirtualCode() throws {
    let chord = try KeyChord(modifiers: [.option, .command], key: .space)
    let registration = ChordHotKey.carbonRegistration(for: chord)
    XCTAssertEqual(registration.modifiers, UInt32(optionKey | cmdKey))
    XCTAssertEqual(registration.keyCode, UInt32(kVK_Space))
    let everyModifier = try KeyChord(modifiers: Set(ModifierFamily.allCases), key: .letterA)
    XCTAssertEqual(
      ChordHotKey.carbonRegistration(for: everyModifier).modifiers,
      UInt32(controlKey | optionKey | shiftKey | cmdKey))
    XCTAssertEqual(ChordHotKey.carbonRegistration(for: everyModifier).keyCode, UInt32(kVK_ANSI_A))
  }
}

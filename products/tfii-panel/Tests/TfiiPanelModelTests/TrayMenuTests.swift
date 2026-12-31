import Foundation
import TfiiPanelCore
import TfiiPanelModel
import TfiiProtocol
import XCTest

final class TrayMenuTests: XCTestCase {
  private func inputs(
    linkState: DaemonLinkState = .connected(providers: []),
    standingProblems: [String] = [],
    startAtLogin: StartAtLoginState = .off
  ) -> TrayMenuInputs {
    TrayMenuInputs(
      linkState: linkState, trigger: .standard, panelStyle: .native,
      themeNames: ["Thyme", "System", "Midnight"], currentThemeName: "Thyme",
      startAtLogin: startAtLogin, standingProblems: standingProblems)
  }

  private let healthyWindows = SampleThings.provider(
    "macos-windows", name: "Windows", sessions: [.healthy])

  func testTheMenuHoldsStatusSearchStyleThemeLoginAndQuitInThatOrder() {
    let menu = TrayMenu.presentation(
      for: inputs(linkState: .connected(providers: [healthyWindows])))
    XCTAssertEqual(
      menu.entries,
      [
        .status("tfiid is connected"),
        .status("Windows: working"),
        .separator,
        .action(title: "Search (double right-command)", command: .search, checked: false),
        .separator,
        .submenu(
          title: "Panel style",
          entries: [
            .action(title: "Native", command: .choosePanelStyle(.native), checked: true),
            .action(title: "Drawn", command: .choosePanelStyle(.drawn), checked: false),
          ]),
        .submenu(
          title: "Theme",
          entries: [
            .action(title: "Thyme", command: .chooseTheme("Thyme"), checked: true),
            .action(title: "System", command: .chooseTheme("System"), checked: false),
            .action(title: "Midnight", command: .chooseTheme("Midnight"), checked: false),
          ]),
        .action(title: "Start at login", command: .setStartAtLogin(true), checked: false),
        .separator,
        .action(title: "Quit", command: .quit, checked: false),
      ])
    XCTAssertEqual(menu.iconState, .active)
  }

  func testThePermissionEntryStandsUnderTheStatusOnlyWhileTheWindowProviderLacksIt() throws {
    let entry = TrayMenuEntry.action(
      title: "Choose what tfii can see\u{2026}", command: .explainPermission, checked: false)
    let missing = ProviderStatus.degraded(reason: .permissionMissing, detail: nil)
    func entries(_ providers: [ProviderSummary]?) -> [TrayMenuEntry] {
      TrayMenu.presentation(for: inputs(linkState: .connected(providers: providers))).entries
    }
    let shown = entries([
      SampleThings.provider("macos-windows", name: "Windows", sessions: [missing])
    ])
    XCTAssertEqual(shown[2], entry)
    XCTAssertEqual(shown[3], .separator)
    XCTAssertEqual(shown.filter { shownEntry in shownEntry == entry }.count, 1)
    for providers in [
      nil, [], [healthyWindows],
      [SampleThings.provider("macos-windows", name: "Windows", sessions: [])],
      [
        SampleThings.provider(
          "macos-windows", name: "Windows",
          sessions: [.degraded(reason: .apiUnavailable, detail: nil)])
      ],
      [healthyWindows, SampleThings.provider("browser", name: "Browser", sessions: [missing])],
    ] {
      XCTAssertFalse(entries(providers).contains(entry), "\(String(describing: providers))")
    }
  }

  func testAnUnreachableDaemonMutesTheIconAndSaysWhyInTextAndDescription() {
    let menu = TrayMenu.presentation(
      for: inputs(linkState: .unreachable(explanation: "no such file or directory")))
    XCTAssertEqual(menu.iconState, .muted)
    XCTAssertEqual(
      menu.entries.first, .status("tfiid cannot be reached: no such file or directory"))
    XCTAssertEqual(
      menu.accessibleDescription,
      "The fuck is it?, tfiid cannot be reached: no such file or directory")
  }

  func testProvidersThatCouldNotBeReadAreNotSaidToBeAbsent() {
    let menu = TrayMenu.presentation(for: inputs(linkState: .connected(providers: nil)))
    XCTAssertEqual(menu.iconState, .muted)
    XCTAssertEqual(
      Array(menu.entries.prefix(2)),
      [.status("tfiid is connected"), .status("Its providers could not be read")])
  }

  func testADegradedProviderMutesTheIconAndNamesTheSessionAndReason() throws {
    let degraded = SampleThings.provider(
      "browser", name: "Browser tabs",
      sessions: [.healthy, .degraded(reason: .permissionMissing, detail: try Detail("no grant"))])
    let menu = TrayMenu.presentation(
      for: inputs(linkState: .connected(providers: [healthyWindows, degraded])))
    XCTAssertEqual(menu.iconState, .muted)
    XCTAssertEqual(
      Array(menu.entries.prefix(4)),
      [
        .status("tfiid is connected"),
        .status("Windows: working"),
        .status("Browser tabs, instance 1: working"),
        .status("Browser tabs, instance 2: degraded, a permission is missing (no grant)"),
      ])
    XCTAssertEqual(
      menu.accessibleDescription,
      "The fuck is it?, tfiid is connected; Windows: working; Browser tabs, instance 1: working; "
        + "Browser tabs, instance 2: degraded, a permission is missing (no grant)")
  }

  func testNoProvidersIsSaidPlainlyAndIsNotAFault() {
    let menu = TrayMenu.presentation(for: inputs())
    XCTAssertEqual(menu.iconState, .active)
    XCTAssertEqual(
      Array(menu.entries.prefix(2)),
      [.status("tfiid is connected"), .status("No providers are connected")])
  }

  func testAnEnabledProviderWithNoSessionIsSaidToBeNotConnectedAndIsNotAFault() {
    let absent = SampleThings.provider("browser-bridge", name: "Browser tabs", sessions: [])
    let menu = TrayMenu.presentation(
      for: inputs(linkState: .connected(providers: [healthyWindows, absent])))
    XCTAssertEqual(
      Array(menu.entries.prefix(3)),
      [
        .status("tfiid is connected"), .status("Windows: working"),
        .status("Browser tabs: not connected"),
      ])
    XCTAssertEqual(menu.iconState, .active)
  }

  func testWhileConnectingTheStatusSaysSo() {
    let menu = TrayMenu.presentation(for: inputs(linkState: .connecting))
    XCTAssertEqual(menu.entries.first, .status("Connecting to tfiid"))
    XCTAssertEqual(menu.iconState, .active)
  }

  func testAStandingProblemMutesTheIconAndIsListed() {
    let menu = TrayMenu.presentation(
      for: inputs(standingProblems: [
        "Accessibility is not granted, so the double tap cannot be seen"
      ]))
    XCTAssertEqual(menu.iconState, .muted)
    XCTAssertTrue(
      menu.entries.contains(
        .status("Accessibility is not granted, so the double tap cannot be seen")))
    XCTAssertTrue(menu.accessibleDescription.contains("Accessibility is not granted"))
  }

  func testStartAtLoginShowsItsStateAndItsUnknownReason() {
    let on = TrayMenu.presentation(for: inputs(startAtLogin: .on))
    XCTAssertTrue(
      on.entries.contains(
        .action(title: "Start at login", command: .setStartAtLogin(false), checked: true)))
    let unknown = TrayMenu.presentation(
      for: inputs(startAtLogin: .unknown(explanation: "not run from an application bundle")))
    XCTAssertTrue(
      unknown.entries.contains(
        .action(
          title: "Start at login (unknown: not run from an application bundle)",
          command: .setStartAtLogin(true), checked: false)))
  }

  func testAChordTriggerIsShownBesideSearch() throws {
    var chordInputs = inputs()
    chordInputs.trigger = try SummonTrigger(configurationText: "option+space")
    let menu = TrayMenu.presentation(for: chordInputs)
    XCTAssertTrue(
      menu.entries.contains(
        .action(title: "Search (option+space)", command: .search, checked: false)))
  }

  func testProviderTextIsShownWithoutControlCharacters() throws {
    let sneaky = SampleThings.provider(
      "sneaky", name: "Sneaky\u{1B}[31m",
      sessions: [.degraded(reason: .other, detail: try Detail("line\nbreak"))])
    let menu = TrayMenu.presentation(for: inputs(linkState: .connected(providers: [sneaky])))
    XCTAssertTrue(
      menu.entries.contains(.status("Sneaky[31m: degraded, another problem (linebreak)")))
  }
}

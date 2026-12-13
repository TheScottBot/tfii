import Foundation
import Synchronization
import TfiiPanelCore
import TfiiPanelModel
import XCTest

/// The `native` or `drawn` setting (section 13, WE14): the drawn panel is
/// shown only when chosen, and the native panel is forced, with a notice,
/// while VoiceOver runs. The choice is made at each summon, so a change
/// takes effect at the next one.
@MainActor
final class PanelStyleChoiceTests: XCTestCase {
  func testTheChoiceFollowsTheSettingUnlessVoiceOverRunsOrTheDrawnPanelIsMissing() {
    let cases: [(PanelStyle, Bool, Bool, PanelStyleDecision)] = [
      (.native, false, true, PanelStyleDecision(style: .native, notice: nil)),
      (.native, true, true, PanelStyleDecision(style: .native, notice: nil)),
      (.drawn, false, true, PanelStyleDecision(style: .drawn, notice: nil)),
      (
        .drawn, true, true,
        PanelStyleDecision(style: .native, notice: PanelStyleChoice.screenReaderNotice)
      ),
      (
        .drawn, false, false,
        PanelStyleDecision(style: .native, notice: PanelCoordinator.drawnPanelNotBuiltNotice)
      ),
    ]
    for (setting, screenReaderRunning, drawnPanelAvailable, expected) in cases {
      XCTAssertEqual(
        PanelStyleChoice.decide(
          setting: setting, screenReaderRunning: screenReaderRunning,
          drawnPanelAvailable: drawnPanelAvailable),
        expected, "\(setting), VoiceOver \(screenReaderRunning)")
    }
  }

  func testTheNoticeSaysWhyAndIsNeverColourAlone() {
    XCTAssertTrue(PanelStyleChoice.screenReaderNotice.contains("VoiceOver"))
    XCTAssertTrue(PanelStyleChoice.screenReaderNotice.contains("native panel"))
  }

  private var screenReaderRunning = false

  private func makeCoordinator(storage: InMemorySettingsStorage) throws -> PanelCoordinator {
    PanelCoordinator(
      viewModel: PanelViewModel(client: PanelClientDouble(), log: PanelLog { _ in }),
      settingsStore: PanelSettingsStore(storage: storage), loginItem: LoginItemDouble(),
      themes: ThemeCatalogue(
        builtIn: [try PanelResources.loadBuiltInTheme(.thyme).get()], user: []),
      quit: {}, log: PanelLog { _ in }, drawnPanelAvailable: true,
      screenReaderRunning: { [unowned self] in self.screenReaderRunning })
  }

  func testTheCoordinatorDecidesAtEachSummonAndShowsWhyTheNativePanelIsForced() async throws {
    let storage = InMemorySettingsStorage()
    let coordinator = try makeCoordinator(storage: storage)
    XCTAssertEqual(coordinator.panelStyleForSummon(), .native)
    await coordinator.perform(.choosePanelStyle(.drawn))
    XCTAssertFalse(
      coordinator.viewModel.standingNotices.contains(PanelCoordinator.drawnPanelNotBuiltNotice),
      "the drawn panel is built, so choosing it says nothing")
    XCTAssertEqual(coordinator.panelStyleForSummon(), .drawn)

    screenReaderRunning = true
    XCTAssertEqual(coordinator.panelStyleForSummon(), .native)
    XCTAssertTrue(
      coordinator.viewModel.standingNotices.contains(PanelStyleChoice.screenReaderNotice))

    screenReaderRunning = false
    XCTAssertEqual(coordinator.panelStyleForSummon(), .drawn)
    XCTAssertFalse(
      coordinator.viewModel.standingNotices.contains(PanelStyleChoice.screenReaderNotice))
  }

  func testADrawnPanelThatCannotDrawGivesWayToTheNativePanelAndSaysWhy() async throws {
    let coordinator = try makeCoordinator(storage: InMemorySettingsStorage())
    await coordinator.perform(.choosePanelStyle(.drawn))
    XCTAssertEqual(coordinator.panelStyleForSummon(), .drawn)
    let problem = "The drawn panel could not read the file of the font Thyme Sans"
    coordinator.drawnPanelFailed(problem)
    XCTAssertTrue(coordinator.viewModel.standingNotices.contains(problem))
    XCTAssertEqual(coordinator.panelStyleForSummon(), .native)
    await coordinator.perform(.choosePanelStyle(.native))
    XCTAssertFalse(
      coordinator.viewModel.standingNotices.contains(problem),
      "the notice goes when the native panel is chosen")
  }

  func testChoosingTheDrawnPanelAgainAfterItFailedTriesItAgain() async throws {
    let coordinator = try makeCoordinator(storage: InMemorySettingsStorage())
    await coordinator.perform(.choosePanelStyle(.drawn))
    let problem = "The drawn panel could not be drawn: a text is too long (status 5)"
    coordinator.drawnPanelFailed(problem)
    XCTAssertEqual(coordinator.panelStyleForSummon(), .native)
    await coordinator.perform(.choosePanelStyle(.drawn))
    XCTAssertEqual(coordinator.panelStyleForSummon(), .drawn, "chosen again, it is tried again")
    XCTAssertFalse(coordinator.viewModel.standingNotices.contains(problem))

    coordinator.drawnPanelFailed(problem)
    await coordinator.perform(.choosePanelStyle(.native))
    await coordinator.perform(.choosePanelStyle(.drawn))
    XCTAssertEqual(coordinator.panelStyleForSummon(), .drawn, "and after the native panel too")
  }

  func testAFailedDrawnPanelIsLoggedByCategoryNeverByItsText() throws {
    let lines = LoggedLines()
    let coordinator = PanelCoordinator(
      viewModel: PanelViewModel(client: PanelClientDouble(), log: PanelLog { _ in }),
      settingsStore: PanelSettingsStore(storage: InMemorySettingsStorage()),
      loginItem: LoginItemDouble(),
      themes: ThemeCatalogue(
        builtIn: [try PanelResources.loadBuiltInTheme(.thyme).get()], user: []),
      quit: {}, log: PanelLog { line in lines.append(line) }, drawnPanelAvailable: true)
    let fontName = "Thyme Sans Private Build"
    coordinator.drawnPanelFailed("The drawn panel could not read the file of the font \(fontName)")
    for line in lines.all {
      for value in line.fields.values {
        XCTAssertFalse(value.contains(fontName), "\(line.event) logged free text: \(value)")
      }
    }
  }
}

/// Log lines gathered from any thread.
final class LoggedLines: Sendable {
  private let lines = Mutex<[PanelLogLine]>([])

  func append(_ line: PanelLogLine) {
    lines.withLock { gathered in gathered.append(line) }
  }

  var all: [PanelLogLine] { lines.withLock { gathered in gathered } }
}

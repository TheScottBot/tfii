import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// The orders in which searches, focuses and summons can be answered, and the
/// settings stored one at a time (sections 13 and 15).
@MainActor
final class IndependentFocusOrderTests: XCTestCase {
  private let client = PanelClientDouble()
  private lazy var model = PanelViewModel(client: client, log: PanelLog { _ in })
  private let things = [
    SampleThings.result("one", title: "One", context: "A"),
    SampleThings.result("two", title: "Two", context: "A"),
  ]

  private func typing(_ text: String) async -> Task<Void, Never> {
    let client = client
    let model = model
    client.hold(text)
    let task = Task { await model.queryChanged(to: text) }
    await until("held") { client.isHolding(text) }
    return task
  }
  private func focusing() async -> Task<Void, Never> {
    let client = client
    let model = model
    client.holdFocus()
    let task = Task { await model.confirm() }
    await until("focus held") { client.isHoldingFocus }
    return task
  }

  func testThingsChangedWhileAReturnWaits() async throws {
    client.answer("z", with: [things[1]])
    await model.summon(by: .trigger)
    let t = await typing("z")
    await model.confirm()
    await model.thingsChanged()
    XCTAssertEqual(client.focusedThings, [try ThingId("two")])
    client.release("z")
    await t.value
    XCTAssertEqual(client.focusedThings.count, 1)
    XCTAssertFalse(model.isShown)
  }

  func testAFailedSearchDropsTheReturn() async {
    client.answer("", with: things)
    client.fail("z", with: .unreachable(explanation: "gone"))
    await model.summon(by: .trigger)
    let t = await typing("z")
    await model.confirm()
    client.release("z")
    await t.value
    client.answer("z", with: things)
    await model.thingsChanged()
    XCTAssertEqual(client.focusedThings, [])
    XCTAssertEqual(model.rows.count, 2)
  }

  func testTooLongDropsTheReturn() async {
    client.answer("", with: things)
    await model.summon(by: .trigger)
    let t = await typing("z")
    await model.confirm()
    await model.queryChanged(to: String(repeating: "q", count: Query.maximumLength + 1))
    await model.confirm()
    client.release("z")
    await t.value
    XCTAssertEqual(client.focusedThings, [])
  }

  func testLosingFocusWhileAReturnWaitsActsOnNothing() async {
    client.answer("z", with: things)
    await model.summon(by: .trigger)
    let t = await typing("z")
    await model.confirm()
    model.dismiss(.lostFocus)
    client.release("z")
    await t.value
    await model.summon(by: .trigger)
    XCTAssertEqual(client.focusedThings, [])
    XCTAssertTrue(model.isShown)
  }

  /// Section 13: a focus failure stays shown until a search begun after it is answered.
  func testAFailingSearchBegunBeforeTheFocusFailureLeavesItShown() async {
    client.answer("", with: things)
    client.focusAnswer = .success(.notFound)
    client.fail("z", with: .timedOut)
    await model.summon(by: .trigger)
    let f = await focusing()
    let t = await typing("z")
    client.releaseFocus()
    await f.value
    XCTAssertEqual(model.notice, .thingGone)
    client.release("z")
    await t.value
    XCTAssertEqual(model.notice, .thingGone)
  }

  func testAFailureAfterEscapeKeepsItsReasonWhenItsSearchFails() async {
    client.answer("", with: things)
    client.focusAnswer = .success(.notFound)
    await model.summon(by: .trigger)
    let f = await focusing()
    model.dismiss(.escape)
    client.fail("", with: .timedOut)
    client.releaseFocus()
    await f.value
    XCTAssertTrue(model.isShown)
    XCTAssertEqual(model.notice, .thingGone)
  }

  /// The panel is given no focus when it is shown again: the failure waits behind.
  func testAFailureAfterEscapeWaitsBehindThePanelNotFocusedNotice() async {
    client.answer("", with: things)
    client.focusAnswer = .success(.notFound)
    await model.summon(by: .trigger)
    let f = await focusing()
    model.dismiss(.escape)
    var told = false
    model.onChange = { model in
      if model.isShown && !told {
        told = true
        model.panelDidNotTakeFocus()
      }
    }
    client.releaseFocus()
    await f.value
    XCTAssertEqual(model.notice, .panelNotFocused)
    model.panelTookFocus()
    XCTAssertEqual(model.notice, .thingGone)
    XCTAssertEqual(model.rows.count, 2)
  }

  /// Two focuses from two summons: the later succeeds first, then the earlier fails.
  func testTheLaterFocusSucceedsThenTheEarlierFails() async {
    client.answer("", with: things)
    await model.summon(by: .trigger)
    let f = await focusing()
    model.dismiss(.trigger)
    await model.summon(by: .trigger)
    await model.confirm()
    XCTAssertFalse(model.isShown)
    client.focusAnswer = .success(.notFound)
    client.releaseFocus()
    await f.value
    XCTAssertFalse(model.isShown)
  }

  func testAnEarlierFailureLeavesALaterFocusInFlight() async {
    client.answer("", with: things)
    await model.summon(by: .trigger)
    client.focusAnswer = .success(.notFound)
    let first = await focusing()
    model.dismiss(.escape)
    await model.summon(by: .trigger)
    let firstHeld = client.takeHeldFocus()
    let second = await focusing()
    firstHeld?.resume()
    await first.value
    XCTAssertEqual(model.notice, .thingGone)
    model.dismiss(.lostFocus)
    XCTAssertTrue(model.isShown, "a focus of this summon is still in flight")
    client.focusAnswer = .success(.focused)
    client.releaseFocus()
    await second.value
    XCTAssertFalse(model.isShown)
  }

  func testReturnsDuringAFocusDoNothingEvenAfterTyping() async {
    client.answer("", with: things)
    client.answer("z", with: things)
    client.focusAnswer = .success(.notFound)
    await model.summon(by: .trigger)
    let f = await focusing()
    let t = await typing("z")
    await model.confirm()
    client.release("z")
    await t.value
    await model.confirm()
    client.releaseFocus()
    await f.value
    XCTAssertEqual(client.focusedThings.count, 1)
  }

  func testEachMenuSettingIsStoredAlone() {
    for key in PanelSettingsStore.Key.allCases {
      let storage = InMemorySettingsStorage()
      for other in PanelSettingsStore.Key.allCases { storage.values[other.rawValue] = "edited" }
      PanelSettingsStore(storage: storage).save(key, of: .defaults)
      for other in PanelSettingsStore.Key.allCases where other != key {
        XCTAssertEqual(storage.values[other.rawValue] as? String, "edited", "\(key) \(other)")
      }
      XCTAssertNotEqual(storage.values[key.rawValue] as? String, "edited")
    }
  }
}

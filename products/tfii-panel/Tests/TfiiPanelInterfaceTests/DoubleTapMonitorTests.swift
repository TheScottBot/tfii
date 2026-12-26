// The double tap monitor's link to the permission, with key events made here
// and handed to it: nothing listens to the keyboard, the permission is not
// read, and the notification has a name no other program listens for.

import AppKit
import TfiiPanelCore
import TfiiPanelModel
import XCTest

@testable import TfiiPanelInterface

@MainActor
final class DoubleTapMonitorTests: XCTestCase {
  private var permission = true
  private var summons = 0
  private var handEvent: (@MainActor (NSEvent) -> Void)?
  private var timestamp = 1.0

  /// Presses and releases Right Option, 10 ms apart.
  private func tap() throws {
    for flags: UInt in [0x40 | NSEvent.ModifierFlags.option.rawValue, 0] {
      timestamp += 0.01
      let event = try XCTUnwrap(
        NSEvent.keyEvent(
          with: .flagsChanged, location: .zero,
          modifierFlags: NSEvent.ModifierFlags(rawValue: flags), timestamp: timestamp,
          windowNumber: 0, context: nil, characters: "", charactersIgnoringModifiers: "",
          isARepeat: false, keyCode: 61))
      handEvent?(event)
    }
  }

  func testAChangeOfThePermissionIsPassedOnAndForgetsAHalfSeenTap() async throws {
    let changeName = Foundation.Notification.Name("tfii-panel-tests.\(UUID().uuidString)")
    var changes: [Bool] = []
    var toldOfChange: XCTestExpectation?
    let monitor = DoubleTapMonitor(
      modifier: .rightOption, interval: .standard, onSummon: { self.summons += 1 },
      onTrustChange: { trusted in
        changes.append(trusted)
        toldOfChange?.fulfill()
      },
      events: { observe in
        self.handEvent = observe
        return []
      },
      trust: { onChange in
        AccessibilityTrustWatch(
          changeName: changeName, readTrust: { self.permission }, onChange: onChange)
      })
    XCTAssertTrue(monitor.isTrusted)
    try tap()
    try tap()
    XCTAssertEqual(summons, 1, "a double tap summons")

    try tap()
    let told = expectation(description: "the change is passed on")
    toldOfChange = told
    permission = false
    DistributedNotificationCenter.default().postNotificationName(
      changeName, object: nil, userInfo: nil, deliverImmediately: false)
    await fulfillment(of: [told], timeout: interfaceBackstop)
    XCTAssertEqual(changes, [false])
    XCTAssertFalse(monitor.isTrusted)
    try tap()
    XCTAssertEqual(summons, 1, "the tap from before the change was still counted")
    try tap()
    XCTAssertEqual(summons, 2)
    monitor.stop()
  }
}

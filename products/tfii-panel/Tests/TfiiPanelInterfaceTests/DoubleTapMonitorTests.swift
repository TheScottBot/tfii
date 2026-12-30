// The double tap monitor's link to its events and to the count of keys, all
// made here, as are the system's version and the permission: nothing listens
// to the keyboard, reads its count or reads the permission, and the
// notification has a name no other program listens for.

import AppKit
import TfiiPanelCore
import TfiiPanelModel
import XCTest

@testable import TfiiPanelInterface

@MainActor
final class DoubleTapMonitorTests: XCTestCase {
  private var summons = 0
  private var keysPressed: UInt32 = 41
  private var timestamp = 1.0
  private var masks: [NSEvent.EventTypeMask] = []
  private var observers: [DoubleTapMonitor.Observer] = []

  private var permission = false
  private var trustWatchesMade = 0
  private var onTrustChange: () -> Void = {}
  private let changeName = Foundation.Notification.Name("tfii-panel-tests.\(UUID().uuidString)")

  private static func version(_ major: Int, _ minor: Int, _ patch: Int = 0)
    -> OperatingSystemVersion
  {
    OperatingSystemVersion(majorVersion: major, minorVersion: minor, patchVersion: patch)
  }

  private func makeMonitor(on version: OperatingSystemVersion = version(27, 3))
    -> DoubleTapMonitor
  {
    let watch: DoubleTapMonitor.EventSource = { mask, observe in
      self.masks.append(mask)
      self.observers.append(observe)
      return nil
    }
    return DoubleTapMonitor(
      modifier: .rightOption, interval: .standard, onSummon: { self.summons += 1 },
      onTrustChange: { self.onTrustChange() },
      sources: DoubleTapMonitor.Sources(
        watchOthers: watch, watchOwn: watch, keysPressed: { self.keysPressed },
        secondsSinceStartup: { self.timestamp }, systemVersion: version,
        watchTrust: { onChange in
          self.trustWatchesMade += 1
          return AccessibilityTrustWatch(
            changeName: self.changeName, readTrust: { self.permission }, onChange: onChange)
        }))
  }

  private func hand(
    _ type: NSEvent.EventType, flags: UInt, to observe: DoubleTapMonitor.Observer
  ) throws {
    timestamp += 0.01
    observe(
      try XCTUnwrap(
        NSEvent.keyEvent(
          with: type, location: .zero, modifierFlags: NSEvent.ModifierFlags(rawValue: flags),
          timestamp: timestamp, windowNumber: 0, context: nil, characters: "",
          charactersIgnoringModifiers: "", isARepeat: false, keyCode: 61)))
  }

  /// Presses and releases Right Option, with a letter in between if asked.
  private func tap(_ observe: DoubleTapMonitor.Observer, withLetter: Bool = false) throws {
    try hand(.flagsChanged, flags: 0x40 | NSEvent.ModifierFlags.option.rawValue, to: observe)
    if withLetter { keysPressed += 1 }
    try hand(.flagsChanged, flags: 0, to: observe)
  }

  /// The panel must never be given what is typed, in any application or in
  /// its own window.
  func testOnlyModifierChangesAreAskedForOnEveryVersion() {
    for version in [Self.version(27, 2), Self.version(27, 3)] {
      masks = []
      let monitor = makeMonitor(on: version)
      XCTAssertEqual(masks, [.flagsChanged, .flagsChanged])
      monitor.stop()
    }
  }

  func testThePermissionIsNeededOnlyBeforeMacOS273() {
    for version in [Self.version(15, 7), Self.version(26, 5), Self.version(27, 2, 9)] {
      XCTAssertTrue(DoubleTapMonitor.needsAccessibility(on: version), "\(version)")
    }
    for version in [Self.version(27, 3), Self.version(27, 3, 1), Self.version(28, 0)] {
      XCTAssertFalse(DoubleTapMonitor.needsAccessibility(on: version), "\(version)")
    }
  }

  func testFromMacOS273ThePermissionIsNeitherReadNorMissed() throws {
    let monitor = makeMonitor(on: Self.version(27, 3))
    XCTAssertEqual(trustWatchesMade, 0)
    XCTAssertFalse(monitor.isAccessibilityMissing)
    try tap(observers[0])
    try tap(observers[0])
    XCTAssertEqual(summons, 1)
    monitor.stop()
  }

  func testBeforeMacOS273AMissingPermissionIsSaidUntilItIsGiven() async throws {
    let monitor = makeMonitor(on: Self.version(27, 2, 1))
    XCTAssertTrue(monitor.isAccessibilityMissing)
    try tap(observers[0])
    for missing in [false, true] {
      let told = expectation(description: "the change is passed on")
      onTrustChange = { told.fulfill() }
      permission = !missing
      DistributedNotificationCenter.default().postNotificationName(
        changeName, object: nil, userInfo: nil, deliverImmediately: false)
      await fulfillment(of: [told], timeout: interfaceBackstop)
      XCTAssertEqual(monitor.isAccessibilityMissing, missing)
    }
    try tap(observers[0])
    XCTAssertEqual(summons, 0, "the tap from before the change was still counted")
    try tap(observers[0])
    XCTAssertEqual(summons, 1)
    monitor.stop()
  }

  func testADoubleTapSummonsWhicheverApplicationIsInFront() throws {
    let monitor = makeMonitor()
    for (index, observe) in observers.enumerated() {
      try tap(observe)
      try tap(observe)
      XCTAssertEqual(summons, index + 1)
      keysPressed += 5
    }
    monitor.stop()
  }

  func testOptionWithALetterTwiceNeverSummons() throws {
    let monitor = makeMonitor()
    for observe in observers {
      try tap(observe, withLetter: true)
      try tap(observe, withLetter: true)
    }
    XCTAssertEqual(summons, 0)
    monitor.stop()
  }

  func testATapSeenByAnEarlierMonitorIsNotCountedByTheNext() throws {
    let earlier = makeMonitor()
    try tap(observers[0])
    earlier.stop()
    let monitor = makeMonitor()
    try tap(observers[2])
    XCTAssertEqual(summons, 0)
    try tap(observers[2])
    XCTAssertEqual(summons, 1)
    monitor.stop()
  }

  func testAnEventThatIsNoModifierChangeIsPassedOver() throws {
    let monitor = makeMonitor()
    for type: NSEvent.EventType in [.keyDown, .keyUp] {
      for flags in [0x40 | NSEvent.ModifierFlags.option.rawValue, 0, 0x40, 0] {
        try hand(type, flags: flags, to: observers[0])
      }
    }
    XCTAssertEqual(summons, 0)
    monitor.stop()
  }
}

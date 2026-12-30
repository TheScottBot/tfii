import TfiiPanelCore
import TfiiPanelModel
import XCTest

/// The monitor's raw events as the double tap detector reads them.
final class MonitoredModifierChangeTests: XCTestCase {
  private let rightCommandFlags: UInt = 0x0010
  private let leftOptionFlags: UInt = 0x0020

  func testAModifierChangeIsAPressWhenItsFlagIsSetAndAReleaseWhenNot() {
    let pressed = MonitoredModifierChange(
      virtualKeyCode: 54, deviceFlags: rightCommandFlags, timestampSeconds: 1.5)
    XCTAssertEqual(
      pressed.keyboardEvent,
      KeyboardEvent(
        .modifierPressed(.rightCommand), at: .seconds(1.5), modifiersDown: [.rightCommand]))
    let released = MonitoredModifierChange(
      virtualKeyCode: 54, deviceFlags: leftOptionFlags, timestampSeconds: 1.6)
    XCTAssertEqual(
      released.keyboardEvent,
      KeyboardEvent(
        .modifierReleased(.rightCommand), at: .seconds(1.6), modifiersDown: [.leftOption]))
  }

  func testCapsLockOrFunctionChangesAreOtherKeys() {
    for keyCode: UInt16 in [57, 63] {
      XCTAssertEqual(
        MonitoredModifierChange(virtualKeyCode: keyCode, deviceFlags: 0, timestampSeconds: 2)
          .keyboardEvent,
        KeyboardEvent(.keyPressed, at: .seconds(2), modifiersDown: []))
    }
  }

  func testATimestampThatIsNotFiniteOrIsNegativeIsDropped() {
    for timestamp in [-1, Double.nan, Double.infinity] {
      XCTAssertNil(
        MonitoredModifierChange(virtualKeyCode: 54, deviceFlags: 0, timestampSeconds: timestamp)
          .keyboardEvent)
    }
  }
}

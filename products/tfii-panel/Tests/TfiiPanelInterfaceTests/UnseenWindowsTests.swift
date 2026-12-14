import AppKit
import XCTest

/// The decision `UnseenWindowsTestCase` checks every interface test with
/// (T21), on described windows rather than real ones, so that a window a
/// person could see is shown to be caught without ever showing one.
final class UnseenWindowsTests: XCTestCase {
  private let screenFrames = [
    NSRect(x: 0, y: 0, width: 1_512, height: 982),
    NSRect(x: 1_512, y: 0, width: 1_920, height: 1_080),
  ]
  private let onTheFirstScreen = NSRect(x: 400, y: 500, width: 640, height: 200)

  private func isSeen(_ window: UnseenWindows.WindowFacts) -> Bool {
    !UnseenWindows.seen([window], screenFrames: screenFrames).isEmpty
  }

  func testAnOpaqueWindowOrderedInOverAScreenIsSeen() {
    XCTAssertTrue(
      isSeen(.init(isVisible: true, alphaValue: 1, frame: onTheFirstScreen)))
  }

  func testAFaintWindowIsStillSeen() {
    XCTAssertTrue(
      isSeen(.init(isVisible: true, alphaValue: 0.01, frame: onTheFirstScreen)))
  }

  func testAWindowPartlyOverTheSecondScreenIsSeen() {
    XCTAssertTrue(
      isSeen(
        .init(
          isVisible: true, alphaValue: 1,
          frame: NSRect(x: 3_400, y: 1_000, width: 640, height: 200))))
  }

  func testAFullyTransparentWindowIsUnseen() {
    XCTAssertFalse(
      isSeen(.init(isVisible: true, alphaValue: 0, frame: onTheFirstScreen)))
  }

  func testAWindowNotOrderedInIsUnseen() {
    XCTAssertFalse(
      isSeen(.init(isVisible: false, alphaValue: 1, frame: onTheFirstScreen)))
  }

  func testAWindowOffEveryScreenIsUnseen() {
    XCTAssertFalse(
      isSeen(
        .init(
          isVisible: true, alphaValue: 1,
          frame: NSRect(x: 3_500, y: 2_000, width: 640, height: 200))))
  }
}

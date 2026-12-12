// The configurable double tap interval and its bound.

import XCTest

@testable import TfiiPanelCore

final class DoubleTapIntervalTests: XCTestCase {
  func testTheStandardIntervalIsThreeHundredAndFiftyMilliseconds() {
    XCTAssertEqual(DoubleTapInterval.standard.milliseconds, 350)
    XCTAssertEqual(DoubleTapInterval.standard.duration, .milliseconds(350))
  }

  func testBothEndsOfTheConfigurableRangeAreAccepted() throws {
    let bound = DoubleTapInterval.configurableMilliseconds
    XCTAssertEqual(try DoubleTapInterval(milliseconds: bound.lowerBound).milliseconds, 100)
    XCTAssertEqual(try DoubleTapInterval(milliseconds: bound.upperBound).milliseconds, 1000)
  }

  func testAnIntervalOutsideTheConfigurableRangeIsRefused() {
    for outside in [-1, 0, 99, 1001, Int.max] {
      XCTAssertThrowsError(try DoubleTapInterval(milliseconds: outside)) { error in
        XCTAssertEqual(
          error as? DoubleTapIntervalRefusal, .outsideConfigurableRange(milliseconds: outside))
      }
    }
  }

  func testARefusedIntervalExplainsTheRange() {
    let refusal = DoubleTapIntervalRefusal.outsideConfigurableRange(milliseconds: 5)
    XCTAssertTrue(refusal.explanation.contains("5"), refusal.explanation)
    XCTAssertTrue(refusal.explanation.contains("100"), refusal.explanation)
    XCTAssertTrue(refusal.explanation.contains("1000"), refusal.explanation)
  }

  func testARefusedIntervalHasACategoryForCounting() {
    XCTAssertEqual(
      DoubleTapIntervalRefusal.outsideConfigurableRange(milliseconds: 5).category,
      .outsideConfigurableRange)
    XCTAssertEqual(DoubleTapIntervalRefusalCategory.allCases, [.outsideConfigurableRange])
  }
}

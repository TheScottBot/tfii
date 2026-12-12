// The double tap rules of section 13 and WE9, without a keyboard. Timings follow
// experiment 7: press to press 110 to 280 milliseconds, release to next press
// 50 to 140 milliseconds.

import XCTest

@testable import TfiiPanelCore

final class DoubleTapDetectorTests: XCTestCase {
  func testTwoTapsInsideTheIntervalSummonOnTheSecondRelease() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 80)
      + tap(.rightCommand, pressedAt: 200, releasedAt: 260)
    XCTAssertEqual(
      decisions(watching: .rightCommand, for: events),
      [.noSummon, .noSummon, .noSummon, .summon])
  }

  func testEveryTimingExperimentSevenMeasuredSummonsWithTheStandardInterval() {
    for pressToPress in [110, 200, 280] {
      let events =
        tap(.rightCommand, pressedAt: 0, releasedAt: pressToPress - 50)
        + tap(.rightCommand, pressedAt: pressToPress, releasedAt: pressToPress + 70)
      XCTAssertEqual(
        summonCount(watching: .rightCommand, for: events), 1,
        "press to press of \(pressToPress) milliseconds")
    }
  }

  func testASecondPressExactlyAtTheIntervalSummons() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 80)
      + tap(.rightCommand, pressedAt: 350, releasedAt: 400)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 1)
  }

  func testASecondPressOutsideTheIntervalDoesNotSummon() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 80)
      + tap(.rightCommand, pressedAt: 351, releasedAt: 400)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testALateSecondTapCountsAsTheFirstTapOfANewDoubleTap() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 50)
      + tap(.rightCommand, pressedAt: 600, releasedAt: 650)
      + tap(.rightCommand, pressedAt: 750, releasedAt: 800)
    XCTAssertEqual(
      decisions(watching: .rightCommand, for: events),
      [.noSummon, .noSummon, .noSummon, .noSummon, .noSummon, .summon])
  }

  func testAFirstPressHeldPastTheIntervalNeverCounts() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 351)
      + tap(.rightCommand, pressedAt: 420, releasedAt: 470)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testASecondPressHeldPastTheIntervalNeverCounts() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 50)
      + tap(.rightCommand, pressedAt: 150, releasedAt: 501)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testAKeyPressedBetweenTheTapsResets() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 50)
      + [keyPressed(atMilliseconds: 100)]
      + tap(.rightCommand, pressedAt: 150, releasedAt: 200)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testAKeyPressedDuringTheFirstPressResets() {
    let events = [
      pressed(.rightCommand, atMilliseconds: 0),
      keyPressed(atMilliseconds: 20),
      released(.rightCommand, atMilliseconds: 50),
    ]
    let secondTap = tap(.rightCommand, pressedAt: 150, releasedAt: 200)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events + secondTap), 0)
  }

  func testAKeyPressedDuringTheSecondPressResets() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 50)
      + [
        pressed(.rightCommand, atMilliseconds: 150),
        keyPressed(atMilliseconds: 170),
        released(.rightCommand, atMilliseconds: 200),
      ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testAnotherModifierTappedBetweenTheTapsResets() {
    for otherModifier in ModifierKey.allCases where otherModifier != .rightCommand {
      let events =
        tap(.rightCommand, pressedAt: 0, releasedAt: 50)
        + tap(otherModifier, pressedAt: 80, releasedAt: 110)
        + tap(.rightCommand, pressedAt: 150, releasedAt: 200)
      XCTAssertEqual(
        summonCount(watching: .rightCommand, for: events), 0,
        "\(otherModifier.rawValue) between the taps")
    }
  }

  func testAnotherModifierPressedDuringATapResets() {
    for otherModifier in ModifierKey.allCases where otherModifier != .rightCommand {
      let events =
        tap(.rightCommand, pressedAt: 0, releasedAt: 50)
        + [
          pressed(.rightCommand, atMilliseconds: 150),
          pressed(otherModifier, atMilliseconds: 160),
          released(otherModifier, atMilliseconds: 180),
          released(.rightCommand, atMilliseconds: 200),
        ]
      XCTAssertEqual(
        summonCount(watching: .rightCommand, for: events), 0,
        "\(otherModifier.rawValue) during the second tap")
    }
  }

  func testTappingWhileAnotherModifierIsHeldNeverCounts() {
    let events =
      [pressed(.leftShift, atMilliseconds: 0)]
      + tap(.rightCommand, pressedAt: 10, releasedAt: 60, alsoHeld: [.leftShift])
      + tap(.rightCommand, pressedAt: 160, releasedAt: 210, alsoHeld: [.leftShift])
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testOptionWithALetterNeverCounts() {
    let optionWithLetterTwice = [
      pressed(.rightOption, atMilliseconds: 0),
      keyPressed(atMilliseconds: 40),
      released(.rightOption, atMilliseconds: 80),
      pressed(.rightOption, atMilliseconds: 150),
      keyPressed(atMilliseconds: 170),
      released(.rightOption, atMilliseconds: 200),
    ]
    XCTAssertEqual(summonCount(watching: .rightOption, for: optionWithLetterTwice), 0)

    let optionWithLetterThenATap =
      [
        pressed(.rightOption, atMilliseconds: 0),
        keyPressed(atMilliseconds: 40),
        released(.rightOption, atMilliseconds: 80),
      ] + tap(.rightOption, pressedAt: 150, releasedAt: 200)
    XCTAssertEqual(summonCount(watching: .rightOption, for: optionWithLetterThenATap), 0)
  }

  func testLeftAndRightSidesAreNeverConfused() {
    for watched in ModifierKey.allCases {
      for tapped in ModifierKey.allCases {
        let events =
          tap(tapped, pressedAt: 0, releasedAt: 50)
          + tap(tapped, pressedAt: 150, releasedAt: 200)
        XCTAssertEqual(
          summonCount(watching: watched, for: events), watched == tapped ? 1 : 0,
          "watching \(watched.rawValue), tapping \(tapped.rawValue)")
      }
    }
  }

  func testOneTapOnEachSideNeverSummons() {
    let events =
      tap(.leftCommand, pressedAt: 0, releasedAt: 50)
      + tap(.rightCommand, pressedAt: 150, releasedAt: 200)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
    XCTAssertEqual(summonCount(watching: .leftCommand, for: events), 0)
  }

  func testAThirdTapDoesNotSummonAgainOnItsOwn() {
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 50)
      + tap(.rightCommand, pressedAt: 150, releasedAt: 200)
      + tap(.rightCommand, pressedAt: 300, releasedAt: 350)
    XCTAssertEqual(
      decisions(watching: .rightCommand, for: events),
      [.noSummon, .noSummon, .noSummon, .summon, .noSummon, .noSummon])
  }

  func testADoubleTapAfterAResetStillSummons() {
    let events =
      [keyPressed(atMilliseconds: 0)]
      + doubleTap(.rightCommand, pressesAt: 100, then: 250, eachHeldFor: 50)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 1)
  }

  func testAConfiguredIntervalIsHonoured() throws {
    let short = try DoubleTapInterval(milliseconds: 200)
    let long = try DoubleTapInterval(milliseconds: 500)
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 100)
      + tap(.rightCommand, pressedAt: 250, releasedAt: 320)
    XCTAssertEqual(summonCount(watching: .rightCommand, interval: short, for: events), 0)
    XCTAssertEqual(summonCount(watching: .rightCommand, interval: long, for: events), 1)
  }

  func testTimeRunningBackwardsResets() {
    let events =
      doubleTap(.rightCommand, pressesAt: 1000, then: 900, eachHeldFor: 50)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testResetForgetsAPendingTap() {
    var detector = DoubleTapDetector(modifier: .rightCommand)
    for event in tap(.rightCommand, pressedAt: 0, releasedAt: 50) {
      XCTAssertEqual(detector.observe(event), .noSummon)
    }
    detector.reset()
    let secondTap = tap(.rightCommand, pressedAt: 150, releasedAt: 200)
    XCTAssertEqual(secondTap.map { event in detector.observe(event) }, [.noSummon, .noSummon])
  }

  func testTheStandardDetectorWatchesRightCommandAtThreeHundredAndFiftyMilliseconds() {
    let detector = DoubleTapDetector(modifier: .rightCommand)
    XCTAssertEqual(detector.interval.milliseconds, 350)
  }

  // MARK: modifier flags

  func testAModifierHeldBeforeTheDetectorStartedStopsTheDoubleTap() {
    // No press of Left Shift was ever seen; only the flags show it held.
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 50, alsoHeld: [.leftShift])
      + tap(.rightCommand, pressedAt: 150, releasedAt: 200, alsoHeld: [.leftShift])
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testALostReleaseOfAnotherModifierDoesNotLeaveTheDetectorDeaf() {
    // Left Shift's release never arrives, but later flags show it up.
    let events =
      [pressed(.leftShift, atMilliseconds: 0)]
      + doubleTap(.rightCommand, pressesAt: 100, then: 250, eachHeldFor: 50)
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 1)
  }

  func testAReleaseWhoseFlagsShowAnotherModifierDownNeverSummons() {
    // Left Option's press was lost; the second release's flags show it down.
    let events =
      tap(.rightCommand, pressedAt: 0, releasedAt: 50)
      + [
        pressed(.rightCommand, atMilliseconds: 150),
        released(.rightCommand, atMilliseconds: 200, alsoHeld: [.leftOption]),
      ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: events), 0)
  }

  func testDeviceFlagsNameEachSideApart() {
    XCTAssertEqual(ModifierKey.keysDown(inMacOSDeviceFlags: 0), [])
    XCTAssertEqual(ModifierKey.keysDown(inMacOSDeviceFlags: 0x10), [.rightCommand])
    XCTAssertEqual(ModifierKey.keysDown(inMacOSDeviceFlags: 0x08), [.leftCommand])
    XCTAssertEqual(ModifierKey.keysDown(inMacOSDeviceFlags: 0x2000), [.rightControl])
    XCTAssertEqual(
      ModifierKey.keysDown(inMacOSDeviceFlags: 0x0010_0000 | 0x01 | 0x02 | 0x04 | 0x20 | 0x40),
      [.leftControl, .leftShift, .rightShift, .leftOption, .rightOption])
    let masks = ModifierKey.allCases.map(\.macOSDeviceFlagMask)
    XCTAssertEqual(Set(masks).count, ModifierKey.allCases.count)
    for modifier in ModifierKey.allCases {
      XCTAssertEqual(
        ModifierKey.keysDown(inMacOSDeviceFlags: modifier.macOSDeviceFlagMask), [modifier])
    }
  }

  // MARK: extreme times

  func testTimesAtTheEdgesOfDurationNeverTrap() {
    // Far beyond any real timestamp, and beyond what one subtraction can hold.
    let top = Duration.seconds(Int64.max) * 18
    let bottom = .zero - top
    let acrossTheWholeRange =
      tap(.rightCommand, pressedAt: 0, releasedAt: 0).map { event in
        KeyboardEvent(event.kind, at: bottom, modifiersDown: event.modifiersDown)
      }
      + tap(.rightCommand, pressedAt: 0, releasedAt: 0).map { event in
        KeyboardEvent(event.kind, at: top, modifiersDown: event.modifiersDown)
      }
    XCTAssertEqual(summonCount(watching: .rightCommand, for: acrossTheWholeRange), 0)

    let atTheTop = [
      KeyboardEvent(
        .modifierPressed(.rightCommand), at: top - .milliseconds(300),
        modifiersDown: [.rightCommand]),
      KeyboardEvent(
        .modifierReleased(.rightCommand), at: top - .milliseconds(250), modifiersDown: []),
      KeyboardEvent(
        .modifierPressed(.rightCommand), at: top - .milliseconds(100),
        modifiersDown: [.rightCommand]),
      KeyboardEvent(.modifierReleased(.rightCommand), at: top, modifiersDown: []),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: atTheTop), 1)

    let atTheBottom = [
      KeyboardEvent(.modifierPressed(.rightCommand), at: bottom, modifiersDown: [.rightCommand]),
      KeyboardEvent(
        .modifierReleased(.rightCommand), at: bottom + .milliseconds(50), modifiersDown: []),
      KeyboardEvent(
        .modifierPressed(.rightCommand), at: bottom + .milliseconds(150),
        modifiersDown: [.rightCommand]),
      KeyboardEvent(
        .modifierReleased(.rightCommand), at: bottom + .milliseconds(200), modifiersDown: []),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: atTheBottom), 1)

    let backwardsAcrossTheWholeRange = [
      KeyboardEvent(.modifierPressed(.rightCommand), at: top, modifiersDown: [.rightCommand]),
      KeyboardEvent(.modifierReleased(.rightCommand), at: bottom, modifiersDown: []),
    ]
    XCTAssertEqual(summonCount(watching: .rightCommand, for: backwardsAcrossTheWholeRange), 0)
  }
}

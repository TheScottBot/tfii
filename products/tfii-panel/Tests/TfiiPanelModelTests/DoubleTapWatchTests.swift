// The double tap told from modifier changes and the count of keys pressed,
// with the changes, the count and the time all made here: nothing listens to
// the keyboard or reads its count.

import TfiiPanelCore
import TfiiPanelModel
import XCTest

/// What a person does at the keyboard, in the order it happens.
enum KeyboardAction {
  case modifier(MonitoredModifierChange)
  /// A key that types something, at a time in seconds.
  case key(at: Double)
}

/// The decision for each modifier change, where the watch reads the count
/// `readingDelay` after the change, and so counts keys pressed by then.
func watchedDecisions(
  _ actions: [KeyboardAction], for modifier: ModifierKey, startingCount: UInt32 = 0,
  readingDelay: (_ change: Int) -> Double = { _ in 0.001 }
) -> [DoubleTapDecision] {
  let keyTimes = actions.compactMap { action in
    if case .key(let time) = action { time } else { nil }
  }
  let changes = actions.compactMap { action in
    if case .modifier(let change) = action { change } else { nil }
  }
  var watch = DoubleTapWatch(modifier: modifier, interval: .standard, keysPressed: startingCount)
  // Changes wait their turn, so none is read before the one ahead of it.
  var readAt = 0.0
  return changes.enumerated().map { index, change in
    readAt = max(readAt, change.timestampSeconds + readingDelay(index))
    let pressed = keyTimes.filter { time in time <= readAt }.count
    return watch.observe(
      change, keysPressed: startingCount &+ UInt32(pressed), readAtSeconds: readAt)
  }
}

final class DoubleTapWatchTests: XCTestCase {
  private let optionDown: UInt = 0x8_0040

  private func option(_ flags: UInt, at seconds: Double) -> KeyboardAction {
    .modifier(
      MonitoredModifierChange(
        virtualKeyCode: 61, deviceFlags: flags, timestampSeconds: seconds))
  }

  /// Right Option held for 60 ms, with a letter in the middle of it if asked.
  private func tap(at seconds: Double, withLetter: Bool = false) -> [KeyboardAction] {
    [option(optionDown, at: seconds)] + (withLetter ? [.key(at: seconds + 0.04)] : [])
      + [option(0, at: seconds + 0.06)]
  }

  private func summons(
    _ actions: [KeyboardAction], startingCount: UInt32 = 0,
    readingDelay: (Int) -> Double = { _ in 0.001 }
  ) -> Int {
    watchedDecisions(
      actions, for: .rightOption, startingCount: startingCount, readingDelay: readingDelay
    ).filter { decision in decision == .summon }.count
  }

  func testADoubleTapWithNothingTypedSummonsFromTheFirstEventOn() {
    XCTAssertEqual(summons(tap(at: 1) + tap(at: 1.15)), 1)
  }

  func testOptionWithALetterTwiceNeverSummons() {
    let twice = tap(at: 1, withLetter: true) + tap(at: 1.15, withLetter: true)
    XCTAssertEqual(summons(twice), 0)
    XCTAssertEqual(summons(twice + tap(at: 1.3, withLetter: true)), 0)
  }

  func testALetterAnywhereBetweenTheFirstPressAndTheSecondReleaseStopsTheSummon() {
    for letterAt in [1.04, 1.1, 1.19] {
      let actions = tap(at: 1) + tap(at: 1.15) + [.key(at: letterAt)]
      XCTAssertEqual(summons(actions), 0, "a letter at \(letterAt)")
    }
  }

  func testADoubleTapBetweenTypingSummons() {
    let typedBefore = stride(from: 0.5, to: 0.95, by: 0.05).map { KeyboardAction.key(at: $0) }
    let typedAfter = stride(from: 1.3, to: 2, by: 0.05).map { KeyboardAction.key(at: $0) }
    XCTAssertEqual(summons(typedBefore + tap(at: 1) + tap(at: 1.15) + typedAfter), 1)
  }

  func testAChordThenADoubleTapSummonsOnce() {
    XCTAssertEqual(summons(tap(at: 1, withLetter: true) + tap(at: 1.15) + tap(at: 1.3)), 1)
  }

  func testTheCountStartingAgainAtNoughtIsAKeyPressed() {
    let chordThenTap = tap(at: 1, withLetter: true) + tap(at: 1.15)
    XCTAssertEqual(summons(chordThenTap, startingCount: .max), 0)
    XCTAssertEqual(summons([.key(at: 0.5)] + tap(at: 1) + tap(at: 1.15), startingCount: .max), 1)
  }

  /// macOS counts the press of a held key and none of its repeats, so a key
  /// held since before the first tap is nothing pressed between the taps.
  func testAKeyHeldSinceBeforeTheFirstTapIsNoKeyBetweenTheTaps() {
    XCTAssertEqual(summons([.key(at: 0.9)] + tap(at: 1) + tap(at: 1.15)), 1)
  }

  /// The count for the second release already shows a key pressed after it.
  func testAKeyPressedJustAfterTheSecondReleaseMayHideTheDoubleTap() {
    XCTAssertEqual(
      summons(tap(at: 1) + tap(at: 1.15) + [.key(at: 1.212)], readingDelay: { _ in 0.005 }), 0)
  }

  /// Everything typed is read at once, long after: every count is the same.
  func testChordsReadLateNeverSummon() {
    let twice = tap(at: 1, withLetter: true) + tap(at: 1.15, withLetter: true)
    for delay in [0.045, 0.1, 0.2, 0.5, 5] {
      XCTAssertEqual(summons(twice, readingDelay: { _ in delay }), 0, "each \(delay) late")
      for late in 0..<4 {
        XCTAssertEqual(
          summons(twice, readingDelay: { index in index == late ? delay : 0.001 }), 0,
          "change \(late) read \(delay) late")
      }
    }
  }

  /// The first press is read late, and the letter typed with it looks as if
  /// it came before.
  func testAChordReadLateThenATapNeverSummons() {
    let actions = tap(at: 1, withLetter: true) + tap(at: 1.15)
    XCTAssertEqual(summons(actions, readingDelay: { index in index == 0 ? 0.05 : 0.001 }), 0)
  }

  func testADoubleTapReadLateWithNothingTypedSummons() {
    XCTAssertEqual(summons(tap(at: 1) + tap(at: 1.15), readingDelay: { _ in 0.5 }), 1)
  }

  func testTheLastMomentAKeyIsTakenToComeBeforeTheChange() {
    let prompt = DoubleTapWatch.promptReading / .seconds(1)
    let actions = [.key(at: 0.5)] + tap(at: 1) + tap(at: 1.15)
    XCTAssertEqual(summons(actions, readingDelay: { _ in prompt - 0.001 }), 1)
    XCTAssertEqual(summons(actions, readingDelay: { _ in prompt + 0.001 }), 0)
  }

  /// A change with a time no event can carry is dropped, but not the key.
  func testAKeySeenWithAChangeThatIsDroppedIsStillToldOf() {
    var watch = DoubleTapWatch(modifier: .rightOption, interval: .standard, keysPressed: 7)
    let script: [(flags: UInt, at: Double, count: UInt32)] = [
      (optionDown, 1, 7), (0, 1.06, 7), (0, .nan, 8), (optionDown, 1.15, 8), (0, 1.21, 8),
    ]
    for step in script {
      let change = MonitoredModifierChange(
        virtualKeyCode: 61, deviceFlags: step.flags, timestampSeconds: step.at)
      XCTAssertEqual(
        watch.observe(change, keysPressed: step.count, readAtSeconds: step.at), .noSummon)
    }
  }
}

// The watch on the Accessibility permission, with a permission the test sets,
// time moved by hand, and a distributed notification of a name no other
// program listens for, so the Mac's own permissions are neither read nor
// changed and no other application is told anything.

import Foundation
import TfiiPanelModel
import XCTest

@MainActor
final class AccessibilityTrustWatchTests: XCTestCase {
  private typealias Watch = AccessibilityTrustWatch

  private let changeName = Foundation.Notification.Name("tfii-panel-tests.\(UUID().uuidString)")
  private let sleeper = ManualSleeper()
  private let changes = Counter()
  private let looks = Counter()
  private var permission = false
  private var watch: AccessibilityTrustWatch?

  override func tearDown() async throws {
    DistributedNotificationCenter.default().suspended = false
    watch?.stop()
    sleeper.wakeAll()
    try await super.tearDown()
  }

  private func startWatch() -> AccessibilityTrustWatch {
    let started = Watch(
      changeName: changeName,
      sleep: { [sleeper] duration in await sleeper.sleep(duration) },
      readTrust: { [unowned self] in
        _ = self.looks.increment()
        return self.permission
      },
      onChange: { [changes] _ in _ = changes.increment() })
    watch = started
    return started
  }

  private func postChange() {
    DistributedNotificationCenter.default().postNotificationName(
      changeName, object: nil, userInfo: nil, deliverImmediately: false)
  }

  private func looked(_ count: Int) async {
    let looks = self.looks
    await until("look \(count)") { looks.value == count }
  }

  private func asked(_ delays: [Duration]) async {
    let sleeper = self.sleeper
    await until("asked for \(delays)") { sleeper.requestedDelays.sorted() == delays.sorted() }
  }

  func testTheNameIsTheOneMacOSPostsAndTheTimesAreThoseStated() {
    XCTAssertEqual(Watch.systemChangeName.rawValue, "com.apple.accessibility.api")
    XCTAssertEqual(Watch.settlingDelays, [.milliseconds(250), .seconds(1)])
    XCTAssertEqual(Watch.slowLook, .seconds(30))
  }

  /// The change comes during the first reading, which misses it.
  func testAChangeDuringTheFirstReadingIsNotLost() async {
    var isFirst = true
    watch = Watch(
      changeName: changeName, sleep: { [sleeper] duration in await sleeper.sleep(duration) },
      readTrust: { [unowned self] in
        defer { isFirst = false }
        if isFirst { self.postChange() }
        return !isFirst
      },
      onChange: { [changes] _ in _ = changes.increment() })
    await until("the change is said") { [changes] in changes.value == 1 }
  }

  /// Told twice in quick succession, only the later looks go on.
  func testBeingToldAgainStartsTheLooksThatFollowAfresh() async {
    let givenUp = Counter()
    watch = Watch(
      changeName: changeName,
      sleep: { [sleeper] duration in
        await sleeper.sleep(duration)
        if Task.isCancelled { _ = givenUp.increment() }
      },
      readTrust: { [looks] in looks.increment() < 0 }, onChange: { _ in })
    for told in 1...2 {
      postChange()
      await asked([Watch.slowLook] + Array(repeating: Watch.settlingDelays[0], count: told))
    }
    sleeper.wake(askedFor: Watch.settlingDelays[0])
    await until("the earlier looks are given up") { givenUp.value == 1 }
    await asked([Watch.slowLook, Watch.settlingDelays[0]] + Watch.settlingDelays)
    XCTAssertEqual(looks.value, 4, "the first, one each time told, and one that follows")
  }

  /// Held back, as the notifications of an application not in front are.
  func testAChangeToldOfIsSeenAtOnceThoughThePanelIsNotInFront() async {
    let watch = startWatch()
    XCTAssertFalse(watch.isTrusted)
    DistributedNotificationCenter.default().suspended = true
    for trusted in [true, false] {
      permission = trusted
      postChange()
      let expected = changes.value + 1
      await until("the change is said") { [changes] in changes.value == expected }
      XCTAssertEqual(watch.isTrusted, trusted)
    }
  }

  /// The permission reads as changed only a moment after macOS says so.
  func testAPermissionThatReadsAsChangedLateIsSeenByTheLooksThatFollow() async {
    let watch = startWatch()
    postChange()
    await looked(2)
    await asked([Watch.slowLook, Watch.settlingDelays[0]])
    sleeper.wake(askedFor: Watch.settlingDelays[0])
    await looked(3)
    XCTAssertFalse(watch.isTrusted)
    await asked([Watch.slowLook] + Watch.settlingDelays)
    permission = true
    sleeper.wake(askedFor: Watch.settlingDelays[1])
    await looked(4)
    XCTAssertTrue(watch.isTrusted)
    XCTAssertEqual(changes.value, 1)
  }

  func testAChangeNeverToldOfIsSeenByTheSlowLook() async {
    let watch = startWatch()
    permission = true
    for look in 1...2 {
      await asked(Array(repeating: Watch.slowLook, count: look))
      XCTAssertEqual(looks.value, look, "looked before its time")
      sleeper.wake(askedFor: Watch.slowLook)
      await looked(look + 1)
    }
    XCTAssertTrue(watch.isTrusted)
    XCTAssertEqual(changes.value, 1, "said once")
  }

  /// The stopped watch is kept, as the monitor keeps its own: one let go
  /// would look no more whatever `stop` did.
  func testAStoppedWatchLooksNoMore() async {
    let looksOfTheStopped = Counter()
    let released = Counter()
    let stopped: AccessibilityTrustWatch
    do {
      let marker = ReleaseMarker(released)
      stopped = SlowLooksMarker.$held.withValue(marker) {
        Watch(
          changeName: changeName,
          sleep: { [sleeper] duration in await sleeper.sleep(duration) },
          readTrust: { looksOfTheStopped.increment() > 1 },
          onChange: { [changes] _ in _ = changes.increment() })
      }
    }
    postChange()
    await until("told") { looksOfTheStopped.value == 2 }
    await asked([Watch.slowLook, Watch.settlingDelays[0]])
    stopped.stop()
    sleeper.wakeAll()
    await until("the slow looks have ended") { released.value == 1 }
    // A watch started later is told of this change; the stopped one, which
    // was listening first, would have been told before it.
    _ = startWatch()
    postChange()
    await looked(2)
    XCTAssertEqual(looksOfTheStopped.value, 2)
    XCTAssertEqual(changes.value, 1)
    withExtendedLifetime(stopped) {}
  }
}

/// Held by a task made while it is set, for as long as that task runs.
private enum SlowLooksMarker {
  @TaskLocal static var held: ReleaseMarker?
}

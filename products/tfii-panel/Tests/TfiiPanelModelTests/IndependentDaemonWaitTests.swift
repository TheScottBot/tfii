// Independent tests of the client's wait for the daemon (test-T46): stopping
// at each step, calls beside the wait, a refused hello, and real directories
// moved away. Every wait is for a double or a real change to say that
// something happened.

import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// A scripted connector whose first watch or first connection is held.
struct HeldConnector: DaemonConnector {
  let inner: ScriptedConnector
  let watchGate: Gate?
  let connectionGate: Gate?

  func connect() async throws(TransportFailure) -> any DaemonByteStream {
    let stream = try await inner.connect()
    await connectionGate?.pass()
    return stream
  }

  func watchForDaemon() async -> (any DaemonWatch)? {
    let watch = await inner.watchForDaemon()
    await watchGate?.pass()
    return watch
  }
}

final class IndependentDaemonWaitTests: XCTestCase {
  private typealias Client = ReconnectingDaemonClient
  private typealias Support = IndependentDaemonClientTests

  // MARK: Stopping

  /// Starts a client, stops it while `gate` holds it, and checks that what
  /// it was given afterwards was let go of.
  private func stopWhileHeld(
    _ connector: HeldConnector, at gate: Gate, attempts: Int, file: StaticString = #filePath,
    line: UInt = #line
  ) async {
    let released = Counter()
    let sleeper = ManualSleeper()
    let observations = ClientObservations()
    do {
      let marker = ReleaseMarker(released)
      let client = Support.makeClient(
        connector, sleeper: sleeper, observations: observations,
        now: { withExtendedLifetime(marker) { ContinuousClock.now } })
      await client.start(
        onLinkStateChange: { state in observations.record(state) }, onThingsChanged: {})
      await until("held") { gate.isReached }
      await client.stop()
      gate.open()
    }
    await until("every task of the client has ended") { released.value == 1 }
    XCTAssertEqual(connector.inner.openWatches, 0, "a watch was kept", file: file, line: line)
    XCTAssertEqual(connector.inner.attemptsMade, attempts, file: file, line: line)
    XCTAssertEqual(observations.linkStates, [.connecting], file: file, line: line)
    XCTAssertEqual(observations.logLines, [], file: file, line: line)
    XCTAssertEqual(sleeper.requestedDelays, [], file: file, line: line)
  }

  func testStoppingWhileTheWatchIsBeingMadeKeepsNoWatchAndConnectsToNothing() async {
    let gate = Gate()
    let connector = HeldConnector(
      inner: ScriptedConnector([]), watchGate: gate, connectionGate: nil)
    await stopWhileHeld(connector, at: gate, attempts: 0)
  }

  func testStoppingWhileConnectingClosesTheSessionThatArrives() async {
    let gate = Gate()
    let stream = Support.subscribingDaemon()
    let connector = HeldConnector(
      inner: ScriptedConnector([.stream(stream)]), watchGate: nil, connectionGate: gate)
    await stopWhileHeld(connector, at: gate, attempts: 1)
    XCTAssertGreaterThan(stream.closeCount, 0, "the session was left open")
  }

  // MARK: Calls beside the wait

  func testManyCallsDuringTheWaitShareOneAttemptWhichEndsIt() async {
    let gate = Gate()
    let stream = Support.subscribingDaemon()
    let connector = ScriptedConnector([.failure("absent"), .stream(stream)]) { number, _ in
      if number == 2 { await gate.pass() }
    }
    let (client, sleeper, observations) = await Support.started(connector)
    await until("waiting") { sleeper.requestedDelays == [Client.slowLook] }
    let searches = (0..<8).map { _ in Task { await client.search(try! Query("x")) } }
    await until("connecting") { gate.isReached }
    // The loop is woken beside the calls, and joins or follows them.
    connector.tellOfChange()
    gate.open()
    for search in searches {
      let answer = await search.value
      XCTAssertNil(answer.failure)
    }
    await Support.waitUntilConnected(observations)
    XCTAssertEqual(connector.attemptsMade, 2, "more than one session was opened")
    XCTAssertEqual(observations.logLines.map(\.event), ["daemon_connected"])
    await client.stop()
    XCTAssertEqual(connector.openWatches, 0)
    sleeper.wakeAll()
  }

  /// The loop goes on after a session that only a call opened.
  func testTheEndOfASessionACallOpenedIsFollowedToo() async {
    let opened = Support.subscribingDaemon()
    let connector = ScriptedConnector([
      .failure("absent"), .stream(opened), .stream(Support.subscribingDaemon()),
    ])
    let clock = ManualClock()
    let (client, sleeper, observations) = await Support.started(connector, now: { clock.now })
    await until("waiting") { sleeper.requestedDelays.count == 1 }
    let answer = await client.search(try! Query("x"))
    XCTAssertNil(answer.failure)
    await Support.waitUntilConnected(observations)
    clock.advance(by: Client.lastingConnection)
    opened.endStream()
    await until("followed") {
      connector.attemptsMade == 3
        && observations.logLines.map(\.event) == ["daemon_connected", "daemon_reconnected"]
    }
    await Support.waitUntilConnected(observations)
    XCTAssertEqual(sleeper.requestedDelays, [Client.slowLook], "nothing was waited out")
    await client.stop()
    sleeper.wakeAll()
  }

  // MARK: A daemon that refuses

  static func refusingDaemon() -> InMemoryByteStream {
    let stream = InMemoryByteStream()
    stream.answerSentLine = { line, stream in
      if case .hello(let id, _)? = DaemonReplies.decodedRequest(line) {
        stream.feed(
          DaemonReplies.refusal(of: id, reason: .unsupportedVersion, message: "too old"))
      }
    }
    return stream
  }

  /// A refusal is shown at once and written once, with the refusal's own
  /// reason, and a new daemon in its place is met by the change it makes.
  func testARefusedHelloIsShownAndWrittenOnceAndANewDaemonIsMetByItsChange() async {
    let refusing = (0..<3).map { _ in Self.refusingDaemon() }
    let connector = ScriptedConnector(
      refusing.map { stream in .stream(stream) } + [.stream(Support.subscribingDaemon())])
    let clock = ManualClock()
    let (client, sleeper, observations) = await Support.started(connector, now: { clock.now })
    for wait in 1...3 {
      await until("wait \(wait)") { sleeper.requestedDelays.count == wait }
      XCTAssertEqual(
        observations.latestLinkState,
        .unreachable(explanation: "tfiid refused the request: too old"))
      clock.advance(by: .seconds(30))
      if wait < 3 { sleeper.wakeAll() }
    }
    connector.tellOfChange()
    await Support.waitUntilConnected(observations)
    XCTAssertEqual(sleeper.requestedDelays, [.seconds(1), .seconds(2), .seconds(4)])
    XCTAssertEqual(
      observations.logLines,
      [
        PanelLogLine(
          event: "daemon_unreachable",
          fields: ["reason": "refused_unsupported_version", "waited_seconds": "30"]),
        PanelLogLine(event: "daemon_connected", fields: [:]),
      ])
    for stream in refusing { XCTAssertGreaterThan(stream.closeCount, 0) }
    await client.stop()
    sleeper.wakeAll()
  }

  /// A daemon that crashes before it answers the hello, and is started again
  /// each time, is met at most once a second too.
  func testADaemonCrashingInItsHelloIsMetAtMostOnceASecond() async {
    let streams = (0..<4).map { _ in InMemoryByteStream() }
    for stream in streams { stream.endStream() }
    let connector = ScriptedConnector(streams.map { stream in .stream(stream) })
    let clock = ManualClock()
    let (client, sleeper, _) = await Support.started(connector, now: { clock.now })
    let restarted = Duration.milliseconds(400)
    let rest = Client.leastBetweenConnections - restarted
    for (round, delay) in Client.retryDelays.prefix(3).enumerated() {
      await until("wait \(round + 1)") { sleeper.requestedDelays.count == round * 2 + 1 }
      clock.advance(by: restarted)
      connector.tellOfChange()
      await until("the rest of the second") { sleeper.requestedDelays.count == round * 2 + 2 }
      guard sleeper.requestedDelays.suffix(2) == [delay, rest] else {
        XCTFail("not held back: \(sleeper.requestedDelays)")
        await client.stop()
        return
      }
      XCTAssertEqual(connector.attemptsMade, round + 1, "met again within the second")
      clock.advance(by: rest)
      sleeper.wake(askedFor: rest)
    }
    await until("met the fourth time") { connector.attemptsMade == 4 }
    await client.stop()
    sleeper.wakeAll()
  }

  // MARK: Real directories

  /// Tells the test when a change is seen on a real watch.
  private func changeSeen(_ watch: any DaemonWatch) -> Counter {
    let seen = Counter()
    Task { if await watch.changed() { _ = seen.increment() } }
    return seen
  }

  /// A change before anyone asks is kept; the directory moved away or removed
  /// is a change; and a directory made below a watched parent is one.
  func testARealWatchTellsOfEachWayTheDirectoryChanges() async throws {
    let scratch = try FakeUnixDaemon.makeShortFolder()
    defer { try? FileManager.default.removeItem(atPath: scratch) }
    let files = FileManager.default
    let folder = scratch + "/a/b"
    let steps: [(name: String, change: () throws -> Void)] = [
      (
        "made below a parent",
        { try files.createDirectory(atPath: folder, withIntermediateDirectories: true) }
      ),
      ("a name taken", { _ = files.createFile(atPath: folder + "/d.sock", contents: nil) }),
      ("moved away", { try files.moveItem(atPath: folder, toPath: scratch + "/a/c") }),
      ("moved back", { try files.moveItem(atPath: scratch + "/a/c", toPath: folder) }),
      ("removed", { try files.removeItem(atPath: folder) }),
    ]
    for step in steps {
      let made = await UnixSocketConnector(socketPath: folder + "/d.sock").watchForDaemon()
      let watch = try XCTUnwrap(made, step.name)
      try step.change()
      let seen = changeSeen(watch)
      await until(step.name) { seen.value == 1 }
      await watch.cancel()
      await watch.cancel()
    }
  }

  func testAWatchCancelledWhileAskedAnswersThatNothingChanged() async throws {
    let scratch = try FakeUnixDaemon.makeShortFolder()
    defer { try? FileManager.default.removeItem(atPath: scratch) }
    let made = await UnixSocketConnector(socketPath: scratch + "/d.sock").watchForDaemon()
    let watch = try XCTUnwrap(made)
    async let changed = watch.changed()
    await watch.cancel()
    let answer = await changed
    XCTAssertFalse(answer)
  }
}

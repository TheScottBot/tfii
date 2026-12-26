// How the client waits for the daemon (T46), against doubles. Time moves only
// as a test says, and each wait is for a double to say that something has
// happened to it, so nothing here depends on how fast the machine is.

import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

final class DaemonWaitTests: XCTestCase {
  private typealias Client = ReconnectingDaemonClient

  private struct Started {
    let client: ReconnectingDaemonClient
    let sleeper: ManualSleeper
    let observations: ClientObservations
    let clock: ManualClock

    var isConnected: Bool {
      if case .connected = observations.latestLinkState { return true }
      return false
    }

    var events: [String] { observations.logLines.map(\.event) }
  }

  private func started(_ connector: ScriptedConnector) async -> Started {
    let clock = ManualClock()
    let (client, sleeper, observations) = await IndependentDaemonClientTests.started(
      connector, now: { clock.now })
    return Started(client: client, sleeper: sleeper, observations: observations, clock: clock)
  }

  private func attempts(_ count: Int, _ connector: ScriptedConnector) async {
    await until("attempt \(count)") { connector.attemptsMade == count }
  }

  private func waits(_ count: Int, _ started: Started) async {
    await until("wait \(count)") { started.sleeper.requestedDelays.count == count }
  }

  private func daemon() -> InMemoryByteStream { IndependentDaemonClientTests.subscribingDaemon() }

  // MARK: An absent daemon

  func testALateDaemonIsMetByTheChangeAndTheStartSaysNothingOfWaiting() async {
    let connector = ScriptedConnector([.failure("no socket"), .stream(daemon())])
    let run = await started(connector)
    await waits(1, run)
    run.clock.advance(by: .seconds(3))
    connector.tellOfChange()
    await until("connected") { run.isConnected }
    XCTAssertEqual(run.sleeper.requestedDelays, [Client.slowLook], "nothing else was slept")
    XCTAssertEqual(run.events, ["daemon_connected"])
    XCTAssertEqual(connector.steps, ["watch", "attempt", "watch", "attempt"])
    await run.client.stop()
  }

  /// The daemon is ready after the attempt began and before the wait does.
  func testADaemonReadyBetweenTheWatchAndTheWaitIsNotMissed() async {
    let connector = ScriptedConnector([.failure("no socket"), .stream(daemon())]) {
      number, connector in
      if number == 1 { connector.tellOfChange() }
    }
    let run = await started(connector)
    await waits(2, run)
    run.sleeper.wake(askedFor: Client.leastBetweenAttempts)
    await until("connected") { run.isConnected }
    await run.client.stop()
  }

  func testADirectoryThatChangesAllTheTimeIsLookedAtAtABoundedRate() async {
    let connector = ScriptedConnector([]) { _, connector in connector.tellOfChange() }
    let run = await started(connector)
    for look in 1...20 {
      // Each look asks for the slow look and for the least time first.
      await waits(look * 2, run)
      for _ in 0..<50 { connector.tellOfChange() }
      XCTAssertEqual(connector.attemptsMade, look, "an attempt before its time")
      run.sleeper.wake(askedFor: Client.leastBetweenAttempts)
      await attempts(look + 1, connector)
    }
    XCTAssertEqual(
      run.observations.linkStates,
      [.connecting, .unreachable(explanation: "no daemon is listening")], "shown once")
    await run.client.stop()
  }

  func testAnAbsenceIsWrittenOnceAtTheFirstSlowLookAndAgainOnlyForTheNext() async {
    let stream = daemon()
    let connector = ScriptedConnector([
      .failure("gone"), .failure("gone"), .failure("gone"), .stream(stream),
    ])
    let run = await started(connector)
    let line = PanelLogLine(
      event: "daemon_unreachable", fields: ["reason": "connect_failed", "waited_seconds": "30"])
    await waits(1, run)
    XCTAssertEqual(run.observations.logLines, [], "written before the slow look")
    for look in 2...3 {
      run.clock.advance(by: Client.slowLook)
      run.sleeper.wakeAll()
      await waits(look, run)
      XCTAssertEqual(run.observations.logLines, [line])
    }
    run.sleeper.wakeAll()
    await until("connected") { run.isConnected }
    run.clock.advance(by: Client.lastingConnection)
    stream.endStream()
    await waits(4, run)
    run.clock.advance(by: Client.slowLook)
    run.sleeper.wakeAll()
    await waits(5, run)
    XCTAssertEqual(
      run.observations.logLines, [line, PanelLogLine(event: "daemon_connected", fields: [:]), line])
    await run.client.stop()
  }

  // MARK: A daemon that ends

  func testRestartsInARowAreFollowedAndWriteOnlyTheReconnections() async {
    let streams = (0..<3).map { _ in daemon() }
    let connector = ScriptedConnector([
      .stream(streams[0]), .failure("stale"), .stream(streams[1]), .failure("stale"),
      .stream(streams[2]),
    ])
    let run = await started(connector)
    for (index, stream) in streams.prefix(2).enumerated() {
      await until("connection \(index + 1)") { run.isConnected }
      run.clock.advance(by: Client.lastingConnection)
      stream.endStream()
      // Tried at once; the stale socket refuses, which leads to waiting.
      await waits(index + 1, run)
      XCTAssertEqual(connector.attemptsMade, index * 2 + 2, "a refused attempt went round again")
      XCTAssertEqual(
        run.observations.latestLinkState, .unreachable(explanation: "stale"), "shown at once")
      run.clock.advance(by: .seconds(1))
      connector.tellOfChange()
      await attempts(index * 2 + 3, connector)
    }
    await until("connected again") { run.isConnected }
    XCTAssertEqual(run.sleeper.requestedDelays, [Client.slowLook, Client.slowLook])
    XCTAssertEqual(run.events, ["daemon_connected", "daemon_reconnected", "daemon_reconnected"])
    await run.client.stop()
  }

  /// A restart can fall within a request the client makes for itself.
  func testADaemonEndingDuringTheSubscriptionWritesNothingOfIt() async {
    let ending = InMemoryByteStream()
    let answering = daemon()
    ending.answerSentLine = { line, stream in
      if case .changesSubscribe? = DaemonReplies.decodedRequest(line) {
        stream.endStream()
      } else {
        answering.answerSentLine(line, stream)
      }
    }
    let connector = ScriptedConnector([.stream(ending), .stream(daemon())])
    let run = await started(connector)
    await waits(1, run)
    XCTAssertEqual(run.events, ["daemon_connected"])
    await run.client.stop()
  }

  /// A new daemon ends the growing wait after a short connection, even when
  /// it was ready before the end of the old one was seen.
  func testANewDaemonEndsTheWaitAfterADroppedConnection() async {
    let streams = (0..<3).map { _ in daemon() }
    let connector = ScriptedConnector(streams.map { stream in .stream(stream) })
    let run = await started(connector)
    await until("connected") { run.isConnected }
    run.clock.advance(by: .seconds(5))
    connector.tellOfChange()
    streams[0].endStream()
    await attempts(2, connector)
    await until("connected again") { run.isConnected }
    run.clock.advance(by: .seconds(5))
    streams[1].endStream()
    await waits(2, run)
    connector.tellOfChange()
    await attempts(3, connector)
    XCTAssertEqual(run.sleeper.requestedDelays, [.seconds(1), .seconds(2)], "neither ran out")
    await run.client.stop()
  }

  func testADaemonCrashingInALoopIsMetAtMostOnceASecond() async {
    let streams = (0..<6).map { _ in daemon() }
    let connector = ScriptedConnector(streams.map { stream in .stream(stream) })
    let run = await started(connector)
    let shortLife = Duration.milliseconds(300)
    for (index, stream) in streams.dropLast().enumerated() {
      await until("connection \(index + 1)") {
        connector.attemptsMade == index + 1 && run.isConnected
      }
      run.clock.advance(by: shortLife)
      stream.endStream()
      connector.tellOfChange()
      let rest = Client.leastBetweenConnections - shortLife
      await until("the rest of the second is asked for") {
        run.sleeper.requestedDelays.filter { delay in delay == rest }.count == index + 1
      }
      XCTAssertEqual(connector.attemptsMade, index + 1, "met again within the second")
      run.sleeper.wake(askedFor: rest)
    }
    await attempts(6, connector)
    await run.client.stop()
  }

  /// A daemon that is there but refuses the hello changes nothing in the
  /// directory when it mends, so it keeps the growing delays.
  func testADaemonThatEndsEveryHelloIsTriedWithGrowingDelays() async {
    let streams = (0..<3).map { _ in InMemoryByteStream() }
    for stream in streams { stream.endStream() }
    let connector = ScriptedConnector(streams.map { stream in .stream(stream) })
    let run = await started(connector)
    for attempt in 1...3 {
      await waits(attempt, run)
      if attempt < 3 { run.sleeper.wakeAll() }
    }
    XCTAssertEqual(run.sleeper.requestedDelays, [.seconds(1), .seconds(2), .seconds(4)])
    XCTAssertEqual(run.observations.logLines, [])
    await run.client.stop()
  }

  // MARK: Calls and stopping

  func testASessionACallOpensEndsTheWait() async throws {
    let connector = ScriptedConnector([.failure("full queue"), .stream(daemon())])
    let run = await started(connector)
    await waits(1, run)
    let answer = await run.client.search(try Query("x"))
    XCTAssertNil(answer.failure)
    await until("shown as connected, with no wait run out") { run.isConnected }
    XCTAssertEqual(connector.attemptsMade, 2)
    await run.client.stop()
  }

  /// A call's attempt that began before the watch proves nothing about a
  /// daemon ready since, so the client makes one of its own.
  func testAnAttemptThatBeganBeforeTheWatchIsNotReliedOn() async throws {
    let gate = GatedConnector(stream: InMemoryByteStream())
    let connector = ScriptedConnector([.failure("absent"), .stream(daemon())]) {
      number, connector in
      guard number == 1 else { return }
      _ = try? await gate.connect()
      connector.note("the call's attempt ends")
    }
    let observations = ClientObservations()
    let client = IndependentDaemonClientTests.makeClient(
      connector, sleeper: ManualSleeper(), observations: observations)
    let searching = Task { await client.search(try! Query("x")) }
    await until("the call is connecting") { gate.isWaiting }
    await client.start(
      onLinkStateChange: { state in observations.record(state) }, onThingsChanged: {})
    // Served after the client's first turn, in which it meets that attempt.
    _ = await client.linkState
    gate.open()
    await IndependentDaemonClientTests.waitUntilConnected(observations)
    _ = await searching.value
    // The watch is made while the call's attempt is held, or just after.
    XCTAssertEqual(
      connector.steps.filter { step in step != "watch" },
      ["attempt", "the call's attempt ends", "attempt"])
    XCTAssertEqual(connector.steps.last, "attempt", "the attempt came before the watch")
    // The call's own failure is said; the wait's is not.
    XCTAssertEqual(
      Set(observations.logLines.map(\.event)), ["daemon_unreachable", "daemon_connected"])
    await client.stop()
  }

  func testStoppingEndsTheWaitAndTheWatch() async {
    for connects in [false, true] {
      let connector = ScriptedConnector(connects ? [.stream(daemon())] : [])
      let sleeper = ManualSleeper()
      let observations = ClientObservations()
      let released = Counter()
      do {
        let marker = ReleaseMarker(released)
        let client = IndependentDaemonClientTests.makeClient(
          connector, sleeper: sleeper, observations: observations,
          now: { withExtendedLifetime(marker) { ContinuousClock.now } })
        await client.start(
          onLinkStateChange: { state in observations.record(state) }, onThingsChanged: {})
        if connects {
          await IndependentDaemonClientTests.waitUntilConnected(observations)
        } else {
          await until("waiting") { sleeper.requestedDelays.count == 1 }
        }
        XCTAssertEqual(connector.openWatches, 1, "one watch at a time")
        await client.stop()
        XCTAssertEqual(connector.openWatches, 0)
      }
      connector.tellOfChange()
      sleeper.wakeAll()
      await until("every task of the client has ended") { released.value == 1 }
      XCTAssertEqual(connector.attemptsMade, 1)
      XCTAssertEqual(connector.openWatches, 0)
    }
  }

  // MARK: What an attempt, an absence and an end say

  /// The daemon is ready after a call's attempt has looked and before the
  /// watch stands, so nothing tells of it: only an attempt that follows the
  /// watch can meet it.
  func testAnAttemptThatBeganWhileTheWatchWasBeingMadeIsNotReliedOn() async {
    let watchGate = Gate()
    let callGate = Gate()
    let scripted = ScriptedConnector([.failure("absent"), .stream(daemon())]) { number, connector in
      guard number == 1 else { return }
      await callGate.pass()
      connector.note("the call's attempt ends")
    }
    let (client, sleeper, observations) = await IndependentDaemonClientTests.started(
      HeldConnector(inner: scripted, watchGate: watchGate, connectionGate: nil))
    await until("the watch is being made") { watchGate.isReached }
    let searching = Task { await client.search(try! Query("x")) }
    await until("the call is connecting") { callGate.isReached }
    watchGate.open()
    _ = await client.linkState
    callGate.open()
    _ = await searching.value
    await until("an attempt of its own, or a wait") {
      scripted.attemptsMade == 2 || !sleeper.requestedDelays.isEmpty
    }
    XCTAssertEqual(
      scripted.steps, ["watch", "attempt", "the call's attempt ends", "attempt"],
      "waits although no attempt followed the watch")
    if scripted.attemptsMade == 2 {
      await IndependentDaemonClientTests.waitUntilConnected(observations)
    }
    await client.stop()
    sleeper.wakeAll()
  }

  /// A reason that comes back is not written again, so two that alternate
  /// give two lines.
  func testAnAbsenceIsWrittenOnceForEachReasonItIsFoundToHave() async {
    let connector = ScriptedConnector(
      [.failure("absent"), .failure("absent")]
        + (0..<4).flatMap { _ -> [ScriptedConnector.Attempt] in
          [.stream(IndependentDaemonWaitTests.refusingDaemon()), .failure("absent")]
        })
    let run = await started(connector)
    for wait in 1...10 {
      await waits(wait, run)
      run.clock.advance(by: Client.slowLook)
      if wait < 10 { run.sleeper.wakeAll() }
    }
    XCTAssertEqual(
      run.observations.logLines,
      [("connect_failed", "30"), ("refused_unsupported_version", "60")].map { reason, waited in
        PanelLogLine(
          event: "daemon_unreachable", fields: ["reason": reason, "waited_seconds": waited])
      })
    await run.client.stop()
    run.sleeper.wakeAll()
  }

  /// A daemon that answers all but the subscription, where `reply` acts.
  private func daemon(
    onSubscribe reply: @escaping @Sendable (RequestId, InMemoryByteStream) -> Void
  ) -> InMemoryByteStream {
    let answering = daemon()
    let stream = InMemoryByteStream()
    stream.answerSentLine = { line, stream in
      if case .changesSubscribe(let id, _)? = DaemonReplies.decodedRequest(line) {
        reply(id, stream)
      } else {
        answering.answerSentLine(line, stream)
      }
    }
    return stream
  }

  func testAnEndDuringTheSubscriptionIsShownWithItsOwnReason() async {
    let oversized = daemon { _, stream in
      stream.feed(Data(repeating: UInt8(ascii: "a"), count: maximumMessageBytes + 2))
    }
    let refusing = daemon { id, stream in
      stream.feed(DaemonReplies.refusal(of: id, reason: .internalError, message: "not now"))
    }
    for (stream, explanation) in [
      (oversized, SessionEndReason.lineTooLong.explanation),
      (refusing, "tfiid refused the request: not now"),
    ] {
      let run = await started(ScriptedConnector([.stream(stream)]))
      await waits(1, run)
      XCTAssertEqual(run.observations.latestLinkState, .unreachable(explanation: explanation))
      await run.client.stop()
      run.sleeper.wakeAll()
    }
  }

  /// The tray's own look at the providers is answered as the daemon ends, and
  /// the answer reaches the client only after the end has been shown.
  func testAProvidersAnswerAfterTheEndIsNotShown() async {
    let gate = Gate()
    let asked = Counter()
    let answering = daemon()
    let stream = InMemoryByteStream()
    stream.answerSentLine = { line, stream in
      answering.answerSentLine(line, stream)
      if case .providersList? = DaemonReplies.decodedRequest(line), asked.increment() == 2 {
        stream.endStream()
      }
    }
    let connector = LateSendingConnector(
      inner: stream, gate: gate, isHeld: { asked.value == 2 })
    let (client, sleeper, observations) = await IndependentDaemonClientTests.started(connector)
    await until("subscribed") { stream.linesSent.count == 3 }
    let reading = Task { await client.refreshProviders() }
    await until("the end is shown") {
      if case .unreachable? = observations.latestLinkState { return gate.isReached }
      return false
    }
    gate.open()
    await reading.value
    XCTAssertEqual(
      observations.linkStates,
      [
        .connecting, .connected(providers: []),
        .unreachable(explanation: SessionEndReason.closedByDaemon.explanation),
      ])
    await client.stop()
    sleeper.wakeAll()
  }

  func testARefusedPathKeepsNoWatch() async {
    let connector = ScriptedConnector([.refusedPath("too long")])
    let run = await started(connector)
    await until("said") { !run.observations.logLines.isEmpty }
    XCTAssertEqual(connector.steps, ["watch", "attempt"])
    XCTAssertEqual(connector.openWatches, 0)
    await run.client.stop()
  }

  func testADaemonThatRefusesToListItsProvidersIsShownAsConnected() async {
    let stream = daemonStream { request in
      switch request {
      case .providersList(let id, _):
        return DaemonReplies.refusal(of: id, reason: .internalError, message: "no")
      case .changesSubscribe(let id, _): return DaemonReplies.success(id, .changesSubscribe)
      default: return nil
      }
    }
    let run = await started(ScriptedConnector([.stream(stream)]))
    await until("subscribed") { stream.linesSent.count == 3 }
    XCTAssertEqual(run.observations.linkStates, [.connecting, .connected(providers: nil)])
    XCTAssertEqual(run.events, ["daemon_connected", "providers_failed"])
    await run.client.stop()
  }

  /// The client is not started, so only the call itself can find that the
  /// session has ended.
  func testACallIsNotHandedASessionThatHasEnded() async {
    let ending = IndependentDaemonClientTests.subscribingDaemon()
    let answering = daemon()
    let searches = Counter()
    ending.answerSentLine = { line, stream in
      if case .thingsSearch? = DaemonReplies.decodedRequest(line), searches.increment() == 2 {
        stream.endStream()
      } else {
        answering.answerSentLine(line, stream)
      }
    }
    let connector = ScriptedConnector([.stream(ending), .stream(daemon())])
    let client = IndependentDaemonClientTests.makeClient(
      connector, sleeper: ManualSleeper(), observations: ClientObservations())
    var failures: [DaemonCallFailure?] = []
    for _ in 1...3 { failures.append(await client.search(try! Query("x")).failure) }
    XCTAssertEqual(failures, [nil, .connectionEnded, nil])
    XCTAssertEqual(connector.attemptsMade, 2)
    await client.stop()
  }
}

/// One connection, on which a send waits at the gate, once its line has been
/// answered, while `isHeld` says so.
private final class LateSendingConnector: DaemonConnector, DaemonByteStream {
  private let inner: InMemoryByteStream
  private let gate: Gate
  private let isHeld: @Sendable () -> Bool

  init(inner: InMemoryByteStream, gate: Gate, isHeld: @escaping @Sendable () -> Bool) {
    self.inner = inner
    self.gate = gate
    self.isHeld = isHeld
  }

  func connect() async throws(TransportFailure) -> any DaemonByteStream { self }

  func watchForDaemon() async -> (any DaemonWatch)? { nil }

  func send(_ bytes: Data) async throws(TransportFailure) {
    try await inner.send(bytes)
    if isHeld() { await gate.pass() }
  }

  func receive() async throws(TransportFailure) -> Data? { try await inner.receive() }

  func close() { inner.close() }
}

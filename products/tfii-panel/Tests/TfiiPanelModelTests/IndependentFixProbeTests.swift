// Independent probes (test-T9, second round) of dev-T9's fixes to the
// daemon client and the view model: the stop() race, the 10 second lasting
// rule at its edges, the refresh after missed events and not on the first
// connection, refused lines logged by category, the socket path bound at
// its edge, and the guard on a second Return.

import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

extension IndependentDaemonClientTests {
  /// Runs `use` with a client started on one daemon, stops the client, and
  /// waits until every task of the client has ended, after which nothing is
  /// left that could still close the session. Whether it, or a task, was left.
  private static func leftOpenAfterStop(
    _ use: (ReconnectingDaemonClient) async -> Task<Void, Never>?
  ) async -> Bool {
    let stream = subscribingDaemon()
    let released = Counter()
    do {
      let marker = ReleaseMarker(released)
      let (client, _, _) = await started(
        ScriptedConnector([.stream(stream)]), now: { marker.time })
      let call = await use(client)
      await client.stop()
      await call?.value
    }
    await until("every task of the client has ended") { released.value == 1 }
    guard released.value == 1 else { return true }
    let saidHello = stream.wasSent { request in
      if case .hello = request { return true }
      return false
    }
    return saidHello && stream.closeCount == 0
  }

  // MARK: The stop() race

  /// Stops at every point of a connection being made, many times over: any
  /// stream that said hello must be closed afterwards. The yields only vary
  /// where the stop falls; nothing is waited for with them.
  func testStopRacingAConnectionNeverLeavesASessionOpen() async {
    var firstLeak: Int?
    for iteration in 0..<1500 where firstLeak == nil {
      let isLeft = await Self.leftOpenAfterStop { _ in
        for _ in 0..<(iteration % 12) { await Task.yield() }
        return nil
      }
      if isLeft { firstLeak = iteration }
    }
    XCTAssertNil(firstLeak, "the pass whose session stayed open after stop")
  }

  func testACallRacingStopNeverLeavesASessionOpen() async {
    var firstLeak: Int?
    for iteration in 0..<1500 where firstLeak == nil {
      let isLeft = await Self.leftOpenAfterStop { client in
        let searching = Task { _ = await client.search(try! Query("x")) }
        for _ in 0..<(iteration % 8) { await Task.yield() }
        return searching
      }
      if isLeft { firstLeak = iteration }
    }
    XCTAssertNil(firstLeak, "the pass whose session stayed open after stop")
  }

  func testACallAfterStopSaysSoAndConnectsNothing() async throws {
    let connector = ScriptedConnector([.failure("refused")])
    let (client, sleeper, _) = await Self.started(connector)
    await until("waiting to retry") { sleeper.requestedDelays.count == 1 }
    await client.stop()
    let answer = await client.search(try Query("x"))
    XCTAssertEqual(
      answer.failure, .unreachable(explanation: "the panel has closed its link to the daemon"))
    XCTAssertEqual(connector.attemptsMade, 1)
  }

  // MARK: The lasting rule

  /// The delays after two connections that each lasted `lasted`; a third
  /// is open at the end.
  private func delaysAfterTwoConnections(
    lasting lasted: Duration, waits: Bool
  ) async -> [Duration] {
    let clock = ManualClock()
    let streams = [Self.subscribingDaemon(), Self.subscribingDaemon(), Self.subscribingDaemon()]
    let connector = ScriptedConnector(streams.map { stream in .stream(stream) })
    let (client, sleeper, _) = await Self.started(connector, now: { clock.now })
    for (index, stream) in streams.prefix(2).enumerated() {
      await until("connection \(index + 1) subscribed") { stream.isSubscribed }
      clock.advance(by: lasted)
      stream.endStream()
      if waits {
        await until("retry \(index + 1) waits") { sleeper.requestedDelays.count == index + 1 }
        sleeper.wakeAll()
      }
    }
    await until("the third connection") { connector.attemptsMade == 3 }
    await client.stop()
    return sleeper.requestedDelays
  }

  func testAConnectionJustShortOfTenSecondsKeepsTheScheduleGrowing() async {
    let delays = await delaysAfterTwoConnections(
      lasting: ReconnectingDaemonClient.lastingConnection - .milliseconds(1), waits: true)
    XCTAssertEqual(delays, [.seconds(1), .seconds(2)])
  }

  func testTheEndOfAConnectionOfExactlyTenSecondsIsFollowedAtOnce() async {
    let delays = await delaysAfterTwoConnections(
      lasting: ReconnectingDaemonClient.lastingConnection, waits: false)
    XCTAssertEqual(delays, [])
  }

  func testADaemonGoneAfterAShortConnectionIsLookedForSlowly() async {
    let clock = ManualClock()
    let stream = Self.subscribingDaemon()
    let connector = ScriptedConnector([.stream(stream), .failure("gone"), .failure("gone")])
    let (client, sleeper, observations) = await Self.started(connector, now: { clock.now })
    await Self.waitUntilConnected(observations)
    stream.endStream()
    for attempt in 1...3 {
      await until("retry \(attempt)") { sleeper.requestedDelays.count == attempt }
      // The last retry is left waiting: woken, it would try a fourth time and
      // schedule a fourth delay, racing the assertions below.
      if attempt < 3 {
        sleeper.wakeAll()
      }
    }
    XCTAssertEqual(sleeper.requestedDelays, [.seconds(1), .seconds(30), .seconds(30)])
    XCTAssertEqual(connector.attemptsMade, 3, "no attempt after the last retry")
    await client.stop()
  }

  // MARK: The refresh

  func testTheFirstConnectionAloneAsksForNoRefresh() async {
    let stream = Self.subscribingDaemon()
    let (client, _, observations) = await Self.started(ScriptedConnector([.stream(stream)]))
    let told = await Self.timesToldBeforeOneMoreChange(stream, observations)
    XCTAssertEqual(told, 0)
    await client.stop()
  }

  /// Suggestion: a panel summoned while the daemon was away shows that it
  /// cannot be reached; when the first connection is then made, nothing
  /// tells it to search again, so the stale failure stays until the person
  /// types.
  func testTheFirstConnectionAfterTheDaemonWasAwayAsksForARefresh() async {
    let stream = Self.subscribingDaemon()
    let connector = ScriptedConnector([.failure("not running"), .stream(stream)])
    let (client, sleeper, observations) = await Self.started(connector)
    await until("waiting to retry") { sleeper.requestedDelays.count == 1 }
    sleeper.wakeAll()
    await Self.waitUntilConnected(observations)
    await until("the panel is told to search again once the daemon is reachable") {
      observations.thingsChangedCount > 0
    }
    await client.stop()
  }

  func testSeveralFailedAttemptsBeforeTheFirstConnectionAskForOneRefresh() async {
    let stream = Self.subscribingDaemon()
    let connector = ScriptedConnector([
      .failure("not running"), .failure("not running"), .stream(stream),
    ])
    let (client, sleeper, observations) = await Self.started(connector)
    for attempt in 1...2 {
      await until("retry \(attempt)") { sleeper.requestedDelays.count == attempt }
      sleeper.wakeAll()
    }
    await Self.waitUntilConnected(observations)
    let told = await Self.timesToldBeforeOneMoreChange(stream, observations)
    XCTAssertEqual(told, 1)
    await client.stop()
  }

  func testAnEndedConnectionThenAFailedAttemptAskForOneRefreshOnReturn() async {
    let first = Self.subscribingDaemon()
    let second = Self.subscribingDaemon()
    let connector = ScriptedConnector([.stream(first), .failure("gone"), .stream(second)])
    let (client, sleeper, observations) = await Self.started(connector)
    await Self.waitUntilConnected(observations)
    XCTAssertEqual(observations.thingsChangedCount, 0)
    first.endStream()
    for attempt in 1...2 {
      await until("retry \(attempt)") { sleeper.requestedDelays.count == attempt }
      sleeper.wakeAll()
    }
    let told = await Self.timesToldBeforeOneMoreChange(second, observations)
    XCTAssertEqual(told, 1)
    await client.stop()
  }

  // MARK: Refused lines

  func testAnOversizedLineIsLoggedByCategoryAndTheEndSaysWhy() async {
    let marker = "PRIVATEMARK"
    let stream = Self.subscribingDaemon(onSubscribe: { _, answeringStream in
      var oversized = Data(marker.utf8)
      oversized.append(Data(repeating: UInt8(ascii: "a"), count: maximumMessageBytes))
      answeringStream.feed(oversized)
    })
    let (client, sleeper, observations) = await Self.started(ScriptedConnector([.stream(stream)]))
    await until("waiting to reconnect") { sleeper.requestedDelays.count == 1 }
    let refusals = observations.logLines.filter { line in line.event == "daemon_line_refused" }
    XCTAssertEqual(refusals.map { line in line.fields["category"] }, ["oversized"])
    XCTAssertEqual(
      observations.logLines.last { line in line.event == "daemon_connection_ended" }?
        .fields["reason"], "line_too_long")
    if case .unreachable(let explanation)? = observations.latestLinkState {
      XCTAssertTrue(explanation.contains("\(maximumMessageBytes)"), explanation)
    } else {
      XCTFail("the end was not shown")
    }
    for line in observations.logLines {
      XCTAssertFalse(line.json.contains(marker))
    }
    await client.stop()
  }

  // MARK: The socket path bound

  func testAPathOfExactly103BytesIsTriedAnd104IsRefusedBeforeConnecting() async {
    let base = "/tmp/"
    let atLimit = base + String(repeating: "p", count: 103 - base.utf8.count)
    let overLimit = atLimit + "p"
    XCTAssertEqual(atLimit.utf8.count, 103)
    do {
      _ = try await UnixSocketConnector(socketPath: atLimit).connect()
      XCTFail("connected with nothing listening")
    } catch {
      XCTAssertEqual(error.reason, .connectFailed)
    }
    do {
      _ = try await UnixSocketConnector(socketPath: overLimit).connect()
      XCTFail("connected to an overlong path")
    } catch {
      XCTAssertEqual(error.reason, .socketPathRefused)
      XCTAssertTrue(error.explanation.contains("104"), error.explanation)
    }
  }

  func testARefusedPathIsLoggedApartFromAMissingDaemon() async {
    let overLimit = "/tmp/" + String(repeating: "p", count: 120)
    let released = Counter()
    let observations = ClientObservations()
    do {
      let marker = ReleaseMarker(released)
      _ = await Self.started(
        UnixSocketConnector(socketPath: overLimit), observations: observations,
        now: { marker.time })
    }
    // Never stopped, yet nothing of it is left: no wait can mend the path.
    await until("the client has ended by itself") { released.value == 1 }
    XCTAssertEqual(
      observations.logLines,
      [PanelLogLine(event: "daemon_unreachable", fields: ["reason": "socket_path_refused"])])
  }
}

@MainActor
final class IndependentConfirmationGuardTests: XCTestCase {
  func testAReturnAfterTheFirstFocusAnsweredIsSentAgain() async {
    let client = PanelClientDouble()
    client.answer("q", with: [SampleThings.result("one", title: "One")])
    client.focusAnswer = .success(.failed(reason: .timedOut, detail: nil))
    let viewModel = PanelViewModel(client: client, log: PanelLog { _ in })
    await viewModel.summon(by: .link)
    await viewModel.queryChanged(to: "q")
    client.holdFocus()
    let first = Task { await viewModel.confirm() }
    await until("in flight") { [client] in client.isHoldingFocus }
    await viewModel.confirm()
    client.releaseFocus()
    await first.value
    XCTAssertEqual(client.focusedThings.count, 1)
    await viewModel.confirm()
    XCTAssertEqual(client.focusedThings.count, 2, "the guard outlived the first focus")
  }
}

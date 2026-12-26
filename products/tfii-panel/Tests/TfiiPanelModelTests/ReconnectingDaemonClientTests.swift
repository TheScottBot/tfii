import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// What the client reported, gathered for assertions.
final class ClientObservations: @unchecked Sendable {
  private let lock = NSLock()
  private var states: [DaemonLinkState] = []
  private var changes = 0
  private var lines: [PanelLogLine] = []

  var linkStates: [DaemonLinkState] { lock.withLock { states } }
  var latestLinkState: DaemonLinkState? { lock.withLock { states.last } }
  var thingsChangedCount: Int { lock.withLock { changes } }
  var logLines: [PanelLogLine] { lock.withLock { lines } }

  func record(_ state: DaemonLinkState) {
    lock.withLock { states.append(state) }
    Happenings.tell()
  }
  func recordThingsChanged() {
    lock.withLock { changes += 1 }
    Happenings.tell()
  }
  func record(_ line: PanelLogLine) {
    lock.withLock { lines.append(line) }
    Happenings.tell()
  }
}

/// A clock the test moves by hand.
final class ManualClock: @unchecked Sendable {
  private let lock = NSLock()
  private var current = ContinuousClock.now

  var now: ContinuousClock.Instant { lock.withLock { current } }

  func advance(by duration: Duration) {
    lock.withLock { current += duration }
  }
}

/// A connector refusing the socket path before connecting, as the app's is
/// when the home folder makes the path too long.
struct PathRefusingConnector: DaemonConnector {
  func connect() async throws(TransportFailure) -> any DaemonByteStream {
    throw TransportFailure(explanation: "the socket path is too long", reason: .socketPathRefused)
  }

  func watchForDaemon() async -> (any DaemonWatch)? { nil }
}

final class ReconnectingDaemonClientTests: XCTestCase {
  private func makeClient(
    _ connector: any DaemonConnector, sleeper: ManualSleeper, observations: ClientObservations,
    providerRefreshInterval: Duration? = nil, clock: ManualClock = ManualClock()
  ) -> ReconnectingDaemonClient {
    ReconnectingDaemonClient(
      connector: connector, clientName: try! ClientName("tfii-panel tests"),
      sleep: { delay in await sleeper.sleep(delay) },
      log: PanelLog { line in observations.record(line) },
      callTimeout: .seconds(2), providerRefreshInterval: providerRefreshInterval,
      now: { clock.now })
  }

  private func start(_ client: ReconnectingDaemonClient, _ observations: ClientObservations) async {
    await client.start(
      onLinkStateChange: { state in observations.record(state) },
      onThingsChanged: { observations.recordThingsChanged() })
  }

  /// A client started on one answering daemon, with nothing to retry.
  private func startedOnOneAnsweringDaemon() async -> (
    InMemoryByteStream, ReconnectingDaemonClient, ClientObservations
  ) {
    let stream = answeringDaemon()
    let observations = ClientObservations()
    let client = makeClient(
      ScriptedConnector([.stream(stream)]), sleeper: ManualSleeper(), observations: observations)
    await start(client, observations)
    return (stream, client, observations)
  }

  /// A daemon that answers the providers list and the subscription, and
  /// searches with the given results.
  private func answeringDaemon(
    providers: [ProviderSummary] = [], results: [SearchResult] = []
  ) -> InMemoryByteStream {
    daemonStream { request in
      switch request {
      case .providersList(let requestId, _):
        return DaemonReplies.success(
          requestId, .providersList(providers: try! ProviderSummaryList(providers)))
      case .changesSubscribe(let requestId, _):
        return DaemonReplies.success(requestId, .changesSubscribe)
      case .thingsSearch(let requestId, _):
        return DaemonReplies.success(
          requestId, .thingsSearch(results: try! SearchResultList(results)))
      default:
        return nil
      }
    }
  }

  func testAnUnreachableDaemonIsShownWithTheReasonAndLookedForSlowly() async {
    let connector = ScriptedConnector([.failure("no such file"), .failure("no such file")])
    let sleeper = ManualSleeper()
    let observations = ClientObservations()
    let client = makeClient(connector, sleeper: sleeper, observations: observations)
    await start(client, observations)
    await until("the first retry waits") { sleeper.requestedDelays.count == 1 }
    XCTAssertEqual(observations.latestLinkState, .unreachable(explanation: "no such file"))
    sleeper.wakeAll()
    await until("the second retry waits") { sleeper.requestedDelays.count == 2 }
    XCTAssertEqual(sleeper.requestedDelays, [.seconds(30), .seconds(30)])
    await client.stop()
  }

  func testTheDelayStopsGrowingAtThirtySeconds() {
    XCTAssertEqual(
      ReconnectingDaemonClient.retryDelays,
      [.seconds(1), .seconds(2), .seconds(4), .seconds(8), .seconds(16), .seconds(30)])
  }

  func testOnceConnectedTheStateCarriesEachProvidersSessions() async {
    let providers = [
      SampleThings.provider(
        "macos-windows", name: "Windows",
        sessions: [.degraded(reason: .permissionMissing, detail: nil)])
    ]
    let connector = ScriptedConnector([.stream(answeringDaemon(providers: providers))])
    let sleeper = ManualSleeper()
    let observations = ClientObservations()
    let client = makeClient(connector, sleeper: sleeper, observations: observations)
    await start(client, observations)
    await eventually("connected") {
      observations.latestLinkState == .connected(providers: providers)
    }
    await client.stop()
  }

  func testTheProvidersAreReadAgainAtTheRefreshInterval() async {
    let first = [SampleThings.provider("macos-windows", name: "Windows", sessions: [.healthy])]
    let later = [
      SampleThings.provider(
        "macos-windows", name: "Windows",
        sessions: [.degraded(reason: .apiUnavailable, detail: nil)])
    ]
    let answers = ProviderAnswers([first, later])
    let stream = daemonStream { request in
      switch request {
      case .providersList(let requestId, _):
        return DaemonReplies.success(
          requestId, .providersList(providers: try! ProviderSummaryList(answers.next())))
      case .changesSubscribe(let requestId, _):
        return DaemonReplies.success(requestId, .changesSubscribe)
      default:
        return nil
      }
    }
    let sleeper = ManualSleeper()
    let observations = ClientObservations()
    let client = makeClient(
      ScriptedConnector([.stream(stream)]), sleeper: sleeper, observations: observations,
      providerRefreshInterval: .seconds(30))
    await start(client, observations)
    await eventually("connected") { observations.latestLinkState == .connected(providers: first) }
    // The refresh runs on its own task, which may reach its wait after the
    // connection is made.
    await eventually("the refresh waits") { sleeper.requestedDelays.count == 1 }
    XCTAssertEqual(sleeper.requestedDelays, [.seconds(30)])
    sleeper.wakeAll()
    await eventually("read again") { observations.latestLinkState == .connected(providers: later) }
    await client.stop()
  }

  func testSearchCarriesTheKindDeclarationsOfTheWelcome() async throws {
    let results = [SampleThings.result("a", title: "Alpha")]
    let connector = ScriptedConnector([.stream(answeringDaemon(results: results))])
    let observations = ClientObservations()
    let client = makeClient(connector, sleeper: ManualSleeper(), observations: observations)
    await start(client, observations)
    let answer = try await client.search(try Query("al")).get()
    XCTAssertEqual(answer.results, results)
    XCTAssertEqual(answer.kinds, DaemonReplies.kinds)
    await client.stop()
  }

  func testACallWhileUnreachableTriesOnceAtOnceAndReportsWhy() async throws {
    let connector = ScriptedConnector([.failure("refused"), .failure("still refused")])
    let sleeper = ManualSleeper()
    let observations = ClientObservations()
    let client = makeClient(connector, sleeper: sleeper, observations: observations)
    await start(client, observations)
    await eventually("waiting to retry") { sleeper.requestedDelays.count == 1 }
    let answer = await client.search(try Query("x"))
    XCTAssertEqual(answer.failure, .unreachable(explanation: "still refused"))
    XCTAssertEqual(connector.attemptsMade, 2)
    await client.stop()
  }

  func testAnEndedConnectionIsReportedAndReconnectedAndCounted() async {
    let first = answeringDaemon()
    let second = answeringDaemon()
    let connector = ScriptedConnector([.stream(first), .stream(second)])
    let sleeper = ManualSleeper()
    let observations = ClientObservations()
    let client = makeClient(connector, sleeper: sleeper, observations: observations)
    await start(client, observations)
    await eventually("connected") {
      if case .connected = observations.latestLinkState { return true }
      return false
    }
    first.endStream()
    await eventually("waiting to reconnect") {
      sleeper.requestedDelays.contains(.seconds(1))
    }
    XCTAssertTrue(
      observations.linkStates.contains(
        .unreachable(explanation: "the connection to the daemon ended")))
    sleeper.wakeAll()
    await eventually("reconnected") { connector.attemptsMade == 2 }
    await eventually("connected again") {
      if case .connected = observations.latestLinkState { return true }
      return false
    }
    let reconnections = await client.reconnections
    XCTAssertEqual(reconnections, 1)
    await client.stop()
  }

  func testEveryChangeEventTellsThePanelThingsChanged() async {
    let (stream, client, observations) = await startedOnOneAnsweringDaemon()
    await eventually("subscribed") {
      stream.linesSent.contains { line in
        if case .changesSubscribe? = DaemonReplies.decodedRequest(line) { return true }
        return false
      }
    }
    stream.feed(DaemonReplies.changeEvent(sequence: 1))
    stream.feed(DaemonReplies.changeEvent(sequence: 2))
    await eventually("both changes seen") { observations.thingsChangedCount == 2 }
    await client.stop()
  }

  func testStoppingClosesTheConnection() async {
    let (stream, client, observations) = await startedOnOneAnsweringDaemon()
    await eventually("connected") {
      if case .connected = observations.latestLinkState { return true }
      return false
    }
    await client.stop()
    XCTAssertGreaterThanOrEqual(stream.closeCount, 1)
  }

  // MARK: Review round 1

  private static func connected(_ observations: ClientObservations) -> Bool {
    if case .connected = observations.latestLinkState { return true }
    return false
  }

  func testOnlyAConnectionThatLastedStartsTheScheduleAgain() async {
    let streams = (0..<4).map { _ in answeringDaemon() }
    let connector = ScriptedConnector(streams.map { stream in .stream(stream) })
    let sleeper = ManualSleeper()
    let observations = ClientObservations()
    let clock = ManualClock()
    let client = makeClient(connector, sleeper: sleeper, observations: observations, clock: clock)
    await start(client, observations)
    for (index, stream) in streams.enumerated() {
      await until("connection \(index + 1) open") {
        connector.attemptsMade == index + 1 && Self.connected(observations)
      }
      if index == 2 {
        clock.advance(by: ReconnectingDaemonClient.lastingConnection)
      }
      stream.endStream()
      // The third lasted, so the fourth follows it at once.
      if index == 2 { continue }
      let waits = index < 2 ? index + 1 : index
      await until("retry \(waits) waits") { sleeper.requestedDelays.count == waits }
      // The last retry is left waiting: woken, it would find no daemon and
      // ask for a fourth delay, racing the assertion below.
      if index < streams.count - 1 {
        sleeper.wakeAll()
      }
    }
    XCTAssertEqual(sleeper.requestedDelays, [.seconds(1), .seconds(2), .seconds(1)])
    XCTAssertEqual(connector.attemptsMade, streams.count, "no attempt after the last retry")
    await client.stop()
  }

  func testAnOversizedLineEndsTheLinkWithItsOwnReason() async {
    let (stream, client, observations) = await startedOnOneAnsweringDaemon()
    await until("connected") { Self.connected(observations) }
    stream.feed(Data(repeating: UInt8(ascii: "a"), count: maximumMessageBytes + 2))
    await until("the link says why it ended") {
      observations.latestLinkState
        == .unreachable(explanation: SessionEndReason.lineTooLong.explanation)
    }
    // The state is published before the end is logged.
    await until("the end is logged") {
      observations.logLines.contains { line in line.event == "daemon_connection_ended" }
    }
    let ended = observations.logLines.first { line in line.event == "daemon_connection_ended" }
    XCTAssertEqual(ended?.fields["reason"], "line_too_long")
    XCTAssertTrue(
      observations.logLines.contains { line in
        line.event == "daemon_line_refused" && line.fields["category"] == "oversized"
      })
    await client.stop()
  }

  func testASocketPathRefusalIsLoggedApartFromAMissingDaemon() async {
    let observations = ClientObservations()
    let sleeper = ManualSleeper()
    let client = makeClient(PathRefusingConnector(), sleeper: sleeper, observations: observations)
    await start(client, observations)
    let refusal = PanelLogLine(
      event: "daemon_unreachable", fields: ["reason": "socket_path_refused"])
    await until("said once") { observations.logLines == [refusal] }
    XCTAssertEqual(
      observations.latestLinkState, .unreachable(explanation: "the socket path is too long"))
    // A call still says why.
    let answer = await client.search(try! Query("x"))
    XCTAssertEqual(
      answer.failure, .socketPathRefused(explanation: "the socket path is too long"))
    XCTAssertEqual(observations.logLines, [refusal, refusal])
    await client.stop()
  }
}

/// Answers to successive providers requests, the last repeated.
final class ProviderAnswers: @unchecked Sendable {
  private let lock = NSLock()
  private var remaining: [[ProviderSummary]]

  init(_ answers: [[ProviderSummary]]) {
    remaining = answers
  }

  func next() -> [ProviderSummary] {
    lock.withLock { remaining.count > 1 ? remaining.removeFirst() : remaining[0] }
  }
}

extension Result {
  var failure: Failure? {
    if case .failure(let error) = self { return error }
    return nil
  }
}

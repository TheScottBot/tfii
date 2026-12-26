// Independent tests (test-T9) of the panel's Swift daemon client, against a
// fake daemon listening on a real Unix domain socket in a temporary folder,
// written with POSIX calls so every byte and every write boundary is the
// test's own: partial lines, lines at and past the 4 MiB bound, invalid
// UTF-8, answers with unknown or late ids, a daemon closing mid call, and
// what is (and is not) at the socket's path. The reconnecting client's retry
// schedule, its stop, the subscription lag and the rule that nothing a
// provider sends is logged are driven through the shared in-memory doubles.

import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// One accepted connection, as the fake daemon's script sees it.
final class FakeDaemonPeer: @unchecked Sendable {
  private let descriptor: Int32
  private var pendingBytes = [UInt8]()

  init(descriptor: Int32) {
    self.descriptor = descriptor
    // A write after the panel has gone must fail, not raise SIGPIPE and end
    // the test runner.
    var enabled: Int32 = 1
    setsockopt(
      descriptor, SOL_SOCKET, SO_NOSIGPIPE, &enabled, socklen_t(MemoryLayout<Int32>.size))
  }

  /// The next line the panel sent, without its line feed, or nil at the end.
  func readLine() -> Data? {
    while true {
      if let lineFeed = pendingBytes.firstIndex(of: UInt8(ascii: "\n")) {
        let line = Data(pendingBytes[..<lineFeed])
        pendingBytes.removeSubrange(...lineFeed)
        return line
      }
      var chunk = [UInt8](repeating: 0, count: 65_536)
      let count = chunk.withUnsafeMutableBytes { chunkBytes in
        Foundation.read(descriptor, chunkBytes.baseAddress, chunkBytes.count)
      }
      guard count > 0 else { return nil }
      pendingBytes.append(contentsOf: chunk[..<count])
    }
  }

  /// The next request the panel sent, decoded, or nil at the end.
  func readRequest() -> Request? {
    guard let line = readLine() else { return nil }
    return DaemonReplies.decodedRequest(line)
  }

  /// Writes every byte, however many writes it takes.
  @discardableResult
  func write(_ bytes: Data) -> Bool {
    var offset = 0
    let allBytes = [UInt8](bytes)
    while offset < allBytes.count {
      let written = allBytes[offset...].withUnsafeBytes { remainingBytes in
        Foundation.write(descriptor, remainingBytes.baseAddress, remainingBytes.count)
      }
      guard written > 0 else { return false }
      offset += written
    }
    return true
  }

  func write(_ message: ProtocolMessage) {
    guard let line = try? encodeMessageLine(message) else {
      XCTFail("a fake daemon message did not encode")
      return
    }
    write(line)
  }

  /// Reads the hello and welcomes it, as the daemon does.
  func welcome() {
    guard case .hello(let requestId, _)? = readRequest() else {
      XCTFail("the first line was not a hello")
      return
    }
    write(DaemonReplies.welcome(to: requestId))
  }

  func close() {
    hangUp()
    Foundation.close(descriptor)
  }

  /// Ends the connection and leaves the descriptor to the script's thread.
  func hangUp() {
    shutdown(descriptor, SHUT_RDWR)
  }
}

/// A daemon on a real Unix socket: each accepted connection runs the
/// script on its own thread.
final class FakeUnixDaemon: @unchecked Sendable {
  let socketPath: String
  let folderPath: String
  private let listeningDescriptor: Int32
  private let lock = NSLock()
  private var peers: [FakeDaemonPeer] = []

  /// Fills a socket address for a path, or nil when the path does not fit.
  static func socketAddress(for path: String) -> sockaddr_un? {
    var address = sockaddr_un()
    let pathBytes = Array(path.utf8)
    guard pathBytes.count < MemoryLayout.size(ofValue: address.sun_path) else { return nil }
    address.sun_family = sa_family_t(AF_UNIX)
    address.sun_len = UInt8(MemoryLayout<sockaddr_un>.size)
    withUnsafeMutableBytes(of: &address.sun_path) { pathStorage in
      for (index, byte) in pathBytes.enumerated() {
        pathStorage[index] = byte
      }
      pathStorage[pathBytes.count] = 0
    }
    return address
  }

  /// A fresh short folder: the runner's own temporary folder can push a
  /// socket path past the 103 byte limit.
  static func makeShortFolder() throws -> String {
    var template = Array("/tmp/tfii-t9-XXXXXX".utf8CString)
    let made = template.withUnsafeMutableBufferPointer { templateBytes in
      mkdtemp(templateBytes.baseAddress)
    }
    guard made != nil else { throw POSIXError(.EIO) }
    let pathBytes = template.prefix { character in character != 0 }.map { character in
      UInt8(bitPattern: character)
    }
    return String(decoding: pathBytes, as: UTF8.self)
  }

  /// Listens in a fresh folder, or in one that is there. Like the daemon it
  /// makes its socket under another name and renames it once listening.
  init(folder: String? = nil, script: @escaping @Sendable (FakeDaemonPeer) -> Void) throws {
    folderPath = try folder ?? Self.makeShortFolder()
    socketPath = folderPath + "/d.sock"
    let madeAt = folderPath + "/d.new"
    listeningDescriptor = socket(AF_UNIX, SOCK_STREAM, 0)
    guard listeningDescriptor >= 0, var address = Self.socketAddress(for: madeAt) else {
      throw POSIXError(.EIO)
    }
    let bound = withUnsafePointer(to: &address) { addressPointer in
      addressPointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { genericAddress in
        bind(listeningDescriptor, genericAddress, socklen_t(MemoryLayout<sockaddr_un>.size))
      }
    }
    guard bound == 0, listen(listeningDescriptor, 8) == 0, rename(madeAt, socketPath) == 0
    else { throw POSIXError(.EADDRINUSE) }
    let listening = listeningDescriptor
    Thread.detachNewThread { [weak self] in
      while true {
        let accepted = accept(listening, nil, nil)
        guard accepted >= 0 else { return }
        let peer = FakeDaemonPeer(descriptor: accepted)
        self?.keep(peer)
        Thread.detachNewThread {
          script(peer)
        }
      }
    }
  }

  private func keep(_ peer: FakeDaemonPeer) {
    lock.withLock { peers.append(peer) }
  }

  /// Ends as a killed daemon does: its connections end and its socket stays,
  /// stale.
  func kill() {
    shutdown(listeningDescriptor, SHUT_RDWR)
    close(listeningDescriptor)
    for peer in lock.withLock({ peers }) {
      peer.hangUp()
    }
  }

  func stop() {
    kill()
    unlink(socketPath)
    rmdir(folderPath)
  }
}

final class IndependentDaemonClientTests: XCTestCase {
  private var daemons: [FakeUnixDaemon] = []

  override func tearDown() {
    for daemon in daemons {
      daemon.stop()
    }
    daemons = []
    super.tearDown()
  }

  private func listen(_ script: @escaping @Sendable (FakeDaemonPeer) -> Void) throws
    -> FakeUnixDaemon
  {
    let daemon = try FakeUnixDaemon(script: script)
    daemons.append(daemon)
    return daemon
  }

  /// Without a sleeper a call has the backstop's time, so one that times out
  /// fails its test, which expects another end.
  private func openSession(
    _ daemon: FakeUnixDaemon, sleeper: ManualSleeper? = nil,
    received: @escaping @Sendable () -> Void = {}
  ) async throws -> DaemonSession {
    let stream = try await UnixSocketConnector.patient(daemon.socketPath).connect()
    let telling = TellingStream(inner: stream, received: received)
    let clientName = try ClientName("independent tests")
    guard let sleeper else {
      return try await DaemonSession.open(
        over: telling, clientName: clientName, callTimeout: backstop)
    }
    return try await DaemonSession.open(
      over: telling, clientName: clientName,
      sleep: { duration in await sleeper.sleepAtMostTheBackstop(duration) })
  }

  /// Opens a session and makes its first call, which the daemon reads and
  /// never answers; lets the call timeout pass once it has read it.
  private func sessionAfterATimeout(
    _ daemon: FakeUnixDaemon, read: Counter,
    _ call: @Sendable (DaemonSession) async throws -> Void
  ) async throws -> (DaemonSession, ManualSleeper) {
    let sleeper = ManualSleeper()
    let session = try await openSession(daemon, sleeper: sleeper)
    let givingUp = closeAtTheBackstop(session)
    defer { givingUp.cancel() }
    async let timingOut: Void = {
      await until("the daemon has read the call") { read.value == 1 }
      await until("the call has its timeout") { sleeper.requestedDelays.count == 2 }
      // The hello's own, long answered, is woken too and does nothing.
      sleeper.wake(askedFor: DaemonContract.callTimeout)
    }()
    do {
      try await call(session)
      XCTFail("an unanswered call returned")
    } catch {
      XCTAssertEqual(error as? DaemonCallFailure, .timedOut)
    }
    await timingOut
    return (session, sleeper)
  }

  private static func searchAnswer(_ requestId: RequestId, titles: [String]) -> ProtocolMessage {
    DaemonReplies.success(
      requestId,
      .thingsSearch(
        results: try! SearchResultList(
          titles.enumerated().map { index, title in
            SampleThings.result("thing-\(index)", title: title)
          })))
  }

  /// A search answer padded with spaces after its opening brace to exactly
  /// `lineBytes`, not counting the line feed. Whitespace is allowed, since
  /// lines are compared as JSON values.
  private static func paddedSearchAnswer(_ requestId: RequestId, lineBytes: Int) -> Data {
    let encoded = try! encodeMessageLine(searchAnswer(requestId, titles: []))
    let withoutLineFeed = encoded.dropLast()
    let padding = Data(repeating: UInt8(ascii: " "), count: lineBytes - withoutLineFeed.count)
    var padded = Data(withoutLineFeed.prefix(1))
    padded.append(padding)
    padded.append(withoutLineFeed.dropFirst())
    padded.append(UInt8(ascii: "\n"))
    return padded
  }

  // MARK: Framing over the socket

  func testAWelcomeSplitAcrossManyWritesIsReassembled() async throws {
    let received = DispatchSemaphore(value: 0)
    let receipts = Counter()
    let daemon = try listen { peer in
      guard case .hello(let requestId, _)? = peer.readRequest(),
        let welcome = try? encodeMessageLine(DaemonReplies.welcome(to: requestId))
      else { return }
      // Byte by byte for the first part, then the rest in two halves, each
      // written once the panel has received the one before.
      let rest = welcome.dropFirst(24)
      let parts =
        welcome.prefix(24).map { byte in Data([byte]) }
        + [Data(rest.prefix(rest.count / 2)), Data(rest.dropFirst(rest.count / 2))]
      for part in parts {
        peer.write(part)
        guard received.wait(timeout: .now() + backstop.timeInterval) == .success else {
          XCTFail("a part was never received")
          peer.hangUp()
          return
        }
      }
      _ = peer.readLine()
    }
    let session = try await openSession(daemon) {
      _ = receipts.increment()
      received.signal()
    }
    XCTAssertEqual(session.welcome.kinds, DaemonReplies.kinds)
    XCTAssertEqual(receipts.value, 26, "receives")
    await session.close()
  }

  func testALineOfExactlyFourMebibytesIsReadOverTheSocket() async throws {
    let daemon = try listen { peer in
      peer.welcome()
      guard case .thingsSearch(let requestId, _)? = peer.readRequest() else { return }
      peer.write(Self.paddedSearchAnswer(requestId, lineBytes: maximumMessageBytes))
      _ = peer.readLine()
    }
    let session = try await openSession(daemon)
    let results = try await session.search(try Query("x"), limit: try SearchLimit(5))
    XCTAssertEqual(results, [])
    let counters = await session.counters
    XCTAssertEqual(counters.oversizedLines, 0)
    await session.close()
  }

  func testALineOneByteOverFourMebibytesEndsTheSessionAndTheCall() async throws {
    let daemon = try listen { peer in
      peer.welcome()
      guard case .thingsSearch(let requestId, _)? = peer.readRequest() else { return }
      peer.write(Self.paddedSearchAnswer(requestId, lineBytes: maximumMessageBytes + 1))
      _ = peer.readLine()
    }
    let session = try await openSession(daemon)
    do {
      _ = try await session.search(try Query("x"), limit: try SearchLimit(5))
      XCTFail("an oversized answer was accepted")
    } catch {
      XCTAssertEqual(error as? DaemonCallFailure, .connectionEnded)
    }
    let counters = await session.counters
    XCTAssertEqual(counters.oversizedLines, 1)
    let ended = await session.hasEnded
    XCTAssertTrue(ended)
  }

  /// Opens a session on a daemon that writes `noise` before the answer to
  /// the first search, and returns the titles the search got and the
  /// session's counters.
  private func searchAnsweredAfter(
    _ noise: @escaping @Sendable (FakeDaemonPeer) -> Void
  ) async throws -> (titles: [String], counters: DaemonSessionCounters) {
    let daemon = try listen { peer in
      peer.welcome()
      guard case .thingsSearch(let requestId, _)? = peer.readRequest() else { return }
      noise(peer)
      peer.write(Self.searchAnswer(requestId, titles: ["Real"]))
      _ = peer.readLine()
    }
    let session = try await openSession(daemon)
    let results = try await session.search(try Query("x"), limit: try SearchLimit(5))
    let counters = await session.counters
    await session.close()
    return (results.map(\.thing.details.title.value), counters)
  }

  func testInvalidUTF8IsCountedAndSkippedAndTheRealAnswerStillUsed() async throws {
    let outcome = try await searchAnsweredAfter { peer in
      peer.write(Data([0xFF, 0xFE, 0xC3, 0x28, UInt8(ascii: "\n")]))
      peer.write(Data("{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":\"\u{FFFD}\"}\n".utf8))
    }
    XCTAssertEqual(outcome.titles, ["Real"])
    XCTAssertEqual(outcome.counters.undecodableLines, 2)
  }

  func testAnAnswerWithAnUnknownIdIsCountedAndNeverUsed() async throws {
    let outcome = try await searchAnsweredAfter { peer in
      peer.write(Self.searchAnswer(try! RequestId(999), titles: ["Forged"]))
    }
    XCTAssertEqual(outcome.titles, ["Real"])
    XCTAssertEqual(outcome.counters.unexpectedResponses, 1)
  }

  func testALateAnswerToATimedOutCallNeverAnswersTheNextCall() async throws {
    let read = Counter()
    let daemon = try listen { peer in
      peer.welcome()
      guard case .thingsSearch(let firstId, _)? = peer.readRequest() else { return }
      _ = read.increment()
      // No answer until the second call arrives: then the first's answer,
      // out of order, and only then the second's.
      guard case .thingsSearch(let secondId, _)? = peer.readRequest() else { return }
      peer.write(Self.searchAnswer(firstId, titles: ["Stale"]))
      peer.write(Self.searchAnswer(secondId, titles: ["Fresh"]))
      _ = peer.readLine()
    }
    let (session, sleeper) = try await sessionAfterATimeout(daemon, read: read) { session in
      _ = try await session.search(try Query("first"), limit: try SearchLimit(5))
    }
    let results = try await session.search(try Query("second"), limit: try SearchLimit(5))
    XCTAssertEqual(results.map(\.thing.details.title.value), ["Fresh"])
    let counters = await session.counters
    XCTAssertEqual(counters.unexpectedResponses, 1)
    await session.close()
    sleeper.wakeAll()
  }

  func testTheDaemonClosingMidCallEndsTheCallAtOnce() async throws {
    let daemon = try listen { peer in
      peer.welcome()
      _ = peer.readRequest()
      peer.close()
    }
    let session = try await openSession(daemon)
    do {
      _ = try await session.focus(try ThingId("thing-1"))
      XCTFail("a closed connection answered")
    } catch {
      XCTAssertEqual(error as? DaemonCallFailure, .connectionEnded)
    }
    do {
      _ = try await session.search(try Query("x"), limit: try SearchLimit(5))
      XCTFail("a later call on an ended session was made")
    } catch {
      XCTAssertEqual(error as? DaemonCallFailure, .connectionEnded)
    }
  }

  func testAFocusWithNoAnswerTimesOutAtTheCallDeadlineAndTheSessionGoesOn() async throws {
    let read = Counter()
    let daemon = try listen { peer in
      peer.welcome()
      _ = peer.readRequest()
      _ = read.increment()
      guard case .thingsSearch(let requestId, _)? = peer.readRequest() else { return }
      peer.write(Self.searchAnswer(requestId, titles: ["After"]))
      _ = peer.readLine()
    }
    let (session, sleeper) = try await sessionAfterATimeout(daemon, read: read) { session in
      _ = try await session.focus(try ThingId("thing-1"))
    }
    XCTAssertEqual(
      sleeper.requestedDelays, [DaemonContract.callTimeout, DaemonContract.callTimeout],
      "the hello's and the focus's")
    let results = try await session.search(try Query("x"), limit: try SearchLimit(5))
    XCTAssertEqual(results.map(\.thing.details.title.value), ["After"])
    await session.close()
    sleeper.wakeAll()
  }

  func testTheCallDeadlineLeavesTheDaemonsFocusTimeoutAFullMargin() {
    XCTAssertEqual(DaemonContract.focusTimeout, .seconds(2))
    XCTAssertGreaterThanOrEqual(DaemonContract.callTimeout, DaemonContract.focusTimeout * 2)
  }

  // MARK: What is at the socket's path

  func testASocketPathPastTheLimitIsRefusedByNameAndNeverConnected() throws {
    let home = "/" + String(repeating: "h", count: 60)
    XCTAssertThrowsError(try DaemonSocketPath.forHomeDirectory(home)) { error in
      guard case .tooLong(let bytes) = error as? DaemonSocketPathRefusal else {
        return XCTFail("refused for another reason: \(error)")
      }
      XCTAssertGreaterThan(bytes, DaemonContract.maximumSocketPathBytes)
    }
  }

  /// Suggestion: the connector takes any path, and Network.framework traps
  /// (SIGTRAP) on a Unix path past `sun_path`, ending the whole app. Only
  /// DaemonSocketPath keeps such a path away today. The connect runs in a
  /// child test process, so the trap ends the child, not this runner.
  func testAConnectorGivenAnOverlongPathFailsWithAReasonRatherThanTrapping() async throws {
    let childVariable = "TFII_T9_OVERLONG_CHILD"
    let overlongPath = "/tmp/" + String(repeating: "p", count: 140) + ".sock"
    if ProcessInfo.processInfo.environment[childVariable] != nil {
      do {
        _ = try await UnixSocketConnector(socketPath: overlongPath).connect()
      } catch {
        return
      }
      return
    }
    let child = Process()
    child.executableURL = URL(fileURLWithPath: ProcessInfo.processInfo.arguments[0])
    child.arguments = [
      "-XCTest",
      "TfiiPanelModelTests.IndependentDaemonClientTests/"
        + "testAConnectorGivenAnOverlongPathFailsWithAReasonRatherThanTrapping",
      Bundle(for: Self.self).bundlePath,
    ]
    child.environment = ProcessInfo.processInfo.environment.merging([childVariable: "1"]) {
      _, childValue in childValue
    }
    child.standardOutput = FileHandle.nullDevice
    child.standardError = FileHandle.nullDevice
    child.terminationHandler = { _ in Happenings.tell() }
    try child.run()
    await until("the child has ended") { !child.isRunning }
    if child.isRunning { child.terminate() }
    child.waitUntilExit()
    XCTAssertEqual(
      child.terminationReason, .exit,
      "connecting to an overlong path ended the process with signal \(child.terminationStatus)")
  }

  func testARegularFileAtTheSocketPathIsUnreachable() async throws {
    let folder = try FakeUnixDaemon.makeShortFolder()
    let filePath = folder + "/d.sock"
    defer {
      unlink(filePath)
      rmdir(folder)
    }
    XCTAssertTrue(FileManager.default.createFile(atPath: filePath, contents: Data("x".utf8)))
    do {
      _ = try await UnixSocketConnector(socketPath: filePath).connect()
      XCTFail("connected to a regular file")
    } catch {
      XCTAssertFalse(error.explanation.isEmpty)
    }
  }

  // MARK: The reconnecting client

  static let timeStandingStill: @Sendable () -> ContinuousClock.Instant = {
    let start = ContinuousClock.now
    return { start }
  }()

  static func makeClient(
    _ connector: any DaemonConnector, sleeper: ManualSleeper, observations: ClientObservations,
    now: @escaping @Sendable () -> ContinuousClock.Instant = timeStandingStill
  ) -> ReconnectingDaemonClient {
    ReconnectingDaemonClient(
      connector: connector, clientName: try! ClientName("independent tests"),
      sleep: { delay in await sleeper.sleep(delay) },
      log: PanelLog { line in observations.record(line) },
      callTimeout: backstop, providerRefreshInterval: nil, now: now)
  }

  /// A client started on the connector, with its sleeper and observations.
  static func started(
    _ connector: any DaemonConnector, observations: ClientObservations = ClientObservations(),
    now: @escaping @Sendable () -> ContinuousClock.Instant = timeStandingStill
  ) async -> (
    client: ReconnectingDaemonClient, sleeper: ManualSleeper, observations: ClientObservations
  ) {
    let sleeper = ManualSleeper()
    let client = makeClient(connector, sleeper: sleeper, observations: observations, now: now)
    await client.start(
      onLinkStateChange: { state in observations.record(state) },
      onThingsChanged: { observations.recordThingsChanged() })
    return (client, sleeper, observations)
  }

  static func waitUntilConnected(_ observations: ClientObservations) async {
    await until("connected") {
      if case .connected = observations.latestLinkState { return true }
      return false
    }
  }

  /// How often the client has told of changes since it subscribed on
  /// `stream`, found by sending one change more and then ending the stream:
  /// the client tells of all it has to before it reads the change, and of the
  /// change before it shows the end, so nothing is still to come.
  static func timesToldBeforeOneMoreChange(
    _ stream: InMemoryByteStream, _ observations: ClientObservations
  ) async -> Int {
    await until("subscribed") { stream.isSubscribed }
    stream.feed(DaemonReplies.changeEvent(sequence: 1))
    stream.endStream()
    await until("the end is shown") {
      observations.latestLinkState
        == .unreachable(explanation: SessionEndReason.closedByDaemon.explanation)
    }
    return observations.thingsChangedCount - 1
  }

  private static func emptySearchReply(_ requestId: RequestId, _ query: Query) -> ProtocolMessage {
    DaemonReplies.success(requestId, .thingsSearch(results: try! SearchResultList([])))
  }

  /// A daemon double answering hello, the providers list, subscriptions,
  /// searches and focuses; `onSubscribe` is told the subscription's number.
  static func subscribingDaemon(
    providers: [ProviderSummary] = [],
    onSubscribe: @escaping @Sendable (Int, InMemoryByteStream) -> Void = { _, _ in },
    searchReply: @escaping @Sendable (RequestId, Query) -> ProtocolMessage = emptySearchReply,
    focusReply: (@Sendable (RequestId) -> ProtocolMessage)? = nil
  ) -> InMemoryByteStream {
    let subscriptions = Counter()
    let stream = InMemoryByteStream()
    stream.answerSentLine = { line, answeringStream in
      guard let request = DaemonReplies.decodedRequest(line) else { return }
      switch request {
      case .hello(let requestId, _):
        answeringStream.feed(DaemonReplies.welcome(to: requestId))
      case .providersList(let requestId, _):
        answeringStream.feed(
          DaemonReplies.success(
            requestId, .providersList(providers: try! ProviderSummaryList(providers))))
      case .changesSubscribe(let requestId, _):
        answeringStream.feed(DaemonReplies.success(requestId, .changesSubscribe))
        onSubscribe(subscriptions.increment(), answeringStream)
      case .thingsSearch(let requestId, let params):
        answeringStream.feed(searchReply(requestId, params.query))
      case .thingsFocus(let requestId, _):
        if let focusReply {
          answeringStream.feed(focusReply(requestId))
        }
      default:
        break
      }
    }
    return stream
  }

  func testAnAbsentDaemonIsLookedForEveryThirtySecondsAndNoScheduleGrows() async {
    let connector = ScriptedConnector(Array(repeating: .failure("refused"), count: 8))
    let (client, sleeper, observations) = await Self.started(connector)
    for attempt in 1...8 {
      await until("retry \(attempt) waits") { sleeper.requestedDelays.count == attempt }
      // The last retry is left waiting: woken, it would try a ninth time and
      // schedule a ninth delay, racing the assertions below.
      if attempt < 8 {
        sleeper.wakeAll()
      }
    }
    XCTAssertEqual(connector.attemptsMade, 8, "no attempt after the last retry")
    XCTAssertEqual(
      sleeper.requestedDelays,
      Array(repeating: .seconds(30), count: 8))
    // The clock has not reached the first slow look, so nothing is said.
    XCTAssertEqual(observations.logLines, [])
    await client.stop()
  }

  func testFailedAttemptsBeforeAConnectionDoNotLengthenTheWaitAfterIt() async {
    let working = Self.subscribingDaemon()
    let connector = ScriptedConnector([
      .failure("refused"), .failure("refused"), .stream(working), .failure("refused"),
    ])
    let (client, sleeper, observations) = await Self.started(connector)
    await until("first retry") { sleeper.requestedDelays.count == 1 }
    sleeper.wakeAll()
    await until("second retry") { sleeper.requestedDelays.count == 2 }
    sleeper.wakeAll()
    await Self.waitUntilConnected(observations)
    working.endStream()
    await until("retry after the end") { sleeper.requestedDelays.count == 3 }
    XCTAssertEqual(sleeper.requestedDelays, [.seconds(30), .seconds(30), .seconds(1)])
    await client.stop()
  }

  /// Suggestion: a daemon that welcomes and then drops every connection at
  /// once is retried every second without end, since a successful hello
  /// resets the schedule.
  func testADaemonThatDropsEveryConnectionAtOnceIsRetriedWithGrowingDelays() async {
    let streams = (0..<5).map { _ in Self.subscribingDaemon() }
    for stream in streams {
      let ending = stream
      let originalAnswer = stream.answerSentLine
      ending.answerSentLine = { line, answeringStream in
        originalAnswer(line, answeringStream)
        if case .changesSubscribe? = DaemonReplies.decodedRequest(line) {
          answeringStream.endStream()
        }
      }
    }
    let connector = ScriptedConnector(streams.map { stream in .stream(stream) })
    let (client, sleeper, _) = await Self.started(connector)
    for attempt in 1...4 {
      await until("retry \(attempt)") { sleeper.requestedDelays.count == attempt }
      sleeper.wakeAll()
    }
    XCTAssertNotEqual(
      sleeper.requestedDelays.prefix(4), [.seconds(1), .seconds(1), .seconds(1), .seconds(1)],
      "a flapping daemon is retried every second")
    await client.stop()
  }

  func testStoppingEndsTheRetriesForGood() async {
    let connector = ScriptedConnector(Array(repeating: .failure("refused"), count: 4))
    let released = Counter()
    let sleeper: ManualSleeper
    do {
      let marker = ReleaseMarker(released)
      let started = await Self.started(connector, now: { marker.time })
      sleeper = started.sleeper
      await until("waiting to retry") { sleeper.requestedDelays.count == 1 }
      await started.client.stop()
      sleeper.wakeAll()
    }
    await until("every task of the client has ended") { released.value == 1 }
    XCTAssertEqual(connector.attemptsMade, 1, "no attempt after stopping")
    XCTAssertEqual(sleeper.requestedDelays.count, 1, "no retry scheduled after stopping")
  }

  func testStoppingWhileAConnectionIsBeingMadeLeavesNothingOpen() async throws {
    let stream = Self.subscribingDaemon()
    let connector = GatedConnector(stream: stream)
    let (client, _, _) = await Self.started(connector)
    await until("connecting") { connector.isWaiting }
    await client.stop()
    connector.open()
    await until("the session opened after stop is closed") { stream.closeCount > 0 }
    let afterStop = await client.search(try Query("x"))
    XCTAssertNotNil(afterStop.failure, "a call after stop reconnects")
  }

  func testALagResubscribesAndTheResultsAreRefreshedAfterTheGap() async {
    let changesAtResubscription = Counter()
    let observations = ClientObservations()
    let stream = Self.subscribingDaemon { subscription, answeringStream in
      if subscription == 1 {
        // More events than the queue holds, in one chunk, so the reader
        // queues them all before the panel reads one.
        var burst = Data()
        for sequence in 1...(DaemonContract.eventQueueCapacity + 50) {
          burst.append(try! encodeMessageLine(DaemonReplies.changeEvent(sequence: sequence)))
        }
        answeringStream.feed(burst)
      } else {
        changesAtResubscription.set(observations.thingsChangedCount)
      }
    }
    let (client, _, _) = await Self.started(
      ScriptedConnector([.stream(stream)]), observations: observations)
    await until("the lag is said") {
      observations.logLines.contains { line in line.event == "subscription_lagged" }
    }
    await until("subscribed again") {
      stream.linesSent.filter { line in
        if case .changesSubscribe? = DaemonReplies.decodedRequest(line) { return true }
        return false
      }.count == 2
    }
    // Events were dropped, so what the panel shows may be stale: it must be
    // told to search again once the new subscription stands.
    await until("the panel is told to refresh after the gap") {
      observations.thingsChangedCount > changesAtResubscription.value
    }
    await client.stop()
  }

  func testAReconnectionTellsThePanelToRefresh() async {
    let first = Self.subscribingDaemon()
    let second = Self.subscribingDaemon()
    let connector = ScriptedConnector([.stream(first), .stream(second)])
    let (client, sleeper, observations) = await Self.started(connector)
    await Self.waitUntilConnected(observations)
    let before = observations.thingsChangedCount
    first.endStream()
    await until("waiting to reconnect") { sleeper.requestedDelays.count == 1 }
    sleeper.wakeAll()
    let told = await Self.timesToldBeforeOneMoreChange(second, observations)
    XCTAssertEqual(told, before + 1, "one refresh per reconnection")
    await client.stop()
  }

  func testUndecodableAndOversizedLinesAreSurfacedNotOnlyCounted() async {
    let stream = Self.subscribingDaemon { _, answeringStream in
      answeringStream.feed(Data([0xFF, 0xFE, UInt8(ascii: "\n")]))
      answeringStream.feedLine("{\"jsonrpc\":\"2.0\",\"method\":\"nonsense\"}")
    }
    let (client, _, observations) = await Self.started(ScriptedConnector([.stream(stream)]))
    await Self.waitUntilConnected(observations)
    // Datum 0.15: rejected input is counted and surfaced by reason category.
    await until("the refused lines reach the log by category") {
      observations.logLines.contains { line in
        line.fields.values.contains { value in value.contains("undecodable") }
          || line.event.contains("undecodable")
      }
    }
    await client.stop()
  }

  // MARK: Nothing from a provider is logged

  @MainActor
  func testNothingAProviderOrTheDaemonSendsReachesTheLog() async throws {
    let marker = "PRIVATEMARK"
    let providers = [
      SampleThings.provider(
        "macos-windows", name: "\(marker) provider",
        sessions: [.degraded(reason: .other, detail: try Detail("\(marker) degraded"))])
    ]
    let stream = Self.subscribingDaemon(
      providers: providers,
      searchReply: { requestId, query in
        if query.value.hasPrefix("refuse") {
          return DaemonReplies.refusal(
            of: requestId, reason: .invalidQuery, message: "\(marker) refusal")
        }
        return DaemonReplies.success(
          requestId,
          .thingsSearch(
            results: try! SearchResultList([
              SampleThings.result(
                "thing-1", title: "\(marker) title", context: "\(marker) context",
                application: "\(marker) app")
            ])))
      },
      focusReply: { requestId in
        DaemonReplies.success(
          requestId,
          .thingsFocus(
            outcome: .failed(reason: .other, detail: try! Detail("\(marker) focus detail"))))
      })
    let (client, _, observations) = await Self.started(ScriptedConnector([.stream(stream)]))
    let viewModel = PanelViewModel(
      client: client, log: PanelLog { line in observations.record(line) })
    await viewModel.summon(by: .link)
    await viewModel.queryChanged(to: "\(marker) query")
    XCTAssertEqual(viewModel.rows.count, 1)
    await viewModel.confirm()
    XCTAssertNotNil(viewModel.notice)
    await viewModel.queryChanged(to: "refuse \(marker)")
    XCTAssertNotNil(viewModel.notice)
    await client.stop()
    let logged = observations.logLines.map(\.json)
    XCTAssertFalse(logged.isEmpty)
    for line in logged {
      XCTAssertFalse(line.contains(marker), "logged provider or query text: \(line.count) bytes")
    }
  }
}

/// A count shared across threads.
final class Counter: @unchecked Sendable {
  private let lock = NSLock()
  private var current = 0

  var value: Int { lock.withLock { current } }

  func increment() -> Int {
    defer { Happenings.tell() }
    return lock.withLock {
      current += 1
      return current
    }
  }

  func set(_ newValue: Int) {
    lock.withLock { current = newValue }
    Happenings.tell()
  }
}

extension UnixSocketConnector {
  /// A connector for which only the backstop ends a connection that macOS
  /// says nothing of, so that a busy machine cannot fail a test.
  static func patient(_ socketPath: String) -> UnixSocketConnector {
    UnixSocketConnector(socketPath: socketPath) { _ in await sleepInRealTime(backstop) }
  }
}

extension Duration {
  /// In seconds, for the interfaces that take no `Duration`.
  var timeInterval: Double { self / .seconds(1) }
}

/// A stream that tells of each chunk as the session receives it.
private final class TellingStream: DaemonByteStream {
  private let inner: any DaemonByteStream
  private let received: @Sendable () -> Void

  init(inner: any DaemonByteStream, received: @escaping @Sendable () -> Void) {
    self.inner = inner
    self.received = received
  }

  func send(_ bytes: Data) async throws(TransportFailure) { try await inner.send(bytes) }

  func receive() async throws(TransportFailure) -> Data? {
    let chunk = try await inner.receive()
    if chunk != nil { received() }
    return chunk
  }

  func close() { inner.close() }
}

/// A connector whose one connection waits until the test opens it.
final class GatedConnector: DaemonConnector, @unchecked Sendable {
  private let lock = NSLock()
  private let stream: InMemoryByteStream
  private var waiter: CheckedContinuation<Void, Never>?
  private var opened = false

  init(stream: InMemoryByteStream) {
    self.stream = stream
  }

  var isWaiting: Bool { lock.withLock { waiter != nil } }

  func open() {
    let waiting: CheckedContinuation<Void, Never>? = lock.withLock {
      opened = true
      let current = waiter
      waiter = nil
      return current
    }
    waiting?.resume()
  }

  func connect() async throws(TransportFailure) -> any DaemonByteStream {
    await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
      let alreadyOpen: Bool = lock.withLock {
        if opened { return true }
        waiter = continuation
        return false
      }
      Happenings.tell()
      if alreadyOpen {
        continuation.resume()
      }
    }
    return stream
  }

  func watchForDaemon() async -> (any DaemonWatch)? { nil }
}

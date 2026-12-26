// The doubles every client and view model test shares (datum 0.7): an
// in-memory byte stream, a daemon double that answers it line by line, a
// connector that hands out its streams and its watches, a panel client
// double, and a sleeper the tests advance by hand.

import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// A byte stream whose far end is the test: what the session sends is
/// recorded and passed to `answerSentLine`, and what the test feeds is what
/// the session receives, in chunks exactly as fed.
final class InMemoryByteStream: DaemonByteStream, @unchecked Sendable {
  private let lock = NSLock()
  private var chunksToDeliver: [Data] = []
  private var receivers: [CheckedContinuation<Result<Data?, TransportFailure>, Never>] = []
  private var ended = false
  private var sentLines: [Data] = []
  private var pendingSentBytes = Data()
  private var closes = 0
  /// Called with every whole line the session sends, without its line feed.
  var answerSentLine: @Sendable (Data, InMemoryByteStream) -> Void = { _, _ in }

  var linesSent: [Data] {
    lock.withLock { sentLines }
  }

  var closeCount: Int { lock.withLock { closes } }

  /// Whether the session has sent a request, which has then been answered.
  func wasSent(where isWanted: (Request) -> Bool) -> Bool {
    linesSent.contains { line in DaemonReplies.decodedRequest(line).map(isWanted) ?? false }
  }

  var isSubscribed: Bool {
    wasSent { request in
      if case .changesSubscribe = request { return true }
      return false
    }
  }

  func send(_ bytes: Data) async throws(TransportFailure) {
    let isEnded = lock.withLock { ended }
    if isEnded {
      throw TransportFailure(explanation: "the in-memory stream has ended")
    }
    var completedLines: [Data] = []
    lock.withLock {
      pendingSentBytes.append(bytes)
      while let lineFeed = pendingSentBytes.firstIndex(of: UInt8(ascii: "\n")) {
        let line = pendingSentBytes[pendingSentBytes.startIndex..<lineFeed]
        completedLines.append(Data(line))
        pendingSentBytes.removeSubrange(pendingSentBytes.startIndex...lineFeed)
      }
    }
    // A line is recorded only once answered, so a test that sees a request
    // in `linesSent` and then feeds more knows the answer is ahead of it.
    for line in completedLines {
      answerSentLine(line, self)
      lock.withLock { sentLines.append(line) }
      Happenings.tell()
    }
  }

  func receive() async throws(TransportFailure) -> Data? {
    let outcome = await withCheckedContinuation {
      (continuation: CheckedContinuation<Result<Data?, TransportFailure>, Never>) in
      let immediate: Result<Data?, TransportFailure>? = lock.withLock {
        if !chunksToDeliver.isEmpty {
          return .success(chunksToDeliver.removeFirst())
        }
        if ended {
          return .success(nil)
        }
        receivers.append(continuation)
        return nil
      }
      if let immediate {
        continuation.resume(returning: immediate)
      }
    }
    return try outcome.get()
  }

  func close() {
    lock.withLock { closes += 1 }
    endStream()
    Happenings.tell()
  }

  /// Delivers bytes to the session as one chunk.
  func feed(_ chunk: Data) {
    let waiting: CheckedContinuation<Result<Data?, TransportFailure>, Never>? = lock.withLock {
      if receivers.isEmpty {
        chunksToDeliver.append(chunk)
        return nil
      }
      return receivers.removeFirst()
    }
    waiting?.resume(returning: .success(chunk))
  }

  func feedLine(_ line: String) {
    feed(Data((line + "\n").utf8))
  }

  func feed(_ message: ProtocolMessage) {
    do {
      feed(try encodeMessageLine(message))
    } catch {
      XCTFail("a test message did not encode: \(error)")
    }
  }

  /// Ends the stream: every receive after the delivered chunks returns nil.
  func endStream() {
    let waiting: [CheckedContinuation<Result<Data?, TransportFailure>, Never>] = lock.withLock {
      ended = true
      let all = receivers
      receivers.removeAll()
      return all
    }
    for receiver in waiting {
      receiver.resume(returning: .success(nil))
    }
  }
}

/// Builds the daemon's side of a conversation from decoded requests.
enum DaemonReplies {
  static let kinds: [KindDeclaration] = [
    KindDeclaration(
      kind: try! Kind("window"), continuity: .session, displayName: try! DisplayName("Window")),
    KindDeclaration(kind: try! Kind("tab"), continuity: .session),
  ]

  static func welcome(to requestId: RequestId) -> ProtocolMessage {
    .response(
      .success(
        id: requestId,
        result: .hello(
          protocol: protocolVersion, session: .consumer,
          operations: try! MethodNameList([try! MethodName("things.search")]),
          filterFields: try! FilterFieldList([]),
          kinds: try! KindDeclarationList(kinds))))
  }

  static func refusal(of requestId: RequestId, reason: RefusalReason, message: String)
    -> ProtocolMessage
  {
    .response(
      .failure(
        id: NullableRequestId(requestId),
        error: ErrorObject(
          code: try! ErrorCode(-32_000), message: try! Detail(message),
          data: ErrorData(reason: reason))))
  }

  static func success(_ requestId: RequestId, _ result: ResultBody) -> ProtocolMessage {
    .response(.success(id: requestId, result: result))
  }

  static func changeEvent(sequence: Int) -> ProtocolMessage {
    .notification(
      .changesEvent(
        params: ChangesEventParams(
          sequence: try! TfiiProtocol.Sequence(sequence), change: .removed(id: try! ThingId("gone"))
        )))
  }

  static func decodedRequest(_ line: Data) -> Request? {
    guard case .request(let request)? = try? decodeMessageLine(line) else { return nil }
    return request
  }
}

/// Sample Things for the view model and client tests.
enum SampleThings {
  static func thing(
    _ identifier: String, title: String, kind: String = "window",
    application: String = "Terminal", focusable: Focusability = .focusable,
    position: Int? = nil
  ) -> Thing {
    Thing(
      id: try! ThingId(identifier), provider: try! ProviderId("macos-windows"),
      details: ThingDetails(
        title: try! Title(title), kind: try! Kind(kind),
        application: Application(
          bundleIdentifier: try! BundleIdentifier("com.apple.Terminal"),
          displayName: try! DisplayName(application)),
        focusable: focusable, position: position.map { place in try! Position(place) }))
  }

  static func result(
    _ identifier: String, title: String, context: String = "", kind: String = "window",
    application: String = "Terminal", focusable: Focusability = .focusable,
    position: Int? = nil
  ) -> SearchResult {
    SearchResult(
      thing: thing(
        identifier, title: title, kind: kind, application: application, focusable: focusable,
        position: position),
      context: try! ContextLine(context))
  }

  static func provider(
    _ identifier: String, name: String, sessions: [ProviderStatus]
  ) -> ProviderSummary {
    ProviderSummary(
      providerId: try! ProviderId(identifier), displayName: try! DisplayName(name),
      sessions: try! SessionSummaryList(
        sessions.enumerated().map { index, status in
          SessionSummary(instanceLabel: try! InstanceLabel("instance \(index + 1)"), status: status)
        }))
  }
}

/// A sleeper the test releases by hand, recording each requested delay.
final class ManualSleeper: @unchecked Sendable {
  private let lock = NSLock()
  private var waiting: [(delay: Duration, sleeper: CheckedContinuation<Void, Never>)] = []
  private var requested: [Duration] = []

  var requestedDelays: [Duration] {
    lock.withLock { requested }
  }

  var sleeperCount: Int {
    lock.withLock { waiting.count }
  }

  func sleep(_ delay: Duration) async {
    await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
      lock.withLock {
        requested.append(delay)
        waiting.append((delay, continuation))
      }
      Happenings.tell()
    }
  }

  /// As `sleep`, for a call's timeout, which ends a test whose call is never
  /// answered even when the test never wakes it.
  func sleepAtMostTheBackstop(_ delay: Duration) async {
    let givingUp = Task {
      try await Task.sleep(for: backstop)
      wake(askedFor: delay)
    }
    await sleep(delay)
    givingUp.cancel()
  }

  /// Wakes every sleeper.
  func wakeAll() {
    wake { _ in true }
  }

  /// Wakes the sleepers that asked for this delay.
  func wake(askedFor delay: Duration) {
    wake { asked in asked == delay }
  }

  private func wake(where isWoken: (Duration) -> Bool) {
    let woken = lock.withLock {
      let chosen = waiting.filter { isWoken($0.delay) }
      waiting.removeAll { isWoken($0.delay) }
      return chosen
    }
    for (_, sleeper) in woken {
      sleeper.resume()
    }
  }
}

/// A watch the test tells of changes.
final class ManualDaemonWatch: DaemonWatch, @unchecked Sendable {
  private let lock = NSLock()
  private var cancelled = false
  private let (changes, toldOfChange) = AsyncStream.makeStream(
    of: Void.self, bufferingPolicy: .bufferingNewest(1))

  var isOpen: Bool { lock.withLock { !cancelled } }

  func tellOfChange() { toldOfChange.yield() }

  func changed() async -> Bool {
    for await _ in changes { return true }
    return false
  }

  func cancel() async {
    lock.withLock { cancelled = true }
    toldOfChange.finish()
    Happenings.tell()
  }
}

/// Hands out in-memory streams, or fails, in the order the test scripts.
final class ScriptedConnector: DaemonConnector, @unchecked Sendable {
  enum Attempt {
    case stream(InMemoryByteStream)
    case failure(String)
    case refusedPath(String)
  }

  private let lock = NSLock()
  private var attempts: [Attempt]
  private var made = 0
  private var watches: [ManualDaemonWatch] = []
  private var ordered: [String] = []
  /// Called as each attempt is made, with its number, before it settles.
  private let duringAttempt: @Sendable (Int, ScriptedConnector) async -> Void

  init(
    _ attempts: [Attempt],
    duringAttempt: @escaping @Sendable (Int, ScriptedConnector) async -> Void = { _, _ in }
  ) {
    self.attempts = attempts
    self.duringAttempt = duringAttempt
  }

  /// Each watch started and attempt made, in order.
  var steps: [String] { lock.withLock { ordered } }

  var openWatches: Int {
    lock.withLock { watches.filter(\.isOpen).count }
  }

  /// Something changed where the daemon listens.
  func tellOfChange() {
    lock.withLock { watches.last }?.tellOfChange()
  }

  func watchForDaemon() async -> (any DaemonWatch)? {
    let watch = ManualDaemonWatch()
    lock.withLock {
      watches.append(watch)
    }
    note("watch")
    return watch
  }

  /// Adds a step of the test's own.
  func note(_ step: String) {
    lock.withLock { ordered.append(step) }
    Happenings.tell()
  }

  var attemptsMade: Int {
    lock.withLock { made }
  }

  func connect() async throws(TransportFailure) -> any DaemonByteStream {
    let (number, next): (Int, Attempt?) = lock.withLock {
      made += 1
      ordered.append("attempt")
      return (made, attempts.isEmpty ? nil : attempts.removeFirst())
    }
    Happenings.tell()
    await duringAttempt(number, self)
    switch next {
    case .stream(let stream):
      return stream
    case .failure(let explanation):
      throw TransportFailure(explanation: explanation)
    case .refusedPath(let explanation):
      throw TransportFailure(explanation: explanation, reason: .socketPathRefused)
    case nil:
      throw TransportFailure(explanation: "no daemon is listening")
    }
  }
}

/// A daemon double: an in-memory stream that welcomes the hello and answers
/// every other request with the test's reply.
func daemonStream(
  answering reply: @escaping @Sendable (Request) -> ProtocolMessage?
) -> InMemoryByteStream {
  let stream = InMemoryByteStream()
  stream.answerSentLine = { line, answeringStream in
    guard let request = DaemonReplies.decodedRequest(line) else { return }
    if case .hello(let requestId, _) = request {
      answeringStream.feed(DaemonReplies.welcome(to: requestId))
      return
    }
    if let message = reply(request) {
      answeringStream.feed(message)
    }
  }
  return stream
}

/// What stands behind a wait, only to end a test that would otherwise never
/// end and say what never came. It is never how a test passes.
let backstop = Duration.seconds(30)

/// Told by every double each time something has happened to it.
enum Happenings {
  private static let lock = NSLock()
  private nonisolated(unsafe) static var listeners: [UUID: AsyncStream<Void>.Continuation] = [:]

  static func tell() {
    for listener in lock.withLock({ Array(listeners.values) }) { listener.yield() }
  }

  fileprivate static func listen(_ listener: AsyncStream<Void>.Continuation?, as id: UUID) {
    lock.withLock { listeners[id] = listener }
  }
}

/// Waits until a condition on the doubles holds, looking again only when one
/// of them says that something happened.
func until(
  _ description: String, file: StaticString = #filePath, line: UInt = #line,
  _ condition: @escaping @Sendable () -> Bool
) async {
  let id = UUID()
  let (happened, listener) = AsyncStream.makeStream(
    of: Void.self, bufferingPolicy: .bufferingNewest(1))
  Happenings.listen(listener, as: id)
  let givingUp = Task {
    try await Task.sleep(for: backstop)
    listener.finish()
  }
  defer {
    givingUp.cancel()
    Happenings.listen(nil, as: id)
  }
  if condition() { return }
  for await _ in happened where condition() { return }
  XCTFail("never became true: \(description)", file: file, line: line)
}

/// Closes the session at the backstop, for a test of a timeout that never
/// comes: the call then fails for another reason, and the test ends.
func closeAtTheBackstop(_ session: DaemonSession) -> Task<Void, any Error> {
  Task {
    try await Task.sleep(for: backstop)
    await session.close()
  }
}

/// Counts its own release, which comes once everything given it has ended:
/// as a client's clock, which stands still, it shows that no task of the
/// client is left.
final class ReleaseMarker: Sendable {
  let time = ContinuousClock.now
  private let released: Counter

  init(_ released: Counter) {
    self.released = released
  }

  deinit {
    _ = released.increment()
  }
}

/// Holds whoever reaches it until the test opens it.
final class Gate: @unchecked Sendable {
  private let lock = NSLock()
  private var opened = false
  private var reached = false
  private var held: [CheckedContinuation<Void, Never>] = []

  var isReached: Bool { lock.withLock { reached } }

  func pass() async {
    await withCheckedContinuation { (continuation: CheckedContinuation<Void, Never>) in
      let goesOn = lock.withLock {
        reached = true
        if !opened { held.append(continuation) }
        return opened
      }
      if goesOn { continuation.resume() }
      Happenings.tell()
    }
  }

  func open() {
    let released = lock.withLock {
      opened = true
      defer { held = [] }
      return held
    }
    for continuation in released { continuation.resume() }
  }
}

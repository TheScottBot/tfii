// The doubles every client and view model test shares (datum 0.7): an
// in-memory byte stream, a daemon double that answers it line by line, a
// connector that hands out its streams, a panel client double, and a sleeper
// the tests advance by hand.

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
  private(set) var closeCount = 0
  /// Called with every whole line the session sends, without its line feed.
  var answerSentLine: @Sendable (Data, InMemoryByteStream) -> Void = { _, _ in }

  var linesSent: [Data] {
    lock.withLock { sentLines }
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
    lock.withLock { closeCount += 1 }
    endStream()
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
  private var waiting: [CheckedContinuation<Void, Never>] = []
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
        waiting.append(continuation)
      }
    }
  }

  /// Wakes every sleeper.
  func wakeAll() {
    let woken: [CheckedContinuation<Void, Never>] = lock.withLock {
      let all = waiting
      waiting.removeAll()
      return all
    }
    for sleeper in woken {
      sleeper.resume()
    }
  }
}

/// Hands out in-memory streams, or fails, in the order the test scripts.
final class ScriptedConnector: DaemonConnector, @unchecked Sendable {
  enum Attempt {
    case stream(InMemoryByteStream)
    case failure(String)
  }

  private let lock = NSLock()
  private var attempts: [Attempt]
  private var made = 0

  init(_ attempts: [Attempt]) {
    self.attempts = attempts
  }

  var attemptsMade: Int {
    lock.withLock { made }
  }

  func connect() async throws(TransportFailure) -> any DaemonByteStream {
    let next: Attempt? = lock.withLock {
      made += 1
      return attempts.isEmpty ? nil : attempts.removeFirst()
    }
    switch next {
    case .stream(let stream):
      return stream
    case .failure(let explanation):
      throw TransportFailure(explanation: explanation)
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

/// Waits until a condition holds, polling, so an asynchronous effect can be
/// awaited without a fixed sleep; fails the test after two seconds.
func eventually(
  _ description: String, file: StaticString = #filePath, line: UInt = #line,
  _ condition: @escaping @Sendable () async -> Bool
) async {
  let deadline = ContinuousClock.now + .seconds(2)
  while ContinuousClock.now < deadline {
    if await condition() {
      return
    }
    try? await Task.sleep(for: .milliseconds(5))
  }
  XCTFail("never became true: \(description)", file: file, line: line)
}

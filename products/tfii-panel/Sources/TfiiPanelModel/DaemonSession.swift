// One consumer session with the daemon (section 11): hello, the consumer
// calls the panel makes, and the change feed. The Swift counterpart of
// tfii-client's ConsumerClient, keeping its rules: one call at a time, every
// read bounded, every line decoded strictly, every answer matched to its
// request, change events held in a bounded queue and never replayed across a
// gap (datum 0.17 item 10).

import Foundation
import TfiiProtocol

/// Why a call produced no result.
public enum DaemonCallFailure: Error, Equatable, Sendable {
  /// No connection could be made, or none is open.
  case unreachable(explanation: String)
  /// The daemon answered with an error; a refusal carries its reason.
  case refused(reason: RefusalReason?, code: Int, message: String)
  /// No answer within the call timeout.
  case timedOut
  case connectionEnded
  /// An answer for a different method from the one called.
  case unexpectedResult
  /// The daemon granted a session for the provider role.
  case wrongGrant
  /// Every request id the protocol allows has been used on this connection.
  case requestIdsExhausted
  /// The request could not be encoded within the message bound.
  case requestUnencodable
  /// The socket path was refused before connecting: a setup fault, logged
  /// apart from a daemon that is not there.
  case socketPathRefused(explanation: String)
  /// The socket is another user's, who may be answering in the daemon's
  /// place.
  case serverUserMismatch(explanation: String)

  /// Words fit to show the person; the daemon's own message only where it
  /// sent one.
  public var explanation: String {
    switch self {
    case .unreachable(let explanation): explanation
    case .refused(_, _, let message):
      "tfiid refused the request: \(ProviderText.displayable(message))"
    case .timedOut: "the daemon did not answer in time"
    case .connectionEnded: "the connection to the daemon ended"
    case .unexpectedResult: "the daemon answered a different request"
    case .wrongGrant: "the daemon granted the provider role instead of the consumer role"
    case .requestIdsExhausted: "this connection has used every request id"
    case .requestUnencodable: "the request was too large to send"
    case .socketPathRefused(let explanation): explanation
    case .serverUserMismatch(let explanation): explanation
    }
  }

  /// A category to count and log, never holding text from the daemon.
  public var category: String {
    switch self {
    case .unreachable: "unreachable"
    case .refused(let reason, _, _): "refused_\(reason?.rawValue ?? "without_reason")"
    case .timedOut: "timed_out"
    case .connectionEnded: "connection_ended"
    case .unexpectedResult: "unexpected_result"
    case .wrongGrant: "wrong_grant"
    case .requestIdsExhausted: "request_ids_exhausted"
    case .requestUnencodable: "request_unencodable"
    case .socketPathRefused: "socket_path_refused"
    case .serverUserMismatch: "server_user_mismatch"
    }
  }
}

/// Why a session ended, for the link state and the log.
public enum SessionEndReason: Sendable, Equatable {
  /// The panel closed it.
  case closedByPanel
  /// The daemon closed the stream.
  case closedByDaemon
  /// Reading or writing the stream failed.
  case transportFailed
  /// The daemon sent a line past the protocol's bound, so the stream could
  /// no longer be read in step and was closed.
  case lineTooLong

  public var explanation: String {
    switch self {
    case .closedByPanel: "the panel closed the connection"
    case .closedByDaemon: DaemonCallFailure.connectionEnded.explanation
    case .transportFailed: "the connection to the daemon failed"
    case .lineTooLong:
      "the daemon sent a message longer than \(maximumMessageBytes) bytes, so the connection was closed"
    }
  }

  /// A category to count and log.
  public var category: String {
    switch self {
    case .closedByPanel: "closed_by_panel"
    case .closedByDaemon: DaemonCallFailure.connectionEnded.category
    case .transportFailed: "transport_failed"
    case .lineTooLong: "line_too_long"
    }
  }
}

/// A line the session read and set aside, by category: logged with its
/// size, never its text (datum 0.15).
enum RefusedLine: String {
  case undecodable
  case oversized
  case unexpectedResponse = "unexpected_response"
  case unexpectedMessage = "unexpected_message"
}

/// Why no change event was read.
public enum SubscriptionFailure: Error, Equatable, Sendable {
  /// Events arrived faster than they were read and some were dropped:
  /// subscribe again to start from a fresh snapshot.
  case lagged
  case ended
}

/// What the daemon said in its hello result that the panel uses.
public struct DaemonWelcome: Equatable, Sendable {
  public let protocolVersion: ProtocolVersion
  public let kinds: [KindDeclaration]
}

/// What the session set aside, so nothing it drops is silent (datum 0.15).
public struct DaemonSessionCounters: Equatable, Sendable {
  public var undecodableLines = 0
  public var oversizedLines = 0
  public var unexpectedResponses = 0
  public var unexpectedMessages = 0
  public var droppedEvents = 0
  public var supersededEvents = 0
}

/// A consumer session. Made only by `open`, which says hello first.
public final class DaemonSession: Sendable {
  public let welcome: DaemonWelcome
  private let core: DaemonSessionCore

  private init(core: DaemonSessionCore, welcome: DaemonWelcome) {
    self.core = core
    self.welcome = welcome
  }

  /// Says hello as a consumer over a connected stream. The stream is closed
  /// on every failure, so nothing is left open.
  public static func open(
    over stream: any DaemonByteStream, clientName: ClientName,
    callTimeout: Duration = DaemonContract.callTimeout,
    eventCapacity: Int = DaemonContract.eventQueueCapacity,
    sleep: @escaping PanelSleep = sleepInRealTime, log: PanelLog = .standardError
  ) async throws(DaemonCallFailure) -> DaemonSession {
    let core = DaemonSessionCore(
      stream: stream, callTimeout: callTimeout, eventCapacity: eventCapacity, sleep: sleep,
      log: log)
    await core.startReading()
    let answer = await core.call { requestId in
      .hello(id: requestId, params: .consumer(protocol: protocolVersion, clientName: clientName))
    }
    switch answer {
    case .success(.hello(let version, let grant, _, _, let kinds)):
      guard case .consumer = grant else {
        await core.end(because: .closedByPanel)
        throw .wrongGrant
      }
      return DaemonSession(
        core: core, welcome: DaemonWelcome(protocolVersion: version, kinds: kinds.elements))
    case .success:
      await core.end(because: .closedByPanel)
      throw .unexpectedResult
    case .failure(let failure):
      await core.end(because: .closedByPanel)
      throw failure
    }
  }

  /// Searches with the person's raw text; the daemon owns the grammar.
  public func search(_ query: Query, limit: SearchLimit) async throws(DaemonCallFailure)
    -> [SearchResult]
  {
    let answer = await core.call { requestId in
      .thingsSearch(id: requestId, params: ThingsSearchParams(query: query, limit: limit))
    }
    guard case .thingsSearch(let results) = try answer.get() else { throw .unexpectedResult }
    return results.elements
  }

  /// Focuses a Thing; the outcome is the provider's own (WR11).
  public func focus(_ thingId: ThingId) async throws(DaemonCallFailure) -> FocusOutcome {
    let answer = await core.call { requestId in
      .thingsFocus(id: requestId, params: ThingsFocusParams(id: thingId))
    }
    guard case .thingsFocus(let outcome) = try answer.get() else { throw .unexpectedResult }
    return outcome
  }

  /// Every enabled provider id, including those with no session, whose
  /// session list is then empty.
  public func providers() async throws(DaemonCallFailure) -> [ProviderSummary] {
    let answer = await core.call { requestId in .providersList(id: requestId, params: EmptyParams())
    }
    guard case .providersList(let providers) = try answer.get() else { throw .unexpectedResult }
    return providers.elements
  }

  /// Subscribes to the change feed, unfiltered: the panel searches rather
  /// than filtering its feed. Every event of an earlier subscription,
  /// queued or still in flight until this answer, is discarded and counted,
  /// so the first event read afterwards is the new subscription's. If the
  /// subscription fails, the next read reports a lag.
  public func subscribe() async throws(DaemonCallFailure) {
    let answer = await core.call { requestId in
      .changesSubscribe(id: requestId, params: ChangesSubscribeParams())
    }
    switch answer {
    case .success(.changesSubscribe):
      return
    case .success:
      await core.markLagged()
      throw .unexpectedResult
    case .failure(let failure):
      await core.markLagged()
      throw failure
    }
  }

  public func nextEvent() async throws(SubscriptionFailure) -> ChangesEventParams {
    try await core.nextEvent().get()
  }

  /// Says goodbye and closes the stream.
  public func close() async {
    await core.sayGoodbyeAndEnd()
  }

  public var counters: DaemonSessionCounters {
    get async { await core.counters }
  }

  public var hasEnded: Bool {
    get async { await core.ended }
  }

  /// Why the session ended, or nil while it is open.
  public var endReason: SessionEndReason? {
    get async { await core.endReason }
  }
}

/// The session's state, behind one actor so the reader, the calls and the
/// event reader never race.
actor DaemonSessionCore {
  private let stream: any DaemonByteStream
  private let callTimeout: Duration
  private let eventCapacity: Int
  private let sleep: PanelSleep
  private let log: PanelLog

  private(set) var ended = false
  private(set) var endReason: SessionEndReason?
  private(set) var counters = DaemonSessionCounters()

  // One call at a time, as tfii-client makes them, so an error answer with a
  // null id, which answers the line the daemon could not read, can only
  // answer the call in flight.
  private var callInFlight = false
  private var callsWaitingTheirTurn: [CheckedContinuation<Void, Never>] = []
  private var lastRequestId = 0
  private var awaitedRequestId: Int?
  private var answerBeforeItWasAwaited: Result<ResultBody, DaemonCallFailure>?
  private var waitingCall: CheckedContinuation<Result<ResultBody, DaemonCallFailure>, Never>?
  private var callTimer: Task<Void, Never>?

  // From a new subscription's request until its answer, every event belongs
  // to the old subscription and is discarded.
  private var discardingEvents = false
  private var queuedEvents: [ChangesEventParams] = []
  private var lagged = false
  private var waitingEventReader:
    CheckedContinuation<Result<ChangesEventParams, SubscriptionFailure>, Never>?
  private var readerTask: Task<Void, Never>?

  init(
    stream: any DaemonByteStream, callTimeout: Duration, eventCapacity: Int,
    sleep: @escaping PanelSleep, log: PanelLog
  ) {
    self.stream = stream
    self.callTimeout = callTimeout
    self.eventCapacity = eventCapacity
    self.sleep = sleep
    self.log = log
  }

  func startReading() {
    readerTask = Task { await self.readUntilEnd() }
  }

  // MARK: Calls

  func call(_ buildRequest: (RequestId) -> Request) async -> Result<ResultBody, DaemonCallFailure> {
    await takeTurn()
    defer { releaseTurn() }
    guard !ended else { return .failure(.connectionEnded) }
    guard let requestId = try? RequestId(lastRequestId + 1) else {
      return .failure(.requestIdsExhausted)
    }
    lastRequestId = requestId.value
    let request = buildRequest(requestId)
    let line: Data
    do {
      line = try encodeMessageLine(.request(request))
    } catch {
      return .failure(.requestUnencodable)
    }
    if case .changesSubscribe = request {
      beginNewSubscription()
    }
    // The answer may arrive while the line is still being sent, so the call
    // is awaited, and its timer running, before the send.
    awaitedRequestId = requestId.value
    answerBeforeItWasAwaited = nil
    // Only time can say that an answer is not coming.
    let timeout = callTimeout
    let sleep = self.sleep
    callTimer = Task {
      await sleep(timeout)
      guard !Task.isCancelled else { return }
      self.expireCall(requestId.value)
    }
    do {
      try await stream.send(line)
    } catch {
      end(because: .transportFailed)
    }
    if let early = answerBeforeItWasAwaited {
      answerBeforeItWasAwaited = nil
      return early
    }
    return await withCheckedContinuation { continuation in
      waitingCall = continuation
    }
  }

  private func takeTurn() async {
    guard callInFlight else {
      callInFlight = true
      return
    }
    await withCheckedContinuation { continuation in
      callsWaitingTheirTurn.append(continuation)
    }
  }

  private func releaseTurn() {
    if callsWaitingTheirTurn.isEmpty {
      callInFlight = false
    } else {
      callsWaitingTheirTurn.removeFirst().resume()
    }
  }

  private func expireCall(_ requestId: Int) {
    guard awaitedRequestId == requestId else { return }
    deliver(.failure(.timedOut))
  }

  private func deliver(_ answer: Result<ResultBody, DaemonCallFailure>) {
    awaitedRequestId = nil
    callTimer?.cancel()
    callTimer = nil
    if let waitingCall {
      self.waitingCall = nil
      waitingCall.resume(returning: answer)
    } else {
      answerBeforeItWasAwaited = answer
    }
  }

  // MARK: Reading

  private func readUntilEnd() async {
    var framer = ProtocolLineFramer()
    while !ended {
      let chunk: Data?
      do {
        chunk = try await stream.receive()
      } catch {
        end(because: .transportFailed)
        return
      }
      guard let chunk else {
        end(because: .closedByDaemon)
        return
      }
      for read in framer.append(chunk) {
        switch read {
        case .line(let line):
          route(line)
        case .oversized:
          counters.oversizedLines += 1
          // Its length is unknown: reading stopped at the bound.
          refused(.oversized, bytes: nil, count: counters.oversizedLines)
          end(because: .lineTooLong)
          return
        }
      }
    }
  }

  private func route(_ line: Data) {
    let message: ProtocolMessage
    do {
      message = try decodeMessageLine(line)
    } catch {
      counters.undecodableLines += 1
      refused(.undecodable, bytes: line.count, count: counters.undecodableLines)
      return
    }
    switch message {
    case .response(let response):
      route(response, bytes: line.count)
    case .notification(.changesEvent(let event)):
      route(event)
    case .notification, .request:
      // A consumer is sent only answers and change events; anything else is
      // a daemon fault, counted and skipped.
      counters.unexpectedMessages += 1
      refused(.unexpectedMessage, bytes: line.count, count: counters.unexpectedMessages)
    }
  }

  private func route(_ response: Response, bytes: Int) {
    guard let awaited = awaitedRequestId else {
      unexpectedResponse(bytes: bytes)
      return
    }
    switch response {
    case .success(let requestId, let result) where requestId.value == awaited:
      if case .changesSubscribe = result {
        // Events after this answer belong to the new subscription.
        discardingEvents = false
      }
      deliver(.success(result))
    case .failure(let requestId, let error)
    where requestId.value == nil || requestId.value?.value == awaited:
      deliver(
        .failure(
          .refused(
            reason: error.data?.reason, code: error.code.value, message: error.message.value)))
    default:
      unexpectedResponse(bytes: bytes)
    }
  }

  private func unexpectedResponse(bytes: Int) {
    counters.unexpectedResponses += 1
    refused(.unexpectedResponse, bytes: bytes, count: counters.unexpectedResponses)
  }

  private func refused(_ category: RefusedLine, bytes: Int?, count: Int) {
    var fields = ["category": category.rawValue, "count_of_category": String(count)]
    if let bytes {
      fields["bytes"] = String(bytes)
    }
    log.record("daemon_line_refused", fields)
  }

  // MARK: Events

  private func route(_ event: ChangesEventParams) {
    if discardingEvents {
      counters.supersededEvents += 1
      return
    }
    // Once an event is dropped every later one is too, until the panel
    // subscribes again, because applying events after a gap would build a
    // wrong picture.
    if lagged || queuedEvents.count >= eventCapacity {
      lagged = true
      queuedEvents.removeAll()
      counters.droppedEvents += 1
      return
    }
    if let waitingEventReader {
      self.waitingEventReader = nil
      waitingEventReader.resume(returning: .success(event))
    } else {
      queuedEvents.append(event)
    }
  }

  private func beginNewSubscription() {
    discardingEvents = true
    queuedEvents.removeAll()
    lagged = false
  }

  func markLagged() {
    lagged = true
  }

  func nextEvent() async -> Result<ChangesEventParams, SubscriptionFailure> {
    if lagged {
      return .failure(.lagged)
    }
    if !queuedEvents.isEmpty {
      return .success(queuedEvents.removeFirst())
    }
    if ended {
      return .failure(.ended)
    }
    return await withCheckedContinuation { continuation in
      waitingEventReader = continuation
    }
  }

  // MARK: Ending

  func sayGoodbyeAndEnd() async {
    if !ended, let goodbye = try? encodeMessageLine(.notification(.goodbye(params: EmptyParams())))
    {
      // The daemon may already have gone; closing needs nothing back.
      try? await stream.send(goodbye)
    }
    end(because: .closedByPanel)
  }

  /// Ends the session: the stream is closed, the call in flight and every
  /// later one fail, and the event reader is told. Idempotent: the first
  /// reason stands.
  func end(because reason: SessionEndReason) {
    guard !ended else { return }
    ended = true
    endReason = reason
    stream.close()
    readerTask?.cancel()
    if awaitedRequestId != nil {
      deliver(.failure(.connectionEnded))
    }
    if let waitingEventReader {
      self.waitingEventReader = nil
      waitingEventReader.resume(returning: .failure(.ended))
    }
  }
}

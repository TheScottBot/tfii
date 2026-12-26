import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

final class DaemonSessionTests: XCTestCase {
  private let clientName = try! ClientName("tfii-panel tests")

  private func openSession(
    on stream: InMemoryByteStream, eventCapacity: Int = 8, log: LogRecorder = LogRecorder()
  ) async throws(DaemonCallFailure) -> DaemonSession {
    try await DaemonSession.open(
      over: stream, clientName: clientName, callTimeout: backstop, eventCapacity: eventCapacity,
      log: PanelLog { line in log.append(line) })
  }

  /// A daemon that answers only the subscription.
  private func subscribingDaemon() -> InMemoryByteStream {
    daemonStream { request in
      guard case .changesSubscribe(let requestId, _) = request else { return nil }
      return DaemonReplies.success(requestId, .changesSubscribe)
    }
  }

  func testTheFirstLineIsAConsumerHelloAtThisProtocolVersion() async throws {
    let stream = daemonStream { _ in nil }
    let session = try await openSession(on: stream)
    let first = try XCTUnwrap(stream.linesSent.first)
    guard case .hello(_, .consumer(let version, let name))? = DaemonReplies.decodedRequest(first)
    else {
      return XCTFail("the first line was not a consumer hello")
    }
    XCTAssertEqual(version, protocolVersion)
    XCTAssertEqual(name, clientName)
    XCTAssertEqual(session.welcome.kinds, DaemonReplies.kinds)
  }

  func testAHelloTheDaemonRefusesIsReportedWithItsReason() async {
    let stream = InMemoryByteStream()
    stream.answerSentLine = { line, answeringStream in
      if case .hello(let requestId, _)? = DaemonReplies.decodedRequest(line) {
        answeringStream.feed(
          DaemonReplies.refusal(
            of: requestId, reason: .unsupportedVersion, message: "major version 2 only"))
      }
    }
    do {
      _ = try await openSession(on: stream)
      XCTFail("a refused hello opened a session")
    } catch {
      XCTAssertEqual(
        error,
        .refused(reason: .unsupportedVersion, code: -32_000, message: "major version 2 only"))
    }
  }

  func testAProviderGrantIsRefused() async {
    let stream = InMemoryByteStream()
    stream.answerSentLine = { line, answeringStream in
      if case .hello(let requestId, _)? = DaemonReplies.decodedRequest(line) {
        answeringStream.feed(
          DaemonReplies.success(
            requestId,
            .hello(
              protocol: protocolVersion, session: .provider(epoch: try! Epoch(1)),
              operations: try! MethodNameList([]), filterFields: try! FilterFieldList([]),
              kinds: try! KindDeclarationList([]))))
      }
    }
    do {
      _ = try await openSession(on: stream)
      XCTFail("a provider grant opened a consumer session")
    } catch {
      XCTAssertEqual(error, .wrongGrant)
    }
  }

  func testSearchSendsTheRawTextAndReturnsTheDaemonsOrder() async throws {
    let results = [
      SampleThings.result("b", title: "Second"), SampleThings.result("a", title: "First"),
    ]
    let stream = daemonStream { request in
      guard case .thingsSearch(let requestId, let parameters) = request,
        parameters.query.value == "term ap:Safari"
      else { return nil }
      return DaemonReplies.success(
        requestId, .thingsSearch(results: try! SearchResultList(results)))
    }
    let session = try await openSession(on: stream)
    let answer = try await session.search(
      try Query("term ap:Safari"), limit: try SearchLimit(50))
    XCTAssertEqual(answer, results)
  }

  func testFocusReturnsTheProvidersOwnOutcome() async throws {
    let failure = FocusOutcome.failed(
      reason: .applicationNotActivated, detail: try Detail("Safari did not come forward"))
    let stream = daemonStream { request in
      guard case .thingsFocus(let requestId, _) = request else { return nil }
      return DaemonReplies.success(requestId, .thingsFocus(outcome: failure))
    }
    let session = try await openSession(on: stream)
    let outcome = try await session.focus(try ThingId("window-1"))
    XCTAssertEqual(outcome, failure)
  }

  func testARefusalCarriesItsReasonAndAResultForAnotherMethodIsRefused() async throws {
    let stream = daemonStream { request in
      switch request {
      case .thingsSearch(let requestId, _):
        return DaemonReplies.refusal(of: requestId, reason: .invalidQuery, message: "bad filter")
      case .providersList(let requestId, _):
        return DaemonReplies.success(requestId, .changesSubscribe)
      default:
        return nil
      }
    }
    let session = try await openSession(on: stream)
    let query = try Query("kind:")
    let limit = try SearchLimit(5)
    do {
      _ = try await session.search(query, limit: limit)
      XCTFail("a refused search succeeded")
    } catch {
      XCTAssertEqual(error, .refused(reason: .invalidQuery, code: -32_000, message: "bad filter"))
    }
    do {
      _ = try await session.providers()
      XCTFail("a result for another method was accepted")
    } catch {
      XCTAssertEqual(error, .unexpectedResult)
    }
  }

  func testACallWithNoAnswerTimesOutAndTheLateAnswerIsCountedNotUsed() async throws {
    let stream = daemonStream { _ in nil }
    let sleeper = ManualSleeper()
    let logged = LogRecorder()
    let session = try await DaemonSession.open(
      over: stream, clientName: clientName,
      sleep: { duration in await sleeper.sleepAtMostTheBackstop(duration) },
      log: PanelLog { line in logged.append(line) })
    let givingUp = closeAtTheBackstop(session)
    defer { givingUp.cancel() }
    async let timingOut: Void = {
      await until("asked, with a timeout") {
        stream.linesSent.count == 2 && sleeper.requestedDelays.count == 2
      }
      sleeper.wake(askedFor: DaemonContract.callTimeout)
    }()
    do {
      _ = try await session.providers()
      XCTFail("an unanswered call returned")
    } catch {
      XCTAssertEqual(error, .timedOut)
    }
    await timingOut
    // The answer to the request that timed out arrives late.
    let lateRequest = try XCTUnwrap(stream.linesSent.last.flatMap(DaemonReplies.decodedRequest))
    guard case .providersList(let lateId, _) = lateRequest else {
      return XCTFail("the last line was not the providers request")
    }
    stream.feed(
      DaemonReplies.success(lateId, .providersList(providers: try ProviderSummaryList([]))))
    await until("the late answer is refused") {
      logged.lines.map { line in line.fields["category"] } == ["unexpected_response"]
    }
    let unexpected = await session.counters.unexpectedResponses
    XCTAssertEqual(unexpected, 1)
  }

  func testTheEndOfTheStreamEndsAWaitingCallAndEveryLaterOne() async throws {
    let stream = daemonStream { _ in nil }
    let session = try await openSession(on: stream)
    // Result's asynchronous initialiser is newer than the Swift on CI, so the
    // call's outcome is caught by hand.
    async let waiting: Result<[ProviderSummary], DaemonCallFailure> = {
      do throws(DaemonCallFailure) {
        return .success(try await session.providers())
      } catch {
        return .failure(error)
      }
    }()
    await until("the providers request is sent") { stream.linesSent.count == 2 }
    stream.endStream()
    let outcome = await waiting
    XCTAssertEqual(outcome.failure, .connectionEnded)
    let thingId = try ThingId("x")
    do {
      _ = try await session.focus(thingId)
      XCTFail("a call on an ended session succeeded")
    } catch {
      XCTAssertEqual(error, .connectionEnded)
    }
    let ended = await session.hasEnded
    XCTAssertTrue(ended)
  }

  func testAnOversizedLineEndsTheSessionAndClosesTheStream() async throws {
    let stream = daemonStream { _ in nil }
    let session = try await openSession(on: stream)
    stream.feed(Data(repeating: UInt8(ascii: "z"), count: maximumMessageBytes + 1))
    await until("the stream is closed") { stream.closeCount > 0 }
    let ended = await session.hasEnded
    XCTAssertTrue(ended)
    let oversized = await session.counters.oversizedLines
    XCTAssertEqual(oversized, 1)
  }

  func testALineThatDoesNotDecodeIsCountedAndSkipped() async throws {
    let stream = daemonStream { request in
      guard case .providersList(let requestId, _) = request else { return nil }
      return DaemonReplies.success(
        requestId, .providersList(providers: try! ProviderSummaryList([])))
    }
    let session = try await openSession(on: stream)
    stream.feedLine("{\"jsonrpc\":\"2.0\",\"surprise\":true}")
    let providers = try await session.providers()
    XCTAssertEqual(providers, [])
    let undecodable = await session.counters.undecodableLines
    XCTAssertEqual(undecodable, 1)
  }

  func testEventsAfterTheSubscriptionAreDeliveredInOrder() async throws {
    let stream = subscribingDaemon()
    let session = try await openSession(on: stream)
    try await session.subscribe()
    stream.feed(DaemonReplies.changeEvent(sequence: 1))
    stream.feed(DaemonReplies.changeEvent(sequence: 2))
    let first = try await session.nextEvent()
    let second = try await session.nextEvent()
    XCTAssertEqual([first.sequence.value, second.sequence.value], [1, 2])
  }

  func testEventsBeyondTheQueueAreDroppedAndTheNextReadReportsTheLag() async throws {
    let stream = subscribingDaemon()
    let logged = LogRecorder()
    let session = try await openSession(on: stream, eventCapacity: 2, log: logged)
    try await session.subscribe()
    for sequence in 1...3 {
      stream.feed(DaemonReplies.changeEvent(sequence: sequence))
    }
    // Read after the events, and said when it is refused.
    stream.feedLine("not json")
    await until("all three events are read") { !logged.lines.isEmpty }
    let dropped = await session.counters.droppedEvents
    XCTAssertGreaterThanOrEqual(dropped, 1)
    do {
      _ = try await session.nextEvent()
      XCTFail("a lagging subscription read an event")
    } catch {
      XCTAssertEqual(error, .lagged)
    }
    // Subscribing again starts afresh: the queue is empty and the lag is cleared.
    try await session.subscribe()
    stream.feed(DaemonReplies.changeEvent(sequence: 10))
    let fresh = try await session.nextEvent()
    XCTAssertEqual(fresh.sequence.value, 10)
  }

  func testEventsOfAnOldSubscriptionArrivingBeforeTheNewOnesAnswerAreDiscarded() async throws {
    let stream = InMemoryByteStream()
    stream.answerSentLine = { line, answeringStream in
      switch DaemonReplies.decodedRequest(line) {
      case .hello(let requestId, _)?:
        answeringStream.feed(DaemonReplies.welcome(to: requestId))
      case .changesSubscribe(let requestId, _)?:
        // An event of the earlier subscription is still in flight.
        answeringStream.feed(DaemonReplies.changeEvent(sequence: 99))
        answeringStream.feed(DaemonReplies.success(requestId, .changesSubscribe))
      default:
        break
      }
    }
    let session = try await openSession(on: stream)
    try await session.subscribe()
    stream.feed(DaemonReplies.changeEvent(sequence: 1))
    let first = try await session.nextEvent()
    XCTAssertEqual(first.sequence.value, 1)
    let superseded = await session.counters.supersededEvents
    XCTAssertEqual(superseded, 1)
  }

  func testClosingSaysGoodbyeAndClosesTheStream() async throws {
    let stream = daemonStream { _ in nil }
    let session = try await openSession(on: stream)
    await session.close()
    let last = try XCTUnwrap(stream.linesSent.last)
    guard case .notification(.goodbye)? = try? decodeMessageLine(last) else {
      return XCTFail("the last line was not a goodbye")
    }
    XCTAssertEqual(stream.closeCount, 1)
  }

  func testEveryRefusedLineIsLoggedByCategoryAndNeverItsText() async throws {
    let stream = daemonStream { _ in nil }
    let logged = LogRecorder()
    let session = try await openSession(on: stream, log: logged)
    stream.feedLine("PRIVATEMARK not json")
    stream.feedLine(
      "{\"jsonrpc\":\"2.0\",\"id\":999,\"result\":{\"method\":\"providers.list\",\"providers\":[]}}"
    )
    stream.feedLine("{\"jsonrpc\":\"2.0\",\"method\":\"goodbye\",\"params\":{}}")
    await until("three refusals logged") {
      logged.lines.filter { line in line.event == "daemon_line_refused" }.count == 3
    }
    let refused = logged.lines.filter { line in line.event == "daemon_line_refused" }
    XCTAssertEqual(
      refused.compactMap { line in line.fields["category"] },
      ["undecodable", "unexpected_response", "unexpected_message"])
    XCTAssertFalse(logged.lines.contains { line in line.json.contains("PRIVATEMARK") })
    await session.close()
  }
}

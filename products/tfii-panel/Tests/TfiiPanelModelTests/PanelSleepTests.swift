// The real passing of time, and that the times the panel ships with are those
// its waits ask for.

import Foundation
import TfiiPanelModel
import TfiiProtocol
import XCTest

final class PanelSleepTests: XCTestCase {
  /// A timer that is not the sleep's own, a hundred times as long and started
  /// before it, says when the sleep has taken far too long. On a slow machine
  /// both are late.
  func testTheRealSleepLastsAsLongAsAsked() async {
    let asked = Duration.milliseconds(100)
    let (ends, end) = AsyncStream.makeStream(of: Bool.self)
    let timer = DispatchSource.makeTimerSource()
    timer.schedule(deadline: .now() + (asked * 100).timeInterval)
    timer.setEventHandler { end.yield(false) }
    timer.resume()
    let start = ContinuousClock.now
    let sleeping = Task {
      await sleepInRealTime(asked)
      end.yield(true)
    }
    var sleepEndedFirst: Bool?
    for await isSleep in ends {
      sleepEndedFirst = isSleep
      break
    }
    XCTAssertEqual(sleepEndedFirst, true, "the sleep outlasted a time a hundred times as long")
    XCTAssertGreaterThanOrEqual(ContinuousClock.now - start, asked)
    timer.cancel()
    sleeping.cancel()
  }

  func testAConnectionIsGivenTwoSeconds() async {
    let sleeper = ManualSleeper()
    let connector = UnixSocketConnector(socketPath: "/tmp/tfii-\(UUID().uuidString)") { duration in
      await sleeper.sleep(duration)
    }
    _ = try? await connector.connect()
    await until("the timeout is asked for") { !sleeper.requestedDelays.isEmpty }
    XCTAssertEqual(sleeper.requestedDelays, [.seconds(2)])
    sleeper.wakeAll()
  }

  /// A client made as the panel makes its own, but for the clocks.
  func testACallOfTheClientsIsGivenSixSeconds() async throws {
    let sessionSleeper = ManualSleeper()
    let client = ReconnectingDaemonClient(
      connector: ScriptedConnector([.stream(daemonStream { _ in nil })]),
      clientName: try ClientName("panel sleep tests"), sleep: { _ in }, log: PanelLog { _ in },
      sessionSleep: { duration in await sessionSleeper.sleep(duration) })
    let searching = Task { await client.search(try! Query("x")) }
    await until("the hello and the search have their timeouts") {
      sessionSleeper.requestedDelays.count == 2
    }
    XCTAssertEqual(sessionSleeper.requestedDelays, [.seconds(6), .seconds(6)])
    sessionSleeper.wakeAll()
    let answer = await searching.value
    XCTAssertEqual(answer.failure, .timedOut)
    await client.stop()
    sessionSleeper.wakeAll()
  }
}

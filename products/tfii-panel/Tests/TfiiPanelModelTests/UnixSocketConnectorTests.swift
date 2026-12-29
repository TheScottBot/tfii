import Foundation
import Network
import TfiiPanelModel
import TfiiProtocol
import XCTest

/// The transport against a real Unix domain socket listened on by
/// Network.framework in the test, answering hello as the daemon does.
final class UnixSocketConnectorTests: XCTestCase {
  /// A short path: a Unix socket path is at most 103 bytes, and the test
  /// runner's temporary folder can be longer than that.
  private let socketPath = "/tmp/tfii-panel-\(UUID().uuidString.prefix(8)).sock"
  private var listener: NWListener?

  override func tearDown() {
    listener?.cancel()
    unlink(socketPath)
    super.tearDown()
  }

  /// Listens on the socket and answers every hello with a welcome.
  private func listenAndWelcome() throws {
    let parameters = NWParameters.tcp
    parameters.requiredLocalEndpoint = .unix(path: socketPath)
    let listener = try NWListener(using: parameters)
    let queue = DispatchQueue(label: "tfii-panel-tests.listener")
    let ready = expectation(description: "listening")
    listener.stateUpdateHandler = { state in
      if case .ready = state { ready.fulfill() }
    }
    listener.newConnectionHandler = { connection in
      connection.start(queue: queue)
      connection.receive(minimumIncompleteLength: 1, maximumLength: 65_536) { content, _, _, _ in
        guard let content, let lineFeed = content.firstIndex(of: UInt8(ascii: "\n")),
          case .request(.hello(let requestId, _))? = try? decodeMessageLine(
            content[content.startIndex..<lineFeed])
        else { return }
        let welcome = try? encodeMessageLine(DaemonReplies.welcome(to: requestId))
        connection.send(content: welcome, completion: .contentProcessed { _ in })
      }
    }
    listener.start(queue: queue)
    self.listener = listener
    wait(for: [ready], timeout: backstop.timeInterval)
  }

  func testAConsumerSessionOpensOverTheSocket() async throws {
    try listenAndWelcome()
    let stream = try await UnixSocketConnector.patient(socketPath).connect()
    let session = try await DaemonSession.open(
      over: stream, clientName: try ClientName("tfii-panel tests"), callTimeout: backstop)
    XCTAssertEqual(session.welcome.kinds, DaemonReplies.kinds)
    await session.close()
  }

  func testASocketAnotherUserOwnsIsRefusedBeforeAnyConnection() async throws {
    try listenAndWelcome()
    do {
      _ = try await UnixSocketConnector(socketPath: socketPath, ownUser: geteuid() + 1).connect()
      XCTFail("connected to another user's socket")
    } catch {
      XCTAssertEqual(error.reason, .serverUserMismatch)
    }
  }

  func testNoListenerIsUnreachableWithTheSystemsReasonAndNoWait() async {
    do {
      _ = try await UnixSocketConnector.patient(socketPath).connect()
      XCTFail("connected with nothing listening")
    } catch {
      XCTAssertFalse(error.explanation.isEmpty)
      // Refused by the system, not given up on once the timeout had passed.
      XCTAssertNotEqual(error.explanation, "the daemon did not accept in time")
    }
  }

  func testAPathPastTheLimitIsRefusedByNameBeforeAnyConnection() async {
    let overlong =
      "/tmp/" + String(repeating: "p", count: DaemonContract.maximumSocketPathBytes - 4)
    XCTAssertEqual(overlong.utf8.count, DaemonContract.maximumSocketPathBytes + 1)
    do {
      _ = try await UnixSocketConnector(socketPath: overlong).connect()
      XCTFail("connected on an overlong path")
    } catch {
      XCTAssertEqual(error.reason, .socketPathRefused)
      XCTAssertTrue(error.explanation.contains("103"), error.explanation)
    }
    let atTheLimit = String(overlong.dropLast())
    do {
      _ = try await UnixSocketConnector(socketPath: atTheLimit).connect()
      XCTFail("connected with nothing listening")
    } catch {
      XCTAssertEqual(error.reason, .connectFailed)
    }
  }
}

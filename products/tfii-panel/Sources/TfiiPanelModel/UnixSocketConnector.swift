// The macOS transport (section 11): the daemon's Unix domain socket, reached
// through Network.framework, which speaks Unix domain streams itself, so the
// panel needs no socket calls of its own and no unsafe pointers. Each receive
// asks for at most one chunk; the session's framer bounds every line.

import Foundation
import Network

public struct UnixSocketConnector: DaemonConnector {
  /// How long a connection may take before it is given up. The socket is
  /// local, so macOS says at once that it is ready or refused; this is only
  /// for a connection of which it says neither.
  public static let connectTimeout = Duration.seconds(2)
  /// The most bytes one receive asks for.
  static let receiveChunkBytes = 65_536

  public let socketPath: String
  private let ownUser: uid_t
  private let sleep: PanelSleep

  /// `ownUser` is the user the socket must belong to: this process's own.
  public init(
    socketPath: String, ownUser: uid_t = geteuid(),
    sleep: @escaping PanelSleep = sleepInRealTime
  ) {
    self.socketPath = socketPath
    self.ownUser = ownUser
    self.sleep = sleep
  }

  public func connect() async throws(TransportFailure) -> any DaemonByteStream {
    // Network.framework traps on a Unix path longer than the socket address
    // holds, ending the app, so the bound is checked here first.
    let pathBytes = socketPath.utf8.count
    guard pathBytes <= DaemonContract.maximumSocketPathBytes else {
      throw TransportFailure(
        explanation: DaemonSocketPathRefusal.tooLong(bytes: pathBytes).explanation,
        reason: .socketPathRefused)
    }
    try refuseAnotherUsersSocket()
    let connection = NWConnection(to: .unix(path: socketPath), using: .tcp)
    let stream = NetworkByteStream(connection: connection)
    try await stream.waitUntilReady(timeout: Self.connectTimeout, sleep: sleep)
    return stream
  }

  /// Refuses a socket another user owns, before anything is sent on it
  /// (TRANSPORT.md, section 2). Network.framework does not say which user is
  /// at the other end, so the socket's own file is read, a link itself and not
  /// what it leads to. One that is not there is left to the connection, which
  /// fails with the system's reason.
  private func refuseAnotherUsersSocket() throws(TransportFailure) {
    let attributes = try? FileManager.default.attributesOfItem(atPath: socketPath)
    guard let owner = attributes?[.ownerAccountID] as? NSNumber, owner.uint32Value != ownUser
    else { return }
    throw TransportFailure(
      explanation: "the daemon's socket belongs to another user, who may be keeping tfii out",
      reason: .serverUserMismatch)
  }

  /// Watches the socket's directory: the socket takes its name there only
  /// once the daemon is listening (TRANSPORT.md, section 1).
  public func watchForDaemon() async -> (any DaemonWatch)? {
    await DirectoryWatch.nearest(
      to: URL(fileURLWithPath: socketPath).deletingLastPathComponent().path)
  }
}

/// One connection, its callbacks run on its own serial queue.
final class NetworkByteStream: DaemonByteStream, @unchecked Sendable {
  // Guarded by `lock`: the connection's state callback and the waiter race.
  private let lock = NSLock()
  private let connection: NWConnection
  private let queue = DispatchQueue(label: "tfii-panel.daemon-connection")
  private var readyWaiter: CheckedContinuation<Result<Void, TransportFailure>, Never>?
  private var readyOutcome: Result<Void, TransportFailure>?

  init(connection: NWConnection) {
    self.connection = connection
  }

  func waitUntilReady(timeout: Duration, sleep: @escaping PanelSleep)
    async throws(TransportFailure)
  {
    connection.stateUpdateHandler = { [weak self] state in
      self?.connectionStateChanged(state)
    }
    connection.start(queue: queue)
    let timer = Task { [weak self] in
      await sleep(timeout)
      guard !Task.isCancelled else { return }
      self?.settle(.failure(TransportFailure(explanation: "the daemon did not accept in time")))
    }
    let outcome = await withCheckedContinuation {
      (continuation: CheckedContinuation<Result<Void, TransportFailure>, Never>) in
      let settled: Result<Void, TransportFailure>? = lock.withLock {
        if let readyOutcome { return readyOutcome }
        readyWaiter = continuation
        return nil
      }
      if let settled {
        continuation.resume(returning: settled)
      }
    }
    timer.cancel()
    if case .failure = outcome {
      connection.cancel()
    }
    try outcome.get()
  }

  private func connectionStateChanged(_ state: NWConnection.State) {
    switch state {
    case .ready:
      settle(.success(()))
    case .waiting(let error), .failed(let error):
      // A Unix socket that is not there waits for a path that never comes;
      // it is unreachable now, said with the system's reason.
      settle(.failure(TransportFailure(explanation: error.localizedDescription)))
    case .cancelled:
      settle(.failure(TransportFailure(explanation: "the connection was closed")))
    default:
      break
    }
  }

  private func settle(_ outcome: Result<Void, TransportFailure>) {
    let waiter: CheckedContinuation<Result<Void, TransportFailure>, Never>? = lock.withLock {
      guard readyOutcome == nil else { return nil }
      readyOutcome = outcome
      let waiting = readyWaiter
      readyWaiter = nil
      return waiting
    }
    waiter?.resume(returning: outcome)
  }

  func send(_ bytes: Data) async throws(TransportFailure) {
    let outcome = await withCheckedContinuation {
      (continuation: CheckedContinuation<Result<Void, TransportFailure>, Never>) in
      connection.send(
        content: bytes,
        completion: .contentProcessed { error in
          if let error {
            continuation.resume(
              returning: .failure(TransportFailure(explanation: error.localizedDescription)))
          } else {
            continuation.resume(returning: .success(()))
          }
        })
    }
    try outcome.get()
  }

  func receive() async throws(TransportFailure) -> Data? {
    let outcome = await withCheckedContinuation {
      (continuation: CheckedContinuation<Result<Data?, TransportFailure>, Never>) in
      connection.receive(
        minimumIncompleteLength: 1, maximumLength: UnixSocketConnector.receiveChunkBytes
      ) { content, _, isComplete, error in
        if let content, !content.isEmpty {
          continuation.resume(returning: .success(content))
        } else if let error {
          continuation.resume(
            returning: .failure(TransportFailure(explanation: error.localizedDescription)))
        } else if isComplete {
          continuation.resume(returning: .success(nil))
        } else {
          // Nothing received yet the stream goes on: read as the end, since
          // a receive with a minimum of one byte returns no empty chunk
          // otherwise.
          continuation.resume(returning: .success(nil))
        }
      }
    }
    return try outcome.get()
  }

  func close() {
    connection.cancel()
  }
}

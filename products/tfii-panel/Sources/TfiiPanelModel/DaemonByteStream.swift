// The transport sits behind these protocols (section 11), so the session
// above it is the same over the Unix socket and over the tests' in-memory
// stream.

import Foundation

/// Why the transport failed, in words fit to show and log: an operating
/// system error's description, never anything the daemon sent.
/// What kind of transport failure it was, to count and log.
public enum TransportFailureReason: Sendable, Equatable {
  /// The daemon could not be reached or the stream failed.
  case connectFailed
  /// The socket path was refused before any connection was tried, such as
  /// one too long for a Unix socket: a fault of the setup, not a missing
  /// daemon, so it is logged apart.
  case socketPathRefused
  /// The socket belongs to another user, so nothing was sent on it.
  case serverUserMismatch
}

public struct TransportFailure: Error, Equatable, Sendable {
  public let explanation: String
  public let reason: TransportFailureReason

  public init(explanation: String, reason: TransportFailureReason = .connectFailed) {
    self.explanation = explanation
    self.reason = reason
  }
}

/// One connected byte stream to the daemon.
public protocol DaemonByteStream: AnyObject, Sendable {
  func send(_ bytes: Data) async throws(TransportFailure)
  /// The next bytes received, at most the transport's own chunk size, or nil
  /// once the stream has ended.
  func receive() async throws(TransportFailure) -> Data?
  /// Ends the stream; idempotent.
  func close()
}

/// Opens a byte stream to the daemon, and watches the place it listens at.
public protocol DaemonConnector: Sendable {
  func connect() async throws(TransportFailure) -> any DaemonByteStream
  /// Starts watching for a daemon to start listening; the watch stands when
  /// this returns. Nil when there is nothing to watch or it cannot be
  /// watched, which leaves the caller its own slow look.
  func watchForDaemon() async -> (any DaemonWatch)?
}

/// A watch on the place the daemon listens at.
public protocol DaemonWatch: AnyObject, Sendable {
  /// True once something there has changed since the watch started, at once
  /// if it already has; false when the watch or the calling task is
  /// cancelled first. Asked once for each watch. A change is a reason to
  /// look, not proof of a daemon.
  func changed() async -> Bool
  /// Ends the watch, and returns once it has let go of what it holds;
  /// idempotent.
  func cancel() async
}

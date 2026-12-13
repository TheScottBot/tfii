// The transport sits behind these two protocols (section 11), so the session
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

/// Opens a byte stream to the daemon.
public protocol DaemonConnector: Sendable {
  func connect() async throws(TransportFailure) -> any DaemonByteStream
}

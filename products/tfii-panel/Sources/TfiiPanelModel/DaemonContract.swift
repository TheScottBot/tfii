// The values the panel shares with the daemon, held once in Swift. Their
// owner is shared/rust/tfii-client, which the daemon reads; Swift cannot link
// that crate, so this is a deliberate copy across languages, and
// DaemonContractTests reads the Rust sources and fails when the two differ
// (datum 0.7). Each value is still open for the author (Appendix A), and moves
// into shared/protocol when the transport contract is frozen (C4).

import Foundation

public enum DaemonContract {
  /// The socket's directory under the user's home directory, a directory of
  /// its own so the daemon can hold it at mode 0700.
  public static let socketDirectoryUnderHome = "Library/Application Support/tfii/socket"
  public static let socketFileName = "tfiid.sock"
  /// `sun_path` holds 104 bytes with its terminating zero, so a longer path
  /// cannot be connected to; it is refused by name instead.
  public static let maximumSocketPathBytes = 103
  /// How long the daemon waits for a provider's focus result (section 8).
  public static let focusTimeout = Duration.seconds(2)
  /// How long a call waits for its answer: a focus call waits for the
  /// daemon's own focus timeout and then for its answer, so three times that
  /// leaves the daemon a full timeout of margin.
  public static let callTimeout = focusTimeout * 3
  /// Change events held for the panel before it is lagging, the same as the
  /// daemon queues for it, so neither side lags before the other.
  public static let eventQueueCapacity = 1024
}

/// Why no socket path could be formed.
public enum DaemonSocketPathRefusal: Error, Equatable, Sendable {
  /// `HOME` is unset or empty.
  case homeDirectoryUnknown
  /// A relative path would name a different socket from each working folder.
  case notAbsolute
  case tooLong(bytes: Int)

  public var explanation: String {
    switch self {
    case .homeDirectoryUnknown: "HOME is not set"
    case .notAbsolute: "the home directory is not an absolute path"
    case .tooLong(let bytes):
      "the socket path is \(bytes) bytes, over the limit of \(DaemonContract.maximumSocketPathBytes)"
    }
  }
}

/// Where the daemon listens (section 11).
public enum DaemonSocketPath {
  public static func forHomeDirectory(_ homeDirectory: String) throws(DaemonSocketPathRefusal)
    -> String
  {
    guard homeDirectory.hasPrefix("/") else { throw .notAbsolute }
    let socketPath = URL(fileURLWithPath: homeDirectory, isDirectory: true)
      .appendingPathComponent(DaemonContract.socketDirectoryUnderHome, isDirectory: true)
      .appendingPathComponent(DaemonContract.socketFileName).path
    let bytes = socketPath.utf8.count
    guard bytes <= DaemonContract.maximumSocketPathBytes else { throw .tooLong(bytes: bytes) }
    return socketPath
  }

  public static func forCurrentUser(environment: [String: String]) throws(DaemonSocketPathRefusal)
    -> String
  {
    guard let homeDirectory = environment["HOME"], !homeDirectory.isEmpty else {
      throw .homeDirectoryUnknown
    }
    return try forHomeDirectory(homeDirectory)
  }
}

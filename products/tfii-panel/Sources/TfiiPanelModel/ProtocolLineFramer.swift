// Line framing (WD4): one JSON-RPC message per line. Every line is bounded by
// the protocol's maximum message before anything is parsed or kept (datum
// 0.10), the Swift counterpart of tfii-client's BoundedLineReader.

import Foundation
import TfiiProtocol

/// What one stretch of received bytes produced.
public enum FramedRead: Equatable, Sendable {
  /// A whole line, without its line feed.
  case line(Data)
  /// A line longer than the bound. Nothing past the bound was kept, and the
  /// stream is no longer at a line boundary, so the connection is closed.
  case oversized
}

/// Splits received chunks into lines, never holding more than the bound.
public struct ProtocolLineFramer: Sendable {
  public let maximumLineBytes: Int
  private var partialLine = Data()
  private var stoppedAtOversizedLine = false

  public init(maximumLineBytes: Int = maximumMessageBytes) {
    self.maximumLineBytes = maximumLineBytes
  }

  /// The lines completed by this chunk. After an oversized line nothing
  /// more is framed, because the next byte is not the start of a line.
  public mutating func append(_ chunk: Data) -> [FramedRead] {
    guard !stoppedAtOversizedLine else { return [] }
    var reads: [FramedRead] = []
    var remaining = chunk[...]
    while !remaining.isEmpty {
      let room = maximumLineBytes - partialLine.count
      if let lineFeed = remaining.firstIndex(of: UInt8(ascii: "\n")),
        remaining.distance(from: remaining.startIndex, to: lineFeed) <= room
      {
        partialLine.append(contentsOf: remaining[remaining.startIndex..<lineFeed])
        reads.append(.line(partialLine))
        partialLine = Data()
        remaining = remaining[remaining.index(after: lineFeed)...]
      } else if remaining.count > room {
        // Past the bound with no line feed in reach: refused before the rest
        // of the line is read or kept.
        partialLine = Data()
        stoppedAtOversizedLine = true
        reads.append(.oversized)
        return reads
      } else {
        partialLine.append(contentsOf: remaining)
        remaining = remaining[remaining.endIndex...]
      }
    }
    return reads
  }
}

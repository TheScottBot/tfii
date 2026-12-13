import Foundation
import TfiiPanelModel
import XCTest

/// The daemon's socket location and timeouts are held in Rust by
/// `tfii-client`, which the daemon itself reads. Swift cannot link that
/// crate, so the panel keeps its own copy, and these tests read the Rust
/// sources and fail when the two differ (datum 0.7: a deliberate copy across
/// languages, proven equal).
final class DaemonContractTests: XCTestCase {
  private static var rustClientSources: URL {
    var directory = URL(fileURLWithPath: #filePath)
    // TfiiPanelModelTests, Tests, tfii-panel, products, then the repository.
    for _ in 0..<5 {
      directory.deleteLastPathComponent()
    }
    return directory.appendingPathComponent("shared/rust/tfii-client/src")
  }

  private func rustSource(_ fileName: String) throws -> String {
    try String(
      contentsOf: Self.rustClientSources.appendingPathComponent(fileName), encoding: .utf8)
  }

  func testTheSocketLocationEqualsTheRustClients() throws {
    let endpoint = try rustSource("endpoint.rs")
    XCTAssertTrue(
      endpoint.contains(
        "pub const SOCKET_DIRECTORY_UNDER_HOME: &str = \"\(DaemonContract.socketDirectoryUnderHome)\";"
      ))
    XCTAssertTrue(
      endpoint.contains("pub const SOCKET_FILE_NAME: &str = \"\(DaemonContract.socketFileName)\";"))
    XCTAssertTrue(
      endpoint.contains(
        "pub const MAXIMUM_SOCKET_PATH_BYTES: usize = \(DaemonContract.maximumSocketPathBytes);"))
  }

  func testTheTimeoutsAndTheEventQueueEqualTheRustClients() throws {
    XCTAssertEqual(DaemonContract.focusTimeout, .seconds(2))
    XCTAssertTrue(
      try rustSource("contract_values.rs").contains(
        "pub const FOCUS_TIMEOUT: Duration = Duration::from_secs(2);"))
    let connection = try rustSource("connection.rs")
    XCTAssertEqual(DaemonContract.callTimeout, DaemonContract.focusTimeout * 3)
    XCTAssertTrue(
      connection.contains(
        "pub const CALL_TIMEOUT: Duration = Duration::from_secs(FOCUS_TIMEOUT.as_secs() * 3);"))
    XCTAssertTrue(
      connection.contains(
        "pub const EVENT_QUEUE_CAPACITY: usize = \(DaemonContract.eventQueueCapacity);"))
  }

  func testTheSocketPathIsTheFileInItsOwnDirectoryUnderApplicationSupport() throws {
    XCTAssertEqual(
      try DaemonSocketPath.forHomeDirectory("/Users/someone"),
      "/Users/someone/Library/Application Support/tfii/socket/tfiid.sock")
  }

  func testAPathAtTheLimitIsAcceptedAndOneByteMoreIsRefusedByName() throws {
    let suffixBytes = "/Library/Application Support/tfii/socket/tfiid.sock".utf8.count
    let homeAtLimit = "/" + String(repeating: "h", count: 103 - suffixBytes - 1)
    let atLimit = try DaemonSocketPath.forHomeDirectory(homeAtLimit)
    XCTAssertEqual(atLimit.utf8.count, DaemonContract.maximumSocketPathBytes)
    XCTAssertThrowsError(try DaemonSocketPath.forHomeDirectory(homeAtLimit + "h")) { error in
      XCTAssertEqual(
        error as? DaemonSocketPathRefusal,
        .tooLong(bytes: DaemonContract.maximumSocketPathBytes + 1))
    }
  }

  func testAnUnsetEmptyOrRelativeHomeIsRefused() {
    XCTAssertThrowsError(try DaemonSocketPath.forCurrentUser(environment: [:])) { error in
      XCTAssertEqual(error as? DaemonSocketPathRefusal, .homeDirectoryUnknown)
    }
    XCTAssertThrowsError(try DaemonSocketPath.forCurrentUser(environment: ["HOME": ""])) {
      error in
      XCTAssertEqual(error as? DaemonSocketPathRefusal, .homeDirectoryUnknown)
    }
    XCTAssertThrowsError(try DaemonSocketPath.forHomeDirectory("Users/someone")) { error in
      XCTAssertEqual(error as? DaemonSocketPathRefusal, .notAbsolute)
    }
    XCTAssertEqual(
      try DaemonSocketPath.forCurrentUser(environment: ["HOME": "/Users/someone"]),
      "/Users/someone/Library/Application Support/tfii/socket/tfiid.sock")
  }
}

final class ProtocolLineFramerTests: XCTestCase {
  func testLinesAreSplitAtEachLineFeedAcrossChunks() {
    var framer = ProtocolLineFramer(maximumLineBytes: 16)
    XCTAssertEqual(framer.append(Data("{\"a\":1}\n{\"b\"".utf8)), [.line(Data("{\"a\":1}".utf8))])
    XCTAssertEqual(framer.append(Data(":2}\n".utf8)), [.line(Data("{\"b\":2}".utf8))])
  }

  func testALineAtTheBoundIsReadAndOneByteMoreIsOversized() {
    var atBound = ProtocolLineFramer(maximumLineBytes: 16)
    let sixteen = Data(repeating: UInt8(ascii: "x"), count: 16)
    XCTAssertEqual(atBound.append(sixteen + Data([0x0A])), [.line(sixteen)])
    var overBound = ProtocolLineFramer(maximumLineBytes: 16)
    XCTAssertEqual(overBound.append(sixteen + Data("x\n".utf8)), [.oversized])
  }

  func testAnOversizedLineIsRefusedBeforeItsEndArrivesAndNothingAfterIsRead() {
    var framer = ProtocolLineFramer(maximumLineBytes: 16)
    XCTAssertEqual(framer.append(Data(repeating: UInt8(ascii: "y"), count: 10)), [])
    XCTAssertEqual(framer.append(Data(repeating: UInt8(ascii: "y"), count: 10)), [.oversized])
    // The stream is no longer at a line boundary, so nothing more is framed.
    XCTAssertEqual(framer.append(Data("{}\n".utf8)), [])
  }

  func testTheDefaultBoundIsTheProtocolsMaximumMessage() {
    XCTAssertEqual(ProtocolLineFramer().maximumLineBytes, 4_194_304)
  }
}

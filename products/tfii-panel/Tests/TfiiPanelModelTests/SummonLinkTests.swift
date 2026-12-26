import Foundation
import TfiiPanelModel
import XCTest

final class SummonLinkTests: XCTestCase {
  func testExactlyTheSummonLinkSummons() {
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon"), .summon)
  }

  func testEveryOtherHostIsRefused() {
    for link in [
      "tfii://open", "tfii://summons", "tfii://", "tfii:summon", "tfii://summon.example",
    ] {
      XCTAssertEqual(SummonLink.verdict(on: link), .refused(.wrongHost), link)
    }
  }

  func testAPathAQueryOrAFragmentIsRefused() {
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon/"), .refused(.hasPath))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon/search/zsh"), .refused(.hasPath))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon?q=zsh"), .refused(.hasQuery))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon?"), .refused(.hasQuery))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon#zsh"), .refused(.hasFragment))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon#"), .refused(.hasFragment))
  }

  func testUpperCaseVariantsAreRefused() {
    XCTAssertEqual(SummonLink.verdict(on: "TFII://summon"), .refused(.wrongScheme))
    XCTAssertEqual(SummonLink.verdict(on: "Tfii://summon"), .refused(.wrongScheme))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://SUMMON"), .refused(.wrongHost))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://Summon"), .refused(.wrongHost))
  }

  func testCredentialsAPortAndEncodedHostsAreRefused() {
    XCTAssertEqual(SummonLink.verdict(on: "tfii://someone@summon"), .refused(.hasUserOrPort))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summon:80"), .refused(.hasUserOrPort))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://summ%6Fn"), .refused(.wrongHost))
  }

  func testAnotherSchemeAndTextThatIsNoLinkAreRefused() {
    XCTAssertEqual(SummonLink.verdict(on: "https://summon"), .refused(.wrongScheme))
    XCTAssertEqual(SummonLink.verdict(on: "tfii://sum mon"), .refused(.unparseable))
    XCTAssertEqual(SummonLink.verdict(on: ""), .refused(.unparseable))
  }

  func testAnOversizedLinkIsRefusedBeforeItIsParsed() {
    let atBound = "tfii://summon#" + String(repeating: "a", count: SummonLink.maximumBytes - 14)
    XCTAssertEqual(atBound.utf8.count, SummonLink.maximumBytes)
    XCTAssertEqual(SummonLink.verdict(on: atBound), .refused(.hasFragment))
    XCTAssertEqual(SummonLink.verdict(on: atBound + "a"), .refused(.oversized))
  }

  func testRefusalsAreCountedByCategoryAndLoggedWithoutTheirText() {
    var lines: [PanelLogLine] = []
    let recorder = LogRecorder()
    var ledger = SummonLinkLedger(log: PanelLog { line in recorder.append(line) })
    XCTAssertEqual(ledger.receive("tfii://summon?q=secret-search"), .refused(.hasQuery))
    XCTAssertEqual(ledger.receive("tfii://summon?q=other"), .refused(.hasQuery))
    XCTAssertEqual(ledger.receive("tfii://SECRET"), .refused(.wrongHost))
    XCTAssertEqual(ledger.receive("tfii://summon"), .summon)
    XCTAssertEqual(ledger.refusals(of: .hasQuery), 2)
    XCTAssertEqual(ledger.refusals(of: .wrongHost), 1)
    XCTAssertEqual(ledger.refusals(of: .oversized), 0)
    XCTAssertEqual(ledger.summons, 1)
    lines = recorder.lines
    XCTAssertEqual(lines.count, 3)
    for line in lines {
      XCTAssertEqual(line.event, "summon_link_refused")
      XCTAssertFalse(line.json.lowercased().contains("secret"))
      XCTAssertFalse(line.json.contains("tfii://"))
    }
    XCTAssertEqual(lines.first?.fields["category"], "has_query")
    XCTAssertEqual(lines.first?.fields["bytes"], "29")
  }

  func testEveryCategoryHasAStableName() {
    XCTAssertEqual(
      SummonLinkRefusal.allCases.map(\.rawValue),
      [
        "oversized", "unparseable", "wrong_scheme", "has_user_or_port", "wrong_host", "has_path",
        "has_query", "has_fragment",
      ])
  }
}

/// Collects log lines from any thread.
final class LogRecorder: @unchecked Sendable {
  private let lock = NSLock()
  private var recorded: [PanelLogLine] = []
  var lines: [PanelLogLine] { lock.withLock { recorded } }
  func append(_ line: PanelLogLine) {
    lock.withLock { recorded.append(line) }
    Happenings.tell()
  }
}

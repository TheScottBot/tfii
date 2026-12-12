// Adversarial probes of the strict text pass (StrictJsonText.swift) added in
// the rework of T3, by test-T3 on 12 December 2026 (retest). Every Rust
// verdict was recorded by decoding the same bytes with
// tfii_protocol::codec::decode_line before item T16 changed the Rust codec,
// and rechecked after it landed: no verdict changed. The tables were
// generated from that run, so each line is exactly the bytes Rust saw.
import Foundation
import XCTest

@testable import TfiiProtocol

final class IndependentScannerTests: XCTestCase {
  private let invalidParams = ProbeVerdict.refused(.invalidParams)
  private let invalidRequest = ProbeVerdict.refused(.invalidRequest)
  private let unparseable = ProbeVerdict.refused(.unparseable)
  private let methodNotFound = ProbeVerdict.refused(.methodNotFound)

  /// Each simple escape, each control character escaped in either case of
  /// hexadecimal, noncharacters, the same characters raw, and malformed
  /// escapes in a parsed string, a skipped value and a message whose method
  /// is unknown.
  func testEveryEscapeAndControlCharacterMatchesRust() {
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "escape quote in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\"b"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape backslash in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\\b"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape solidus in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\/b"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape b in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\bb"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape f in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\fb"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape n in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\nb"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape r in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\rb"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape t in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\tb"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0000 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0000"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0000 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0000"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0001 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0001"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0001 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0001"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0002 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0002"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0002 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0002"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0003 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0003"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0003 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0003"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0004 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0004"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0004 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0004"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0005 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0005"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0005 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0005"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0006 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0006"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0006 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0006"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0007 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0007"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0007 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0007"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0008 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0008"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0008 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0008"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0009 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0009"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0009 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0009"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u000A in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000a"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U000A upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000A"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u000B in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000b"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U000B upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000B"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u000C in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000c"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U000C upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000C"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u000D in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000d"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U000D upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000D"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u000E in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000e"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U000E upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000E"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u000F in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000f"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U000F upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u000F"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0010 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0010"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0010 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0010"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0011 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0011"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0011 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0011"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0012 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0012"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0012 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0012"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0013 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0013"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0013 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0013"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0014 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0014"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0014 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0014"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0015 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0015"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0015 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0015"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0016 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0016"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0016 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0016"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0017 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0017"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0017 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0017"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0018 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0018"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0018 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0018"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u0019 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0019"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U0019 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u0019"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u001A in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001a"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U001A upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001A"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u001B in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001b"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U001B upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001B"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u001C in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001c"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U001C upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001C"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u001D in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001d"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U001D upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001D"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u001E in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001e"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U001E upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001E"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u001F in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001f"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U001F upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u001F"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u007F in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u007f"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U007F upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u007F"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape uFFFE in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\ufffe"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape UFFFE upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\uFFFE"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape uFFFF in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\uffff"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape UFFFF upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\uFFFF"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape uFDD0 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\ufdd0"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape UFDD0 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\uFDD0"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape u2028 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u2028"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape U2028 upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u2028"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape uFEFF in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\ufeff"}}"#,
        rust: .accepted),
      ProbeCase(
        "escape UFEFF upper hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\uFEFF"}}"#,
        rust: .accepted),
      ProbeCase(
        "raw control 01 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{1}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 02 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{2}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 03 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{3}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 04 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{4}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 05 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{5}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 06 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{6}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 07 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{7}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 08 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{8}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 09 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{9}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 0A in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{A}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 0B in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{B}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 0C in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{C}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 0D in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{D}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 0E in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{E}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 0F in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{F}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 10 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{10}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 11 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{11}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 12 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{12}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 13 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{13}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 14 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{14}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 15 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{15}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 16 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{16}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 17 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{17}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 18 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{18}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 19 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{19}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 1A in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{1A}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 1B in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{1B}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 1C in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{1C}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 1D in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{1D}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 1E in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{1E}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw control 1F in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{1F}"}}"#,
        rust: unparseable),
      ProbeCase(
        "raw DEL in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{7F}"}}"#,
        rust: .accepted),
      ProbeCase(
        "invalid escape a in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\a"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape a in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\a"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape a under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\a"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape x in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\x41"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape x in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\x41"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape x under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\x41"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape U in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\U0041"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape U in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\U0041"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape U under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\U0041"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape short u in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u12"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape short u in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\u12"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape short u under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\u12"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape bad hex in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\u12G4"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape bad hex in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\u12G4"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape bad hex under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\u12G4"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape space in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\ "}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape space in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\ "}"#, rust: unparseable),
      ProbeCase(
        "invalid escape space under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\ "}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape apostrophe in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\'"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape apostrophe in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\'"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape apostrophe under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\'"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape 0 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\0"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape 0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\0"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape 0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\0"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape trailing backslash in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\"}}"#,
        rust: unparseable),
      ProbeCase(
        "invalid escape trailing backslash in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"a\"}"#, rust: unparseable),
      ProbeCase(
        "invalid escape trailing backslash under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"a\"}}"#,
        rust: unparseable),
    ])
  }

  /// Paired, unpaired and misordered surrogate escapes, in every position the
  /// Rust codec treats differently: a typed string, a skipped value, an
  /// envelope key, the id, the method, and under an unknown method. The
  /// developer's tests have no surrogate case, and a plant that never
  /// validated surrogates passed all of them.
  func testSurrogateEscapesMatchRustInEveryPosition() {
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "surrogate pair U+10000 in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud800\udc00"}}"#,
        rust: .accepted),
      ProbeCase(
        "surrogate pair U+10000 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud800\udc00"}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10000 in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud800\udc00":1}"#, rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10000 in envelope key",
        #"{"\ud800\udc00":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10000 in id string",
        #"{"jsonrpc":"2.0","id":"\ud800\udc00","method":"providers.list","params":{}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10000 in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud800\udc00","params":{}}"#, rust: methodNotFound),
      ProbeCase(
        "surrogate pair U+10000 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud800\udc00"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate pair U+10FFFF in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\udbff\udfff"}}"#,
        rust: .accepted),
      ProbeCase(
        "surrogate pair U+10FFFF in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\udbff\udfff"}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10FFFF in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\udbff\udfff":1}"#, rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10FFFF in envelope key",
        #"{"\udbff\udfff":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10FFFF in id string",
        #"{"jsonrpc":"2.0","id":"\udbff\udfff","method":"providers.list","params":{}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate pair U+10FFFF in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\udbff\udfff","params":{}}"#, rust: methodNotFound),
      ProbeCase(
        "surrogate pair U+10FFFF under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\udbff\udfff"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate pair mixed case in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\uD83d\uDe00"}}"#,
        rust: .accepted),
      ProbeCase(
        "surrogate pair mixed case in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\uD83d\uDe00"}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate pair mixed case in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\uD83d\uDe00":1}"#, rust: invalidParams),
      ProbeCase(
        "surrogate pair mixed case in envelope key",
        #"{"\uD83d\uDe00":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: invalidParams),
      ProbeCase(
        "surrogate pair mixed case in id string",
        #"{"jsonrpc":"2.0","id":"\uD83d\uDe00","method":"providers.list","params":{}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate pair mixed case in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\uD83d\uDe00","params":{}}"#, rust: methodNotFound),
      ProbeCase(
        "surrogate pair mixed case under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\uD83d\uDe00"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate high then non-low escape in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud83d\u0041"}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then non-low escape in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud83d\u0041"}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then non-low escape in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud83d\u0041":1}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then non-low escape in envelope key",
        #"{"\ud83d\u0041":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then non-low escape in id string",
        #"{"jsonrpc":"2.0","id":"\ud83d\u0041","method":"providers.list","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then non-low escape in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud83d\u0041","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then non-low escape under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud83d\u0041"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate high then high in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud83d\ud83d"}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then high in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud83d\ud83d"}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then high in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud83d\ud83d":1}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then high in envelope key",
        #"{"\ud83d\ud83d":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then high in id string",
        #"{"jsonrpc":"2.0","id":"\ud83d\ud83d","method":"providers.list","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then high in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud83d\ud83d","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then high under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud83d\ud83d"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate low alone in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ude00"}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate low alone in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ude00"}"#, rust: invalidParams),
      ProbeCase(
        "surrogate low alone in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ude00":1}"#, rust: unparseable),
      ProbeCase(
        "surrogate low alone in envelope key",
        #"{"\ude00":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate low alone in id string",
        #"{"jsonrpc":"2.0","id":"\ude00","method":"providers.list","params":{}}"#, rust: unparseable
      ),
      ProbeCase(
        "surrogate low alone in method", #"{"jsonrpc":"2.0","id":1,"method":"\ude00","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate low alone under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ude00"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate high at end in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud83d"}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high at end in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud83d"}"#, rust: invalidParams),
      ProbeCase(
        "surrogate high at end in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud83d":1}"#, rust: unparseable),
      ProbeCase(
        "surrogate high at end in envelope key",
        #"{"\ud83d":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high at end in id string",
        #"{"jsonrpc":"2.0","id":"\ud83d","method":"providers.list","params":{}}"#, rust: unparseable
      ),
      ProbeCase(
        "surrogate high at end in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud83d","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high at end under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud83d"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate high then literal emoji in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud83d\#u{1F600}"}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then literal emoji in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud83d\#u{1F600}"}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then literal emoji in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud83d\#u{1F600}":1}"#, rust: unparseable
      ),
      ProbeCase(
        "surrogate high then literal emoji in envelope key",
        #"{"\ud83d\#u{1F600}":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable
      ),
      ProbeCase(
        "surrogate high then literal emoji in id string",
        #"{"jsonrpc":"2.0","id":"\ud83d\#u{1F600}","method":"providers.list","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then literal emoji in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud83d\#u{1F600}","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then literal emoji under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud83d\#u{1F600}"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate high then literal a in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud83da"}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then literal a in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud83da"}"#, rust: invalidParams),
      ProbeCase(
        "surrogate high then literal a in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud83da":1}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then literal a in envelope key",
        #"{"\ud83da":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then literal a in id string",
        #"{"jsonrpc":"2.0","id":"\ud83da","method":"providers.list","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then literal a in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud83da","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then literal a under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud83da"}}"#,
        rust: methodNotFound),
      ProbeCase(
        "surrogate high then escaped low with uppercase U in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud83d\Ude00"}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then escaped low with uppercase U in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud83d\Ude00"}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then escaped low with uppercase U in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud83d\Ude00":1}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then escaped low with uppercase U in envelope key",
        #"{"\ud83d\Ude00":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then escaped low with uppercase U in id string",
        #"{"jsonrpc":"2.0","id":"\ud83d\Ude00","method":"providers.list","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then escaped low with uppercase U in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud83d\Ude00","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then escaped low with uppercase U under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud83d\Ude00"}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then backslash n in client_name",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\ud83d\n"}}"#,
        rust: invalidParams),
      ProbeCase(
        "surrogate high then backslash n in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":"\ud83d\n"}"#, rust: invalidParams),
      ProbeCase(
        "surrogate high then backslash n in unknown key",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"\ud83d\n":1}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then backslash n in envelope key",
        #"{"\ud83d\n":1,"jsonrpc":"2.0","method":"goodbye","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then backslash n in id string",
        #"{"jsonrpc":"2.0","id":"\ud83d\n","method":"providers.list","params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "surrogate high then backslash n in method",
        #"{"jsonrpc":"2.0","id":1,"method":"\ud83d\n","params":{}}"#, rust: unparseable),
      ProbeCase(
        "surrogate high then backslash n under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":"\ud83d\n"}}"#,
        rust: methodNotFound),
    ])
  }

  /// Numbers at every lexical edge, as a bounded integer, as the id, in a
  /// skipped value, under an unknown method and as the method.
  func testNumbersAtEveryLexicalEdgeMatchRustInEveryPosition() {
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "number 0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0 as id", #"{"jsonrpc":"2.0","id":0,"method":"things.list","params":{"limit":1}}"#,
        rust: .accepted),
      ProbeCase(
        "number 0 in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":0}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 0 as method", #"{"jsonrpc":"2.0","id":1,"method":0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number -0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -0 as id",
        #"{"jsonrpc":"2.0","id":-0,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -0 in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-0}"#,
        rust: invalidParams),
      ProbeCase(
        "number -0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number -0 as method", #"{"jsonrpc":"2.0","id":1,"method":-0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 00 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":00}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 00 as id",
        #"{"jsonrpc":"2.0","id":00,"method":"things.list","params":{"limit":1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 00 in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":00}"#,
        rust: unparseable),
      ProbeCase(
        "number 00 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":00}}"#, rust: unparseable),
      ProbeCase(
        "number 00 as method", #"{"jsonrpc":"2.0","id":1,"method":00,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number -00 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-00}}"#,
        rust: unparseable),
      ProbeCase(
        "number -00 as id",
        #"{"jsonrpc":"2.0","id":-00,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number -00 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-00}"#, rust: unparseable),
      ProbeCase(
        "number -00 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-00}}"#, rust: unparseable
      ),
      ProbeCase(
        "number -00 as method", #"{"jsonrpc":"2.0","id":1,"method":-00,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 0.0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":0.0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0.0 as id",
        #"{"jsonrpc":"2.0","id":0.0,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0.0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":0.0}"#, rust: invalidParams),
      ProbeCase(
        "number 0.0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":0.0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 0.0 as method", #"{"jsonrpc":"2.0","id":1,"method":0.0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number -0.0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-0.0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -0.0 as id",
        #"{"jsonrpc":"2.0","id":-0.0,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -0.0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-0.0}"#, rust: invalidParams),
      ProbeCase(
        "number -0.0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-0.0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number -0.0 as method", #"{"jsonrpc":"2.0","id":1,"method":-0.0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 0e0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":0e0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0e0 as id",
        #"{"jsonrpc":"2.0","id":0e0,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0e0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":0e0}"#, rust: invalidParams),
      ProbeCase(
        "number 0e0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":0e0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 0e0 as method", #"{"jsonrpc":"2.0","id":1,"method":0e0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 0E+0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":0E+0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0E+0 as id",
        #"{"jsonrpc":"2.0","id":0E+0,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0E+0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":0E+0}"#, rust: invalidParams),
      ProbeCase(
        "number 0E+0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":0E+0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 0E+0 as method", #"{"jsonrpc":"2.0","id":1,"method":0E+0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1e-0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e-0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1e-0 as id",
        #"{"jsonrpc":"2.0","id":1e-0,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1e-0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e-0}"#, rust: invalidParams),
      ProbeCase(
        "number 1e-0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e-0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1e-0 as method", #"{"jsonrpc":"2.0","id":1,"method":1e-0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1. as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1.}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1. as id",
        #"{"jsonrpc":"2.0","id":1.,"method":"things.list","params":{"limit":1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1. in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1.}"#,
        rust: unparseable),
      ProbeCase(
        "number 1. under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1.}}"#, rust: unparseable),
      ProbeCase(
        "number 1. as method", #"{"jsonrpc":"2.0","id":1,"method":1.,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number .1 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":.1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number .1 as id",
        #"{"jsonrpc":"2.0","id":.1,"method":"things.list","params":{"limit":1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number .1 in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":.1}"#,
        rust: unparseable),
      ProbeCase(
        "number .1 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":.1}}"#, rust: unparseable),
      ProbeCase(
        "number .1 as method", #"{"jsonrpc":"2.0","id":1,"method":.1,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number - as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-}}"#, rust: unparseable),
      ProbeCase(
        "number - as id", #"{"jsonrpc":"2.0","id":-,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number - in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-}"#,
        rust: unparseable),
      ProbeCase(
        "number - under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-}}"#, rust: unparseable),
      ProbeCase(
        "number - as method", #"{"jsonrpc":"2.0","id":1,"method":-,"params":{}}"#, rust: unparseable
      ),
      ProbeCase(
        "number -a as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-a}}"#, rust: unparseable
      ),
      ProbeCase(
        "number -a as id",
        #"{"jsonrpc":"2.0","id":-a,"method":"things.list","params":{"limit":1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number -a in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-a}"#,
        rust: unparseable),
      ProbeCase(
        "number -a under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-a}}"#, rust: unparseable),
      ProbeCase(
        "number -a as method", #"{"jsonrpc":"2.0","id":1,"method":-a,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number +1 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":+1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number +1 as id",
        #"{"jsonrpc":"2.0","id":+1,"method":"things.list","params":{"limit":1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number +1 in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":+1}"#,
        rust: unparseable),
      ProbeCase(
        "number +1 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":+1}}"#, rust: unparseable),
      ProbeCase(
        "number +1 as method", #"{"jsonrpc":"2.0","id":1,"method":+1,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1e as id",
        #"{"jsonrpc":"2.0","id":1e,"method":"things.list","params":{"limit":1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1e in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e}}"#, rust: unparseable),
      ProbeCase(
        "number 1e as method", #"{"jsonrpc":"2.0","id":1,"method":1e,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e+ as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e+}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e+ as id",
        #"{"jsonrpc":"2.0","id":1e+,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e+ in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e+}"#, rust: unparseable),
      ProbeCase(
        "number 1e+ under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e+}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1e+ as method", #"{"jsonrpc":"2.0","id":1,"method":1e+,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e- as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e-}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e- as id",
        #"{"jsonrpc":"2.0","id":1e-,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e- in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e-}"#, rust: unparseable),
      ProbeCase(
        "number 1e- under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e-}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1e- as method", #"{"jsonrpc":"2.0","id":1,"method":1e-,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1E5 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1E5}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1E5 as id",
        #"{"jsonrpc":"2.0","id":1E5,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1E5 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1E5}"#, rust: invalidParams),
      ProbeCase(
        "number 1E5 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1E5}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1E5 as method", #"{"jsonrpc":"2.0","id":1,"method":1E5,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 9007199254740991 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":9007199254740991}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 9007199254740991 as id",
        #"{"jsonrpc":"2.0","id":9007199254740991,"method":"things.list","params":{"limit":1}}"#,
        rust: .accepted),
      ProbeCase(
        "number 9007199254740991 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":9007199254740991}"#,
        rust: invalidParams),
      ProbeCase(
        "number 9007199254740991 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":9007199254740991}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 9007199254740991 as method",
        #"{"jsonrpc":"2.0","id":1,"method":9007199254740991,"params":{}}"#, rust: invalidRequest),
      ProbeCase(
        "number 9007199254740992 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":9007199254740992}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 9007199254740992 as id",
        #"{"jsonrpc":"2.0","id":9007199254740992,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 9007199254740992 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":9007199254740992}"#,
        rust: invalidParams),
      ProbeCase(
        "number 9007199254740992 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":9007199254740992}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 9007199254740992 as method",
        #"{"jsonrpc":"2.0","id":1,"method":9007199254740992,"params":{}}"#, rust: invalidRequest),
      ProbeCase(
        "number 18446744073709551615 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":18446744073709551615}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 18446744073709551615 as id",
        #"{"jsonrpc":"2.0","id":18446744073709551615,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 18446744073709551615 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":18446744073709551615}"#,
        rust: invalidParams),
      ProbeCase(
        "number 18446744073709551615 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":18446744073709551615}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 18446744073709551615 as method",
        #"{"jsonrpc":"2.0","id":1,"method":18446744073709551615,"params":{}}"#, rust: invalidRequest
      ),
      ProbeCase(
        "number 18446744073709551616 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":18446744073709551616}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 18446744073709551616 as id",
        #"{"jsonrpc":"2.0","id":18446744073709551616,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 18446744073709551616 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":18446744073709551616}"#,
        rust: invalidParams),
      ProbeCase(
        "number 18446744073709551616 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":18446744073709551616}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 18446744073709551616 as method",
        #"{"jsonrpc":"2.0","id":1,"method":18446744073709551616,"params":{}}"#, rust: invalidRequest
      ),
      ProbeCase(
        "number -9223372036854775808 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-9223372036854775808}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -9223372036854775808 as id",
        #"{"jsonrpc":"2.0","id":-9223372036854775808,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -9223372036854775808 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-9223372036854775808}"#,
        rust: invalidParams),
      ProbeCase(
        "number -9223372036854775808 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-9223372036854775808}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number -9223372036854775808 as method",
        #"{"jsonrpc":"2.0","id":1,"method":-9223372036854775808,"params":{}}"#, rust: invalidRequest
      ),
      ProbeCase(
        "number -9223372036854775809 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-9223372036854775809}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -9223372036854775809 as id",
        #"{"jsonrpc":"2.0","id":-9223372036854775809,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -9223372036854775809 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-9223372036854775809}"#,
        rust: invalidParams),
      ProbeCase(
        "number -9223372036854775809 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-9223372036854775809}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number -9223372036854775809 as method",
        #"{"jsonrpc":"2.0","id":1,"method":-9223372036854775809,"params":{}}"#, rust: invalidRequest
      ),
      ProbeCase(
        "number 1e308 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e308}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1e308 as id",
        #"{"jsonrpc":"2.0","id":1e308,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1e308 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e308}"#, rust: invalidParams),
      ProbeCase(
        "number 1e308 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e308}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1e308 as method", #"{"jsonrpc":"2.0","id":1,"method":1e308,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1e309 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e309}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1e309 as id",
        #"{"jsonrpc":"2.0","id":1e309,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e309 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e309}"#, rust: invalidParams),
      ProbeCase(
        "number 1e309 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e309}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1e309 as method", #"{"jsonrpc":"2.0","id":1,"method":1e309,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number -1e309 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-1e309}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -1e309 as id",
        #"{"jsonrpc":"2.0","id":-1e309,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number -1e309 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-1e309}"#, rust: invalidParams),
      ProbeCase(
        "number -1e309 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-1e309}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number -1e309 as method", #"{"jsonrpc":"2.0","id":1,"method":-1e309,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e-400 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e-400}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1e-400 as id",
        #"{"jsonrpc":"2.0","id":1e-400,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1e-400 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e-400}"#, rust: invalidParams),
      ProbeCase(
        "number 1e-400 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e-400}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1e-400 as method", #"{"jsonrpc":"2.0","id":1,"method":1e-400,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1111111111111111111111111111111111111111 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1111111111111111111111111111111111111111 as id",
        #"{"jsonrpc":"2.0","id":1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1111111111111111111111111111111111111111 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1111111111111111111111111111111111111111 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1111111111111111111111111111111111111111 as method",
        #"{"jsonrpc":"2.0","id":1,"method":1111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111111,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1000000000000000000000000000000000000000 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1000000000000000000000000000000000000000 as id",
        #"{"jsonrpc":"2.0","id":10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1000000000000000000000000000000000000000 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1000000000000000000000000000000000000000 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1000000000000000000000000000000000000000 as method",
        #"{"jsonrpc":"2.0","id":1,"method":10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 0.00000000000000000000000000000000000000 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":0.00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0.00000000000000000000000000000000000000 as id",
        #"{"jsonrpc":"2.0","id":0.00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0.00000000000000000000000000000000000000 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":0.00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001}"#,
        rust: invalidParams),
      ProbeCase(
        "number 0.00000000000000000000000000000000000000 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":0.00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 0.00000000000000000000000000000000000000 as method",
        #"{"jsonrpc":"2.0","id":1,"method":0.00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 0x1 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":0x1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 0x1 as id",
        #"{"jsonrpc":"2.0","id":0x1,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 0x1 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":0x1}"#, rust: unparseable),
      ProbeCase(
        "number 0x1 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":0x1}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 0x1 as method", #"{"jsonrpc":"2.0","id":1,"method":0x1,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number Infinity as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":Infinity}}"#,
        rust: unparseable),
      ProbeCase(
        "number Infinity as id",
        #"{"jsonrpc":"2.0","id":Infinity,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number Infinity in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":Infinity}"#, rust: unparseable),
      ProbeCase(
        "number Infinity under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":Infinity}}"#,
        rust: unparseable),
      ProbeCase(
        "number Infinity as method", #"{"jsonrpc":"2.0","id":1,"method":Infinity,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number -Infinity as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-Infinity}}"#,
        rust: unparseable),
      ProbeCase(
        "number -Infinity as id",
        #"{"jsonrpc":"2.0","id":-Infinity,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number -Infinity in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-Infinity}"#, rust: unparseable),
      ProbeCase(
        "number -Infinity under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-Infinity}}"#,
        rust: unparseable),
      ProbeCase(
        "number -Infinity as method", #"{"jsonrpc":"2.0","id":1,"method":-Infinity,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number NaN as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":NaN}}"#,
        rust: unparseable),
      ProbeCase(
        "number NaN as id",
        #"{"jsonrpc":"2.0","id":NaN,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number NaN in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":NaN}"#, rust: unparseable),
      ProbeCase(
        "number NaN under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":NaN}}"#, rust: unparseable
      ),
      ProbeCase(
        "number NaN as method", #"{"jsonrpc":"2.0","id":1,"method":NaN,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1_0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1_0}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1_0 as id",
        #"{"jsonrpc":"2.0","id":1_0,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1_0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1_0}"#, rust: unparseable),
      ProbeCase(
        "number 1_0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1_0}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1_0 as method", #"{"jsonrpc":"2.0","id":1,"method":1_0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 01.5 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":01.5}}"#,
        rust: unparseable),
      ProbeCase(
        "number 01.5 as id",
        #"{"jsonrpc":"2.0","id":01.5,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 01.5 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":01.5}"#, rust: unparseable),
      ProbeCase(
        "number 01.5 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":01.5}}"#,
        rust: unparseable),
      ProbeCase(
        "number 01.5 as method", #"{"jsonrpc":"2.0","id":1,"method":01.5,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.5e as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1.5e}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.5e as id",
        #"{"jsonrpc":"2.0","id":1.5e,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.5e in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1.5e}"#, rust: unparseable),
      ProbeCase(
        "number 1.5e under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1.5e}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.5e as method", #"{"jsonrpc":"2.0","id":1,"method":1.5e,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.e5 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1.e5}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.e5 as id",
        #"{"jsonrpc":"2.0","id":1.e5,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.e5 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1.e5}"#, rust: unparseable),
      ProbeCase(
        "number 1.e5 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1.e5}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.e5 as method", #"{"jsonrpc":"2.0","id":1,"method":1.e5,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 2e0 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":2e0}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 2e0 as id",
        #"{"jsonrpc":"2.0","id":2e0,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 2e0 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":2e0}"#, rust: invalidParams),
      ProbeCase(
        "number 2e0 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":2e0}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 2e0 as method", #"{"jsonrpc":"2.0","id":1,"method":2e0,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 20e-1 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":20e-1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 20e-1 as id",
        #"{"jsonrpc":"2.0","id":20e-1,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 20e-1 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":20e-1}"#, rust: invalidParams),
      ProbeCase(
        "number 20e-1 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":20e-1}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 20e-1 as method", #"{"jsonrpc":"2.0","id":1,"method":20e-1,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1.5 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1.5}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1.5 as id",
        #"{"jsonrpc":"2.0","id":1.5,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1.5 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1.5}"#, rust: invalidParams),
      ProbeCase(
        "number 1.5 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1.5}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1.5 as method", #"{"jsonrpc":"2.0","id":1,"method":1.5,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number -1 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -1 as id",
        #"{"jsonrpc":"2.0","id":-1,"method":"things.list","params":{"limit":1}}"#,
        rust: invalidParams),
      ProbeCase(
        "number -1 in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-1}"#,
        rust: invalidParams),
      ProbeCase(
        "number -1 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-1}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number -1 as method", #"{"jsonrpc":"2.0","id":1,"method":-1,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 5 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":5}}"#, rust: .accepted),
      ProbeCase(
        "number 5 as id", #"{"jsonrpc":"2.0","id":5,"method":"things.list","params":{"limit":1}}"#,
        rust: .accepted),
      ProbeCase(
        "number 5 in unknown value", #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":5}"#,
        rust: invalidParams),
      ProbeCase(
        "number 5 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":5}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 5 as method", #"{"jsonrpc":"2.0","id":1,"method":5,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1000 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1000}}"#, rust: .accepted
      ),
      ProbeCase(
        "number 1000 as id",
        #"{"jsonrpc":"2.0","id":1000,"method":"things.list","params":{"limit":1}}"#, rust: .accepted
      ),
      ProbeCase(
        "number 1000 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1000}"#, rust: invalidParams),
      ProbeCase(
        "number 1000 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1000}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1000 as method", #"{"jsonrpc":"2.0","id":1,"method":1000,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1001 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1001}}"#,
        rust: invalidParams),
      ProbeCase(
        "number 1001 as id",
        #"{"jsonrpc":"2.0","id":1001,"method":"things.list","params":{"limit":1}}"#, rust: .accepted
      ),
      ProbeCase(
        "number 1001 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1001}"#, rust: invalidParams),
      ProbeCase(
        "number 1001 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1001}}"#,
        rust: methodNotFound),
      ProbeCase(
        "number 1001 as method", #"{"jsonrpc":"2.0","id":1,"method":1001,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number double minus 1 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":-\#u{2D}1}}"#,
        rust: unparseable),
      ProbeCase(
        "number double minus 1 as id",
        #"{"jsonrpc":"2.0","id":-\#u{2D}1,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number double minus 1 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":-\#u{2D}1}"#, rust: unparseable),
      ProbeCase(
        "number double minus 1 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":-\#u{2D}1}}"#,
        rust: unparseable
      ),
      ProbeCase(
        "number double minus 1 as method",
        #"{"jsonrpc":"2.0","id":1,"method":-\#u{2D}1,"params":{}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e1e1 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1e1e1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e1e1 as id",
        #"{"jsonrpc":"2.0","id":1e1e1,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e1e1 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1e1e1}"#, rust: unparseable),
      ProbeCase(
        "number 1e1e1 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1e1e1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1e1e1 as method", #"{"jsonrpc":"2.0","id":1,"method":1e1e1,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1.2.3 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1.2.3}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.2.3 as id",
        #"{"jsonrpc":"2.0","id":1.2.3,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.2.3 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1.2.3}"#, rust: unparseable),
      ProbeCase(
        "number 1.2.3 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1.2.3}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1.2.3 as method", #"{"jsonrpc":"2.0","id":1,"method":1.2.3,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "number 1 2 as limit",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1 2}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1 2 as id",
        #"{"jsonrpc":"2.0","id":1 2,"method":"things.list","params":{"limit":1}}"#,
        rust: unparseable),
      ProbeCase(
        "number 1 2 in unknown value",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"zz":1 2}"#, rust: unparseable),
      ProbeCase(
        "number 1 2 under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"zz":1 2}}"#, rust: unparseable
      ),
      ProbeCase(
        "number 1 2 as method", #"{"jsonrpc":"2.0","id":1,"method":1 2,"params":{}}"#,
        rust: invalidRequest),
    ])
  }

  /// Keys repeated under an escaped spelling are still repeated, at the
  /// envelope and below it; repeats among envelope errors and syntax errors
  /// are reported in the order serde_json meets them. The developer's
  /// escaped-key assertion repeats its plain line unchanged, and a plant that
  /// compared keys as written passed every developer test.
  func testKeysRepeatedUnderAnEscapedSpellingAndEnvelopeOrderMatchRust() {
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "dup limit escaped",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"limit":1,"\u006cimit":2}}"#,
        rust: invalidParams),
      ProbeCase(
        "dup limit escaped uppercase hex",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"\u006Cimit":1,"limit":2}}"#,
        rust: invalidParams),
      ProbeCase(
        "dup limit both escaped differently",
        #"{"jsonrpc":"2.0","id":2,"method":"things.list","params":{"\u006cimit":1,"l\u0069mit":2}}"#,
        rust: invalidParams),
      ProbeCase(
        "dup id escaped",
        #"{"jsonrpc":"2.0","id":1,"\u0069d":2,"method":"providers.list","params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup method escaped",
        #"{"jsonrpc":"2.0","id":1,"method":"providers.list","m\u0065thod":"providers.list","params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup result escaped",
        #"{"jsonrpc":"2.0","id":8,"result":{"method":"changes.subscribe"},"r\u0065sult":{"method":"changes.subscribe"}}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup error escaped",
        #"{"jsonrpc":"2.0","id":8,"error":{"code":1,"message":"m"},"\u0065rror":{"code":1,"message":"m"}}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup jsonrpc escaped",
        #"{"jsonrpc":"2.0","j\u0073onrpc":"2.0","id":7,"method":"providers.list","params":{}}"#,
        rust: invalidParams),
      ProbeCase(
        "dup params escaped",
        #"{"jsonrpc":"2.0","id":7,"method":"providers.list","params":{},"p\u0061rams":{}}"#,
        rust: invalidParams),
      ProbeCase(
        "dup discriminator escaped",
        #"{"jsonrpc":"2.0","method":"provider.status","params":{"status":{"state":"healthy","st\u0061te":"healthy"}}}"#,
        rust: invalidParams),
      ProbeCase(
        "dup key solidus escaped (unknown)",
        #"{"jsonrpc":"2.0","method":"goodbye","params":{},"a/b":1,"a\/b":2}"#, rust: invalidParams),
      ProbeCase(
        "dup key under unknown method escaped",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"a":1,"\u0061":2}}"#,
        rust: methodNotFound),
      ProbeCase(
        "dup key pair escape vs literal emoji under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"\ud83d\ude00":1,"\#u{1F600}":2}}"#,
        rust: methodNotFound),
      ProbeCase(
        "dup key NFC vs NFD under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"\#u{E9}":1,"e\#u{301}":2}}"#,
        rust: methodNotFound),
      ProbeCase(
        "dup key lone surrogate case differs under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"\ud800":1,"\uD800":2}}"#,
        rust: methodNotFound),
      ProbeCase(
        "dup key lone surrogate same under unknown method",
        #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"\ud800":1,"\ud800":2}}"#,
        rust: methodNotFound),
      ProbeCase(
        "dup id where first is null",
        #"{"jsonrpc":"2.0","id":null,"id":1,"method":"providers.list","params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup result where first null",
        #"{"jsonrpc":"2.0","id":8,"result":null,"result":{"method":"changes.subscribe"}}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup id then syntax error",
        #"{"jsonrpc":"2.0","id":1,"id":2,"method":"providers.list","params":{"a":01}}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup in params then dup id",
        #"{"jsonrpc":"2.0","method":"providers.list","params":{"a":1,"a":2},"id":1,"id":2}"#,
        rust: invalidRequest),
      ProbeCase(
        "dup id inside id object",
        #"{"jsonrpc":"2.0","id":{"a":1,"a":2},"method":"providers.list","params":{}}"#,
        rust: invalidParams),
      ProbeCase(
        "dup method then method not string",
        #"{"jsonrpc":"2.0","id":1,"method":"providers.list","method":5,"params":{}}"#,
        rust: invalidRequest),
      ProbeCase(
        "method object with trailing comma",
        #"{"jsonrpc":"2.0","id":1,"method":{"a":1,},"params":{}}"#, rust: invalidRequest),
      ProbeCase(
        "method array truncated", #"{"jsonrpc":"2.0","id":1,"method":["#, rust: invalidRequest),
      ProbeCase(
        "method true", #"{"jsonrpc":"2.0","id":1,"method":true,"params":{}}"#, rust: invalidRequest),
      ProbeCase(
        "method tru", #"{"jsonrpc":"2.0","id":1,"method":tru,"params":{}}"#, rust: unparseable),
      ProbeCase(
        "method null with result",
        #"{"jsonrpc":"2.0","id":8,"method":null,"result":{"method":"changes.subscribe"}}"#,
        rust: invalidParams),
      ProbeCase(
        "method null with result null", #"{"jsonrpc":"2.0","id":8,"method":null,"result":null}"#,
        rust: invalidRequest),
    ])
  }

  /// Values the round trip check must keep: noncharacters, both Unicode
  /// normal forms, an escaped NUL, integers at their maximum, booleans that
  /// NSNumber could confuse with integers, and empty containers spelt with
  /// whitespace.
  func testValuesThatMustSurviveTheRoundTripMatchRust() {
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "client_name with U+FFFF raw",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"a\#u{FFFF}b"}}"#,
        rust: .accepted),
      ProbeCase(
        "client_name NFD",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"e\#u{301}"}}"#,
        rust: .accepted),
      ProbeCase(
        "client_name NFC",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\#u{E9}"}}"#,
        rust: .accepted),
      ProbeCase(
        "client_name escaped NUL only",
        #"{"jsonrpc":"2.0","id":1,"method":"hello","params":{"role":"consumer","protocol":{"major":0,"minor":1},"client_name":"\u0000"}}"#,
        rust: .accepted),
      ProbeCase(
        "process_id max",
        #"{"jsonrpc":"2.0","id":1,"result":{"method":"things.get","thing":{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":{"state":"focusable"},"anchors":{"process_id":4294967295,"window_number":9007199254740991}}}}}"#,
        rust: .accepted),
      ProbeCase(
        "bool true where integer 1 round trip",
        #"{"jsonrpc":"2.0","method":"provider.snapshot","params":{"part":1,"last":true,"things":[]}}"#,
        rust: .accepted),
      ProbeCase(
        "searchable false",
        #"{"jsonrpc":"2.0","id":1,"result":{"method":"things.get","thing":{"id":"x","provider":"p","details":{"title":"t","kind":"k","application":{"bundle_identifier":"b","display_name":"d"},"focusable":{"state":"focusable"},"metadata":[{"name":"n","value":"v","searchable":false}]}}}}"#,
        rust: .accepted),
      ProbeCase(
        "empty params with whitespace", #"{"jsonrpc":"2.0","method":"goodbye","params":{ }}"#,
        rust: .accepted),
      ProbeCase(
        "empty arrays",
        #"{"jsonrpc":"2.0","id":1,"result":{"method":"hello","protocol":{"major":0,"minor":1},"session":{"role":"consumer"},"operations":[ ],"filter_fields":[],"kinds":[]}}"#,
        rust: .accepted),
      ProbeCase(
        "failure id null with data",
        #"{"jsonrpc":"2.0","id":null,"error":{"code":-32000,"message":"m","data":{"reason":"oversized"}}}"#,
        rust: .accepted),
    ])
  }

  private func nested(_ depth: Int) -> String {
    String(repeating: "[", count: depth) + String(repeating: "]", count: depth)
  }

  private func goodbye(with member: String) -> String {
    String(ProbeTemplate.goodbye.dropLast()) + "," + member + "}"
  }

  private func unknownMethod(with member: String) -> String {
    #"{"jsonrpc":"2.0","id":3,"method":"things.delete","params":{"# + member + "}}"
  }

  private func providersList(id idJSON: String) -> String {
    #"{"jsonrpc":"2.0","id":"# + idJSON + #","method":"providers.list","params":{}}"#
  }

  /// Up to a total depth of 512 the two codecs agree; an unclosed nest of a
  /// million brackets is refused without exhausting the stack.
  func testNestingUpToTheBoundMatchesRust() {
    let deepObject =
      String(repeating: #"{"a":"#, count: 510) + "{}" + String(repeating: "}", count: 510)
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "nest arrays in unknown value 126 (total depth 127)",
        goodbye(with: #""zz":"# + nested(126)), rust: invalidParams),
      ProbeCase(
        "nest arrays in unknown value 511 (total depth 512)",
        goodbye(with: #""zz":"# + nested(511)), rust: invalidParams),
      ProbeCase(
        "nest objects in unknown value 511", goodbye(with: #""zz":"# + deepObject),
        rust: invalidParams),
      ProbeCase(
        "nest arrays in known field 510", ProbeTemplate.thingsList(id: "2", limit: nested(510)),
        rust: invalidParams),
      ProbeCase(
        "nest arrays under unknown method 510", unknownMethod(with: #""zz":"# + nested(510)),
        rust: methodNotFound),
      ProbeCase("nest arrays in id 126", providersList(id: nested(126)), rust: invalidParams),
      ProbeCase("nest top-level array 512", nested(512), rust: invalidRequest),
      ProbeCase(
        "nest unclosed 1000000", String(repeating: "[", count: 1_000_000), rust: unparseable),
      ProbeCase(
        "nest unclosed objects 100000", String(repeating: #"{"a":"#, count: 100_000),
        rust: unparseable),
      ProbeCase(
        "nest unclosed in unknown value 1000000",
        String(ProbeTemplate.goodbye.dropLast()) + #","zz":"#
          + String(repeating: "[", count: 1_000_000), rust: unparseable),
    ])
  }

  /// The bound itself: a total depth of 512 is parsed and 513 is not. A plant
  /// moving the bound by one passed every other test.
  func testTheNestingBoundIsExactly512() {
    XCTAssertEqual(ProbeSupport.verdict(of: goodbye(with: #""zz":"# + nested(511))), invalidParams)
    XCTAssertEqual(ProbeSupport.verdict(of: goodbye(with: #""zz":"# + nested(512))), unparseable)
    XCTAssertEqual(ProbeSupport.verdict(of: nested(512)), invalidRequest)
    XCTAssertEqual(ProbeSupport.verdict(of: nested(513)), unparseable)
  }

  /// Deep nesting is refused by both codecs with a different JSON-RPC error,
  /// a known difference recorded in shared/protocol/README.md. Each line here
  /// was refused by the Rust codec (its codes are in the comments, not
  /// asserted); this asserts Swift refuses it with the documented code:
  /// -32602 for an id nested 127 levels or more within the bound (Rust says
  /// -32700 from 127, its recursion limit of 128 counting the message), and
  /// -32700 past a total depth of 512 (Rust says -32602, -32601 or -32600).
  func testDeepNestingIsRefusedWithTheDocumentedSwiftCodes() {
    let cases: [(name: String, line: String, documentedSwiftVerdict: ProbeVerdict)] = [
      // Rust: -32700.
      ("nest arrays in id 127", providersList(id: nested(127)), invalidParams),
      ("nest arrays in id 511", providersList(id: nested(511)), invalidParams),
      // Rust: -32602.
      ("nest arrays in unknown value 512", goodbye(with: #""zz":"# + nested(512)), unparseable),
      ("deeply nested unknown value 600", goodbye(with: #""zz":"# + nested(600)), unparseable),
      // Rust: -32601.
      (
        "nest arrays under unknown method 512", unknownMethod(with: #""zz":"# + nested(512)),
        unparseable
      ),
      // Rust: -32600.
      ("nest top-level array 513", nested(513), unparseable),
    ]
    for probe in cases {
      XCTAssertEqual(ProbeSupport.verdict(of: probe.line), probe.documentedSwiftVerdict, probe.name)
    }
  }

  /// Strings and keys of megabytes, all escapes or all surrogates, and objects
  /// of two hundred thousand keys, refused as Rust refuses them. Each takes
  /// under 0.2 seconds in a release build.
  func testLongStringsAndKeysMatchRust() {
    let room = maximumMessageBytes - 100
    func skipped(_ text: String) -> String { goodbye(with: #""zz":""# + text + "\"") }
    let manyKeys = (0..<200_000).map { index in "\"k\(index)\":\(index)" }
    ProbeSupport.assertSwiftAgreesWithRust([
      ProbeCase(
        "long string 4 MiB in unknown value", skipped(String(repeating: "a", count: room)),
        rust: invalidParams),
      ProbeCase(
        "long string of escapes in unknown value",
        skipped(String(repeating: #"\n"#, count: room / 2)), rust: invalidParams),
      ProbeCase(
        "long string of pair escapes in unknown value",
        skipped(String(repeating: #"😀"#, count: room / 12)), rust: invalidParams),
      ProbeCase(
        "long string of lone surrogates in unknown value",
        skipped(String(repeating: #"\ud800"#, count: room / 6)), rust: invalidParams),
      ProbeCase(
        "long key 1 MiB", goodbye(with: "\"" + String(repeating: "k", count: 1 << 20) + "\":1"),
        rust: invalidParams),
      ProbeCase(
        "many keys in unknown value",
        goodbye(with: #""zz":{"# + manyKeys.joined(separator: ",") + "}"), rust: invalidParams),
      ProbeCase(
        "many repeated keys in unknown value",
        goodbye(with: #""zz":{"# + ProbeTemplate.repeated(#""k":1"#, count: 200_000) + "}"),
        rust: invalidParams),
    ])
  }
}

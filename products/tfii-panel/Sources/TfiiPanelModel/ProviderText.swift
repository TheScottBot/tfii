// Text a provider or the daemon supplies, made safe to show. Control
// characters are removed, because a title or a reason holding escape
// sequences or line breaks could otherwise rewrite or break the line it is
// shown in; so are the characters that disguise text without being
// controls, as the command line strips them (section 12): a right to left
// override makes `gnp.exe` read as `exe.png`, a line separator breaks a one
// line label, and a zero width character makes two titles look the same.
// Each is removed, not replaced, as section 12 asks.

public enum ProviderText {
  /// The disguising characters, exactly `DISGUISING_CHARACTERS` in
  /// products/tfii-cli/src/terminal_text.rs: the Arabic letter mark; zero
  /// width spaces, joiners and directional marks; line and paragraph
  /// separators and the directional embeddings and overrides; the word
  /// joiner, invisible operators and directional isolates; and the byte
  /// order mark. `ProviderTextTests` reads that table, so the two cannot
  /// drift apart before they share one source.
  public static let disguisingCharacters: [ClosedRange<UInt32>] = [
    0x061C...0x061C,
    0x200B...0x200F,
    0x2028...0x202E,
    0x2060...0x2069,
    0xFEFF...0xFEFF,
  ]

  public static func displayable(_ text: String) -> String {
    String(
      String.UnicodeScalarView(
        text.unicodeScalars.filter { scalar in
          scalar.properties.generalCategory != .control
            && !disguisingCharacters.contains { range in range.contains(scalar.value) }
        }))
  }
}

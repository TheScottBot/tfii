// Text a provider or the daemon supplies, made safe to show by the one rule
// the command line and the macOS provider use (section 12):
// shared/rust/tfii-displayable-text, whose crate documentation states it in
// full, reached through the C ABI of tfii-drawn-panel-ffi as the Windows
// panel reaches it, so the rule and its Unicode tables live in one place.
// Control characters and the disguising characters are removed wherever
// they stand: a right to left override makes `gnp.exe` read as `exe.png`, a
// line separator breaks a one line label, a zero width character makes two
// titles look the same, and tag characters can carry a whole hidden text.
// Joiners stay only between two visible characters that are not ASCII, and a
// variation selector only directly after a base Unicode registers it for, so
// joined emoji and Persian or Indic words are shown whole and selectors
// cannot carry hidden bytes. Each character is removed, not replaced, as
// section 12 asks.

import CTfiiDrawnPanelFFI

// The Rust library of this build's profile, so a release app never carries
// the debug library (scripts/check-release-link.sh).
#if DEBUG
  import CTfiiDrawnPanelFFIDebugLink
#else
  import CTfiiDrawnPanelFFIReleaseLink
#endif

public enum ProviderText {
  /// `text` as it may be shown. The rule only removes characters, so a
  /// destination as long as the text always holds the result. Should the
  /// library ever refuse, nothing is shown rather than text it has not
  /// checked.
  public static func displayable(_ text: String) -> String {
    let source = Array(text.utf8)
    if source.isEmpty {
      return ""
    }
    var destination = [UInt8](repeating: 0, count: source.count)
    var writtenLength = 0
    let status = source.withUnsafeBufferPointer { sourceBytes in
      destination.withUnsafeMutableBufferPointer { destinationBytes in
        tfii_displayable_text(
          sourceBytes.baseAddress, sourceBytes.count, destinationBytes.baseAddress,
          destinationBytes.count, &writtenLength)
      }
    }
    guard status == TFII_DISPLAYABLE_TEXT_OK, writtenLength <= destination.count else {
      return ""
    }
    return String(decoding: destination[..<writtenLength], as: UTF8.self)
  }
}

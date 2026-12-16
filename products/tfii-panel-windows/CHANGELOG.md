# Changelog: tfii-panel-windows

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

No tag yet.

- The part of the Windows panel that needs no window (T12a): the protocol
  types generated in C# from the schema at protocol 0.2, the line codec, the
  view model, the summon triggers with the Right Shift double tap detector,
  the Windows clash table and hot key registration, the theme loader and
  contrast check over the shared theme files, and the daemon client over the
  named pipe with lending before focus. The Win32 calls are behind small
  interfaces, with thin implementations; lending and the displayable text
  rule are called through `tfii-drawn-panel-ffi`'s C ABI.
- Shared code: `tfii-csharp-codegen` (new); `tfii-drawn-panel-ffi` gains
  `tfii_lend_foreground` and `tfii_displayable_text`; `tfii-rust-codegen`
  gains the schema reading and test support the Swift and C# generators
  share, which `tfii-swift-codegen` now uses with its output unchanged.

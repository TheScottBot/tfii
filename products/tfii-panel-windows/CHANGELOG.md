# Changelog: tfii-panel-windows

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- Return waits for the results of the query as typed, and a focus never acts on
  a later summon of the panel. What is typed during a focus is searched
  (T89, specification
  revision 59).

## v0.3.2, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

No change of its own.

## v0.3.1, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

No change of its own.

## v0.3.0, 30 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- The client also checks who owns the daemon's pipe, and refuses another user's.

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- .NET 11 and C# 15 in place of .NET 10 and C# 14; the packages are unchanged.
  The checks stage `csharp-tests` compiles every project and runs the
  portable core's tests on a Mac too, before each push (T35).
- The view model gives a browser tab's neighbours as `NeighbourLine`, apart
  from `Detail` (T33, specification revision 32). Only a Thing with a
  `position` has its line split; `PanelResultRow` gains `HasPosition`. The
  spoken label is still one text.
- The built in themes have room for 5 rows of three lines in place of 8 of two
  (T37, specification revision 33).
- The tests hold the write and call timeouts to their exact times, on a clock
  moved by hand. The panel itself is unchanged (T51).

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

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
- Protocol 0.3 (T30, specification revision 29): the generated types carry
  a Thing's optional `position`, and the panel says hello at 0.3. A row's
  line under its title is the daemon's context line, which already names
  the application and the kind, followed by why the Thing cannot be
  focused; the kind and application are no longer put in front of it, and
  are named only when the daemon's line is empty. The spoken label reads
  the title, then the line with its separators read as pauses. Not built
  or run here: no .NET SDK on the machine the change was made on.
- The spoken label reads the arrows that mark a browser tab's neighbours in
  the daemon's line as `left:` and `right:`; the shown line keeps them, each
  after an unseen left-to-right mark, so titles written from right to left
  stay on their own sides (T32, revision 31). Not built or run here, for the
  same reason.

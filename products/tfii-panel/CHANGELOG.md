# Changelog: tfii-panel

Per tag, as the engineering datum's Stage three asks: the protocol schema's
digest built against, every change to shared code since the previous tag,
and which author gates were cleared at which commit. The repository's own
CHANGELOG.md says what applies to every product.

## Unreleased

- The menu bar icon's tooltip no longer follows the pointer. It was set again
  at every look at the providers, and macOS moves a showing tooltip to the
  pointer each time (T88, specification revision 58).
- Return waits for the results of the query as typed, and a focus never acts on
  a later summon of the panel. What is typed during a focus is searched
  (T89, specification
  revision 59).
- Choosing something in the menu stores that setting alone, so the others keep
  what was edited by hand (T89).

## v0.3.2, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- `scripts/record-demo.sh` makes the README's demonstration from the real panel
  and daemon, with invented windows and tabs (T86).
- The minimum macOS is 15, down from 27.2 (T82, specification revision 56).
- No part of the panel uses an isolated deinit, which aborts on macOS 15 outside
  a task. A chord that could not be registered would have closed the panel
  there (T82).

## v0.3.1, 31 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- From macOS 27.3 the panel needs no permission, and neither checks for one nor
  reports one missing (T84, specification revision 54). Before macOS 27.3 the
  double tap still needs Accessibility, and the panel still says when it is
  missing.
- On every version the double tap is told from modifier changes and macOS's count
  of keys pressed. The panel no longer receives key presses from other
  applications.
- A key held down since before the first tap no longer stops a double tap,
  since macOS does not count its repeats.
- A window explains the permission the window provider needs, where to give it and
  what macOS's warnings mean (T84, specification revision 55). It opens by itself
  once, after the question about Start at login, and then from "Choose what tfii
  can see…" in the menu, which is there while the permission is missing for any
  app. Open System Settings opens the right page. The window closes once every app
  is allowed. The setting `permission_explained` keeps it from opening by itself
  again.

## v0.3.0, 30 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- The drawn panel shapes text with `harfrust` (T52). A damaged font on which
  `rustybuzz` failed, so that the native panel was shown, is now drawn from.
- The drawn panel no longer shows blank text on macOS 27 (T53). Most text in
  the System theme was blank, and Chinese and Japanese in both built in
  themes. Japanese is drawn with Hiragino Sans, and Chinese for readers of
  Chinese with Hiragino Sans GB, since the outlines of PingFang there are in
  a form only the system draws. Emoji that face right are drawn, and an icon
  that no font has, as terminals put in titles, is one empty box and no
  longer turns the text of later titles into boxes.

## v0.2.0, 26 December 2026

Built against the protocol schema at protocol 0.3; its digest, and the author
gates outstanding, are in the repository's own CHANGELOG.md.

- The native panel's placement arithmetic is plain code in `TfiiPanelCore`
  (`PanelGeometry`), tested without a window (T34).
- The interface tests no longer ask for the keyboard or write to the
  clipboard while they run (T36).
- A browser tab's neighbours are shown on a line of their own under its
  detail line, in both the native and the drawn panel (T33, specification
  revision 32). Only a Thing with a `position` has its line split, so an
  arrow in a parent's title splits nothing. VoiceOver still reads one text.
- Every row is as tall as its own lines, two or three, with one equal gap
  between any two, in both panels (T37, specification revision 33). The built
  in themes have room for 5 rows of three lines in place of 8 of two, which
  keeps the panel close to its former height. No row is shown cut off from
  the top, and the selected row is always whole.
- With a scroll bar that is always shown, as with a mouse attached, the native
  panel's selection ends before it with round corners, and so does the text
  (T37).
- The native panel makes its rows again only when the results change. An arrow
  key redraws the two rows the selection moves between, for about a quarter of
  the processor time (T38).
- The native panel uses far less of the processor (T39, specification revision
  34): an eighth as many instructions for an arrow key that scrolls the list, a
  seventh for typing that finds other results, a third for closing and opening.
  A row is one drawing in place of four views, and nothing is laid out, drawn
  or decoded twice. Emoji stand up to one pixel higher than before, and in
  System the application icons stand on whole pixels at 200%.
  Budgets in instructions keep it so (`TESTING.md`, Processor budgets).
- A theme change while the panel runs restyles the query's placeholder and a
  standing notice too (T39).
- The glow is given the panel's outline as its shape, in place of being worked
  out from what the panel holds at every frame. It looks the same (T40).
- `scripts/build-rust-library.sh` removes what Swift has compiled when the C
  headers differ from the last build's, which SwiftPM does not notice: an
  object built against an older structure crashed the panel (T37).
- The panel connects as soon as the daemon is listening, by watching the
  socket's directory, in place of trying again after up to 30 seconds. A
  start or a restart writes nothing about waiting, and an absence is written
  after 30 seconds, once for each reason. `daemon_retry_scheduled` is gone;
  `daemon_connection_ended` says when a line past the bound ended a
  connection. A refused socket path is written once and not tried again on a
  timer (T46, specification revision 36).
- A daemon that will not list its providers is shown as connected, with its
  providers unread, in place of unreachable, and a connection that ends while
  the panel subscribes is shown with its own reason (T46).
- The double tap's Accessibility permission is read again when macOS tells,
  by a notification that is not documented, that some application's entry has
  changed, in place of every 5 seconds. A look every 30 seconds stands behind
  that, for a change macOS does not tell of (T51).

## v0.1.0, 25 December 2026

The first tag. Built against the protocol schema at protocol 0.3; its digest,
and the author gates outstanding, are in the repository's own CHANGELOG.md.

- The native panel, its tray icon and menu, the summon link and Start at
  login (WE9), and the drawn panel (WE14).
- Built as `tfii.app` with its resource bundle in `Contents/Resources`, signed
  as `io.github.thescottbot.tfii-panel`, and installed in an Applications
  folder (WE10).
- The interrobang app icon, `AppIcon.icns` in `Contents/Resources` (T10b).
- The interface tests show their panels and status item fully transparent,
  and fail a test that leaves a window anyone could see (T21).
- Speaks protocol 0.2 and decodes the optional provider process id in the
  `providers` result; the macOS panel lends nothing (T23).
- Speaks protocol 0.3 (T30, revision 29). In both the native and the drawn
  panel, a row's line under its title is the daemon's context line, which
  names the application and the kind, followed by why the Thing cannot be
  focused; the kind and application are no longer put in front of it, and
  are named only when the daemon's line is empty. VoiceOver reads the
  title, then the line with its separators read as pauses.
- VoiceOver reads the arrows that mark a browser tab's neighbours in the
  daemon's line as `left:` and `right:`; the shown line keeps them, each
  after an unseen left-to-right mark, so titles written from right to left
  stay on their own sides (T32, revision 31).
- Asks once, on its first launch, whether to start at login, unless it
  already does; a yes registers it through Start at login, and the answer
  is kept in the setting `login_question_asked` (DM1, T27).
- Provider text is shown by the shared rule through the Rust library's
  `tfii_displayable_text`, as the Windows panel does, rather than by a Swift
  copy of it, so a variation selector stays only where Unicode registers
  the sequence (T29).

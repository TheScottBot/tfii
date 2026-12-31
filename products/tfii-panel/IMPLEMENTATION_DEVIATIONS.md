# Implementation deviations: tfii-panel

Every departure in the macOS panel from a contract, from the project
specification (`docs/SPECIFICATION.md`), or from the engineering datum. Each
entry gives the rule, what is done instead, the reason, the author's decision
and the covering test.

## DP1: resources reach the bundle through links

Recorded 12 December 2026.

**Rule departed from:** none outright; recorded because Module B allows one
copy of a file, and SwiftPM copies resources only from inside a target's
folder.

**What is done instead:** `Sources/TfiiPanelModel/Themes` is a symbolic link
to `shared/theme`, and `Sources/TfiiPanelModel/Fonts` to
`third_party/jetbrainsmono`. SwiftPM follows both and copies the files into
`TfiiPanel_TfiiPanelModel.bundle`.

**Reason:** a copy of the theme files or the font in the panel's folder would
be a second copy that could drift. Links keep one copy. Their cost: a checkout
on a file system without symbolic links (Windows without developer mode) does
not build the macOS panel, which is built only on macOS anyway; and the
bundle carries every file in each folder, the theme schema, README and the
confusables table included, a few kilobytes.

**Author's decision:** pending.

**Covering test:** `PanelResourcesTests`: every built in theme loads from the
bundle, and the font's and licence's digests in the bundle equal
`SHA256SUMS`.

## DP2: settings in user defaults until the configuration format is settled

Recorded 12 December 2026.

**Rule departed from:** section 13 and section 15 speak of configuration and a
configuration folder; the file's format is not yet specified.

**What is done instead:** the panel's settings are kept in its user defaults
under fixed keys (README.md), behind the `PanelSettingsStorage` protocol, and
read with their types and lengths checked. User themes are read from
`~/Library/Application Support/tfii/themes`.

**Reason:** a file format chosen here would be a contract the Windows panel
and the daemon must share; it belongs in section 15. Only the storage changes
when it is settled.

**Author's decision:** pending.

**Covering test:** `PanelSettingsTests`.

## DP3: the System theme falls short of AA with the platform's colours

Recorded 12 December 2026. Resolved 13 December 2026: the System theme now
draws stronger colours that meet AA, so nothing departs from section 13's
contrast rule; the history is kept below.

**Rule departed from:** section 13, "every built in theme meets WCAG AA
contrast for every text size and for the outline and selection", together
with "System uses the platform's own appearance".

**What was done instead, until 13 December 2026:** the System theme used the
platform colours `shared/theme/system.json` names, which measured on macOS
27.2 fall short: secondary text 3.94:1 in light, dim text 1.87:1 in light and
2.27:1 in dark, white on the accent 4.01:1, and the separator as divider and
outline 1.24:1 in light and 1.44:1 in dark (against 4.5:1 for normal text and
3:1 for non text).

**Reason:** the two requirements conflict on this macOS; the panel cannot
meet both without choosing other colours than the platform's, which is the
author's decision.

**Author's decision:** 13 December 2026, option 1, stronger colours. The
options were: use stronger platform colours for System (label for secondary
and dim text, a darker accent fill or label colour on the selection, and a
darker outline); accept the platform's colours as an exception for System; or
drop the outline and divider from the contrast requirement for System.

**What is done now:** each `system` colour starts as the platform resolves it
in the current appearance, so System still follows light and dark, Increase
Contrast and the user's accent colour. Where one falls short of its pair's
requirement it is moved straight towards black or white by the least change
that meets the requirement with 0.05 to spare
(`ThemeContrastStrengthening`, in `TfiiPanelCore`). The accent is kept when
both its pairs meet; otherwise it is darkened or lightened, away from the
selected row's text, by the least change that makes both meet, keeping its
hue and the platform's text colour; if no shade of it does, the selection
falls back to the primary text colour as the fill with the panel colour as
the text. A theme's own colours are never changed. The layer colours (panel
fill, outline, divider) are resolved again whenever the panel's effective
appearance changes, as well as on every restyle. On macOS 27.2, light then
dark:

| Pair | Before | After |
|---|---|---|
| secondary text on panel | 3.94, 5.92 | 4.60 (`#757575`), 5.92 unchanged |
| dim text on panel | 1.87, 2.27 | 4.60 (`#757575`), 4.57 (`#868686`) |
| selection text on selection | 4.01, 4.01 | 4.58, 4.58 (accent `#007aff` to `#0071ed`) |
| outline on panel | 1.24, 1.44 | 3.07 (`#939393`), 3.08 (`#6a6a6a`) |
| divider on panel | 1.24, 1.44 | 3.07 (`#939393`), 3.08 (`#6a6a6a`) |
| selection on panel | 4.01, 4.15 | 4.58, 3.63 |
| primary text on panel | 14.93, 12.27 | unchanged |

**Covering tests:** `ThemeContrastAtRunTimeTests`: the System theme meets AA
in light and dark both as checked and as the style sheet draws it, its text
still follows light and dark, the panel fill, outline and divider layers are
resolved again when an open panel switches between light and dark, and the
remembered strengthenings are kept apart by accent; until 13 December 2026 the first was an
expected failure marked strict. `ThemeContrastStrengtheningTests`: the least
change for one colour, a colour already strong enough under Increase
Contrast kept, an accent that meets kept, the system blue and a yellow
accent that would fail strengthened, the fall back where no shade meets, the
whole theme in light and dark, a theme's own colour left alone, and the
0.05 margin.

## DP4: the count of keys pressed is not verified before macOS 27.3

Recorded 30 December 2026.

**Rule departed from:** WD11, by which the minimum macOS is the oldest version
whose behaviour is verified. The minimum was 27.2, and is 15 since T82
(specification revision 56), and before 27.3 the double tap rests on a count that
has been read only on 27.3.1.

**What is done instead:** on every version the panel asks for modifier changes
only, and learns from macOS's count of keys pressed that another key came in
between (specification revision 54). From 27.3 it needs no permission and checks
for none. Before 27.3 it watches the Accessibility grant, without asking for it,
and shows a notice while it is missing, since experiment 7's probe on 27.2.1
received almost nothing without it.

**The risk:** if the count never moved before 27.3, the panel could not tell that
a letter was pressed. Option with a letter, twice within the interval, would
summon it where the trigger is a double tap of that Option. With the default
trigger, a shortcut typed twice with Right Command, such as Command and C, would
do the same. Apple's header documents the count since macOS 10.4 and names no
permission for it, so this is thought unlikely.

**A safeguard considered and not built:** before 27.3, never summon until the
count has been seen to move once since the panel started. It costs a few lines
and closes the risk. But the first double tap after login would do nothing if no
key had been pressed yet, and if the count never moved, the double tap would
never work, so it would need a notice of its own.

**Author's decision:** the minimum stays, and the grant is watched before 27.3.

**Seen since:** on 31 December 2026, in CI on macOS 15.8.3 and 26.7.3, a monitor
of modifier changes read a count of 0 at a press of Right Command and of 1 at its
release, with one key pressed in between (`count-keys-pressed.swift`, T82). So the
count moves before 27.3, and in time. The safeguard is not needed. The keys were
pressed by a program. By hand it is unverified, and accepted as such.

**Covering test:** `DoubleTapMonitorTests` for both sides of 27.3, with the
version given by the test, and `DoubleTapWatchTests` for the count. None for what
macOS itself does.

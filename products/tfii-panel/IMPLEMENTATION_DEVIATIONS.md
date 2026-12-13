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

Recorded 12 December 2026.

**Rule departed from:** section 13, "every built in theme meets WCAG AA
contrast for every text size and for the outline and selection", together
with "System uses the platform's own appearance".

**What is done instead:** the System theme uses the platform colours
`shared/theme/system.json` names, which measured on macOS 27.2 fall short:
secondary text 3.94:1 in light, dim text 1.87:1 in light and 2.27:1 in dark,
white on the accent 4.01:1, and the separator as divider and outline 1.24:1
in light and 1.44:1 in dark (against 4.5:1 for normal text and 3:1 for non
text).

**Reason:** the two requirements conflict on this macOS; the panel cannot
meet both without choosing other colours than the platform's, which is the
author's decision.

**Author's decision:** pending. Options: use stronger platform colours for
System (label for secondary and dim text, a darker accent fill or label
colour on the selection, and a darker outline); accept the platform's
colours as an exception for System; or drop the outline and divider from
the contrast requirement for System.

**Covering test:**
`ThemeContrastAtRunTimeTests.testTheSystemThemeMeetsAAWithThePlatformsColoursInLightAndDark`,
an expected failure marked strict, so it fails the suite as soon as the
colours meet AA and the mark must be removed.

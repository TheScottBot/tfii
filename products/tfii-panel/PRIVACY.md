# Privacy: tfii-panel

The panel shows what the daemon returns and keeps none of it: results live
while the panel is shown, and the drawn panel releases its frames when it is
dismissed. It keeps only its settings (trigger, interval, theme, panel style,
whether to show the tray icon, the last trigger it warned about, and whether it
has asked about Start at login and explained the permission) in its
user defaults, and reads user themes from
`~/Library/Application Support/tfii/themes`. It records neither queries nor
which panel style is used or for how long.

To see the double tap of the summon key, the panel is told by macOS when a
modifier key goes down or up, and reads how many keys have been pressed, never
which. It is given what is typed only in its own search field, and keeps no
record of any of it. From macOS 27.3 it needs no permission. Before macOS 27.3
the double tap needs Accessibility; the panel watches no more with it. A key
chord needs no permission on any version. The repository's PRIVACY.md has
the rest.

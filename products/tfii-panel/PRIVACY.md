# Privacy: tfii-panel

The panel shows what the daemon returns and keeps none of it: results live
while the panel is shown, and the drawn panel releases its frames when it is
dismissed. It keeps only its settings (trigger, interval, theme, panel style,
whether to show the tray icon, and the last trigger it warned about) in its
user defaults, and reads user themes from
`~/Library/Application Support/tfii/themes`. It records neither queries nor
which panel style is used or for how long.

The Accessibility permission is for seeing the double tap of the summon key.
The monitor looks at modifier keys; it keeps no record of what is typed. A
key chord needs no permission. The repository's PRIVACY.md has the rest.

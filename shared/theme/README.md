# The tfii panel theme format

A theme is the set of named design tokens that gives the search panel its look
(specification section 13). Both panels read the same files: the macOS panel in
Swift and the Windows panel in C#, each with its standard JSON reader, so no
colour or size is written in either panel's code.

- `tfii-theme.schema.json` is the one definition of every name and bound.
- `thyme.json` is the default theme, Thyme, as its own repository releases it.
- `SHA256SUMS` is the digest of that release's `thyme.json`.
- `system.json` is the System theme: the platform's own appearance, accent
  colour and font.
- `name-confusables.json` is the table of look alike letters the built in name
  rule compares by.

## Where Thyme comes from

`thyme.json` is the file of release 1.1.0 of
[punkdev-fyi/thyme-theme](https://github.com/punkdev-fyi/thyme-theme/releases/tag/v1.1.0),
unchanged, which every punkdev tool takes its look from. Its
`docs/SPECIFICATION.md` says what each colour is for. Its SHA-256 is

    b4044e0fa40fe2f25b95ebe333184c0ca1eed330245d2274e7a6b066668918ad

which the `repository` stage of `.githooks/checks.sh` checks at every commit and
push and in CI. The file is never edited here. To take another release, copy its
`thyme.json` over this one, write the digest from its `SHA256SUMS` in the one
here, and put the version here and in section 13 of the specification. tfii never
fetches the theme.

The schema, `system.json` and `name-confusables.json` are tfii's own.

## Adding a theme

A user adds a theme as another file of this format in the configuration folder
(section 15) and chooses it by its `name`.

## File rules

A panel applies these in this order, and refuses the file at the first one
broken, naming the problem and the field, for example `tokens.dim_text`. The
last good theme stays in use.

1. Size. A file larger than the schema's `x-tfii-max-file-bytes` is refused.
   A panel reads at most one byte past the bound, so an oversized file is
   refused before it is copied, and a file that cannot be read is refused as
   unreadable. A panel reads regular files only, following links: a FIFO, a
   device or a folder is refused as unreadable, and the file is opened
   without waiting, so a FIFO with nothing writing to it cannot hold the read.
2. Encoding. A theme file is UTF-8 with no byte order mark. UTF-16, UTF-32, a
   byte order mark of any kind, and bytes that are not valid UTF-8 are
   refused, whatever the platform's JSON reader would accept.
3. Version. `format_version` is read before anything else: a file whose
   version is not `1` is refused as an unsupported version, whatever else it
   holds, so a later version is always counted as one. A file that writes
   `format_version` twice, in any order and either way of writing the name, is
   refused as a duplicate before the version is read, since it gives no one
   version.
4. Duplicates. A name appears once in its object; a duplicate is refused
   rather than resolved, because JSON readers disagree on which copy wins.
   Names are written plainly: a name written with an escape is no name of the
   format.
5. Fields. Every object is closed: an unknown name is refused, at every level.
   Every required name must be present.
6. Values. Every value has a bound in the schema, and a value outside it, or of
   the wrong type, is refused.

A refusal names the field and the rule it breaks, never a value from the file.

| Field | Required | Value |
|---|---|---|
| `format_version` | yes | `1` |
| `name` | yes | Visible text a user chooses the theme by |
| `tokens` | yes | Every token below, each exactly once |
| `notes` | no | A short note per token, saying what it is for or where its value came from; keys must be token names |

A user theme may not take a built in theme's name, `Thyme` or `System`; a name
that looks like one is refused as a built in name. Names compare by their
confusable skeletons, after Unicode Technical Standard 39: spaces anywhere in
the name are removed, the name is put in Unicode normalisation form NFKD,
which folds full width, mathematical and other variant letters, combining
accents are removed, and each letter that looks like another is replaced by
the letter it looks like, before and after lowercasing.

What is caught is exactly this: the look alikes UTS 39 gives for the letters
of the built in names' skeletons, the letters NFKD folds to those, and six
small capitals UTS 39 leaves unmapped (U+1D1B, U+029C, U+1D0D, U+1D07,
U+0280 and U+0274), with the letters UTS 39 maps to them. A look alike
outside UTS 39 and these additions is not caught.

`name-confusables.json` holds that table: each scalar and its final letters,
so one pass of the table is enough. It was generated once from ICU 78.1's UTS
39 skeletons for Unicode 17.0.0; the file records the source and the
additions. The table is compiled into each panel and never read at run time;
it holds at most 512 rows, a bound a test enforces, and a test keeps the
macOS panel's copy equal to the file. The Windows panel must compile the same
file in the same way and apply the same steps in the same order.

The built in files themselves are read by the format's rules alone.

## Values

- A colour is `#rrggbb`, six hexadecimal digits, either case. Colours are
  opaque: there is no alpha, so a contrast ratio is exact and an outline is
  always solid.
- A size is a number in design units: one unit is one point on macOS and one
  device independent pixel on Windows, both one pixel at 100 percent scale.
- A whole number may be written `3` or `3.0`, and nothing with a fraction.
- Visible text, used for the name, the font family and each note, is one rule
  in the schema's `$defs/visible_text`: it holds at least one scalar that is
  not a space, and none that is a control (general category Cc), a format
  character (Cf, which takes in the bidirectional marks, embeddings,
  overrides and isolates, zero widths, tags and U+FEFF), or a line or
  paragraph separator (Zl, Zp), by Unicode 17's tables. Nor may it hold the
  invisible characters of other categories: the combining grapheme joiner,
  the Hangul and half width fillers, the Khitan small script filler U+16FE4,
  the Khmer inherent vowels, the variation
  selectors, the Braille blank U+2800, and the whole of the tags and variation
  selectors supplement, the Egyptian format controls, the shorthand format
  controls and the musical formatting controls. Such characters make a name
  read differently from what it holds. This is a stated limit: refusing
  every format character also refuses text that needs one, such as a word
  written with the zero width non joiner U+200C, an emoji sequence joined
  with U+200D, or an emoji written with the variation selector U+FE0F. Such
  a name must be written without them. The pattern writes scalars beyond the
  basic plane as themselves, so a validator reads it in Unicode mode. Lengths
  count Unicode scalars.
- Visible text is deliberately its own list, not the shared rule for provider
  text in `shared/rust/tfii-displayable-text`. A theme is a file its author
  can correct, so a name holding an invisible character is refused whole;
  provider text is a title someone searches for, so its invisible characters
  are removed and joiners and selectors kept where they join or modify a
  visible character. The list here also belongs to the theme format and its
  schema pattern, which change only with `format_version`. It refuses every
  character the provider text rule may remove, which the panel's tests check,
  so a theme name never holds what a title could not show.
- A token whose schema allows it may be `system`, meaning the platform's own
  value: its colour, font, size or panel geometry for the system's current
  appearance. A panel resolves `system` at run time and resolves it again when
  the system appearance changes. Glow and layout tokens never take `system`,
  because no platform draws a glow or lays out this panel.

## Tokens

| Token | Value | Use |
|---|---|---|
| `panel_fill` | colour | The panel background |
| `primary_text` | colour | The query as typed, and each result's title |
| `secondary_text` | colour | Each result's detail line, its application and parents or place, and its neighbours' line |
| `dim_text` | colour | The query placeholder, kind labels and the result count |
| `divider_colour` | colour | The rule between the query and the results |
| `selection_fill` | colour | The selected row's background |
| `selection_text` | colour | Every piece of text in the selected row |
| `outline_colour` | colour | The panel's edge |
| `outline_width` | size | The edge's width; it is always drawn |
| `glow_colour` | colour | The glow's colour |
| `glow_passes` | whole number | How many box blurs spread the glow |
| `glow_radius` | size | Each box blur's radius |
| `glow_strength` | number from 0 to 1 | The glow's peak alpha; 0 draws no glow |
| `corner_radius` | size | The panel's corner radius |
| `font_family` | font family name | The one typeface for every line |
| `query_font_size` | size | The query line |
| `title_font_size` | size | Each result's title |
| `detail_font_size` | size | Detail lines, neighbours' lines and the result count |
| `divider_width` | size | The divider's thickness |
| `panel_width` | size | The panel's width, outline centre line to centre line |
| `padding_horizontal` | size | From the panel's edge to the query and the rows' text, left and right |
| `padding_vertical` | size | From the panel's edge to the query above and the last row below |
| `query_to_divider` | size | From the query line's bottom to the divider |
| `divider_to_list` | size | From the divider to the first row's top |
| `row_pitch` | size | The height of a row of two lines, the title and the detail line, with the room between it and the next row. A row of three lines is one detail line taller (Row height, below) |
| `title_to_context_baseline` | size | From a row's title baseline to its detail line baseline |
| `icon_size` | size | The width and height of a row's kind icon |
| `icon_to_text` | size | From a row's icon to its title and the lines under it |
| `selection_inset` | size | How far the selection fill reaches beyond a row's icon and text, on each side |
| `selection_corner_radius` | size | The selection fill's corner radius |
| `visible_rows` | whole number | How many rows of three lines the list has room for before it scrolls; more rows of two lines may fit |

Every piece of text is drawn at regular weight. The panel's height follows from
the layout: the vertical padding twice, the query line, `query_to_divider`,
`divider_width`, `divider_to_list` and `visible_rows` times the height of a row
of three lines. That is the drawn panel's height; the native panel's list ends
with the last whole row that fits, so it may be shorter.

### Row height

A Thing with neighbours, such as a browser tab, has a third line under its
detail line, in the same font and colours. A row is as tall as its own lines,
and the panel works that out, so there is no token for it:

    detail line    = ascender to descender of the detail font, rounded up to a
                     whole unit
    two line row   = row_pitch
    three line row = row_pitch + detail line

A line less than 0.01 past a whole unit is not rounded up, since a platform's
metrics for a font can be a hair above the font file's. The drawn panel takes
no font's line as less than one or more than two times its size, so with a
font beyond that its rows differ in height from the native panel's. The native
panel rounds its rows to the screen's whole pixels: on a screen at 100%,
Thyme's 60.5 and 79.5 are 61 and 80.

The neighbours' baseline is one detail line below the detail baseline. A row's
lines are centred in it as one block: the title's line, then
`title_to_context_baseline`, then, for three lines, one detail line more. So
every row has the same room above and below its lines, and the gap from one
row's last line to the next row's title is the same between any two rows. A
larger `row_pitch` widens it. The icon is centred in the row, and the
selection is as tall as the row it fills.

The list has room for `visible_rows` rows of three lines. From the top it
shows the rows that fit whole, never one cut off, and it scrolls no further
than keeps the selected row whole. Notices in the drawn panel take the room of
whole rows of three lines.

Thyme's detail line is 19 units in JetBrains Mono, so its rows are 60.5 and
79.5 units and its drawn panel, with room for 5, 533.26; at 6 rows of 65.5 it
was 528.76. The system theme's is 13 units in macOS's font, so its rows are 53
and 66 units and its drawn panel 388.31, where it was 376.31.

## The glow

The glow is drawn as Thyme draws it, beneath the panel:

1. Take the panel's shape: the rounded rectangle whose edge is the outline's
   centre line, with `corner_radius`, as coverage 1 inside and 0 outside.
2. Blur it by `glow_passes` box blurs. Each pass blurs the rows, then the
   columns: every value becomes the mean of the 2 × `glow_radius` + 1 values
   centred on it, with everything beyond the image counted as 0.
3. The glow's alpha at each point is the blurred coverage times
   `glow_strength`, painted in `glow_colour`.

So `glow_strength` is the glow's peak alpha, reached where the blur leaves
coverage at 1, deep inside the panel. At the panel's edge the blurred coverage
is about one half, so just outside the edge the glow's alpha is about half of
`glow_strength`: Thyme's peak alpha of 0.4 is about 0.2 there.

Each pass spreads the glow by exactly `glow_radius`, so it reaches
`glow_passes` × `glow_radius` beyond the edge, Thyme's 3 × 8, 24 units, and
every pixel beyond is fully transparent. A panel keeps that margin around
itself clear. At a scale factor s a panel blurs by the floor of
`glow_radius` × s pixels, and at least one, so the glow never reaches further.

## Contrast

Every built in theme meets WCAG 2.x level AA. Thyme's colours are its own, and
a test proves they pass. The System theme's colours are the platform's, known
only at run time, and some platform colours fall short (on macOS 27.2 the
secondary and tertiary labels, the separator, and white on the accent). So a
panel strengthens each `system` colour it draws, in whatever theme:

1. Resolve the platform's colour in the current appearance, a translucent one
   composited over what it is drawn on, so the colour still follows light and
   dark, increased contrast and the user's accent colour.
2. If its pair below meets its requirement, draw it as it is.
3. Otherwise move it straight towards black or towards white, each sRGB
   channel alike in steps of one part in 255, whichever end needs fewer
   steps, to the first step that meets the requirement with 0.05 to spare.
4. The selection fill, when the accent falls short against the panel or
   under the selection text, is moved away from the selection text's
   lightness to the first step at which both its pairs meet with 0.05 to
   spare, the text kept as the platform gives it. If no step does, the
   selection fill becomes the primary text colour and the selection text the
   panel colour, as Thyme's selection inverts.

A colour the theme specifies is never changed, and the panel fill is never
changed. The panel then checks the colours it draws, with the same pairs and
requirements, and warns as it would for a user theme. A user theme that falls
short is still applied, with one warning per pair naming both tokens and the
ratio, because the user chose it.

The check uses WCAG 2.x relative luminance and contrast ratio, and these pairs:

| Foreground | Background | Drawn at | Requirement |
|---|---|---|---|
| `primary_text` | `panel_fill` | `query_font_size`, `title_font_size` | text |
| `secondary_text` | `panel_fill` | `detail_font_size` | text |
| `dim_text` | `panel_fill` | `query_font_size`, `detail_font_size` | text |
| `selection_text` | `selection_fill` | `title_font_size`, `detail_font_size` | text |
| `outline_colour` | `panel_fill` | | non text, 3:1 |
| `divider_colour` | `panel_fill` | | non text, 3:1 |
| `selection_fill` | `panel_fill` | | non text, 3:1 |

A text pair needs 4.5:1, or 3:1 when every size it is drawn at is large text.
Large text is 24 units or more, which is WCAG's 18 point at regular weight; a
size of `system` the panel has not resolved counts as normal text, the
stricter case.

A pair with an unresolved `system` colour on either side is skipped and
reported as skipped. A ratio in a warning is cut, never rounded, to two places.

## Accessibility overrides

When the system asks for increased contrast or for reduced transparency, the
panel draws the effective theme: `glow_strength` is 0, so no glow is drawn,
and the outline is drawn solid, at least one unit wide. A `system` outline
width is left to the platform, which already widens its edges for increased
contrast.

//! Shared fixtures and checks for the drawn panel's tests: the built in
//! themes as their files and the platform give them, the vendored font, one
//! frame for every state the view model can be in, and golden image
//! comparison.

use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;
use std::sync::OnceLock;

use tfii_drawn_panel::{
    BYTES_PER_PIXEL, DrawnPanelError, FontSource, FrameReport, PanelColour, PanelFonts, PanelFrame,
    PanelRenderer, PanelRow, PanelTheme, RenderedFrame, RowGeometry, RowIcon,
};

/// Each channel of a straight alpha pixel may differ from the golden image by
/// this much, so a rounding difference between hosts is not a failure while
/// any real change of colour or shape is.
pub const GOLDEN_TOLERANCE_PER_CHANNEL: u8 = 1;

/// Set to write the golden images instead of comparing with them. The
/// written images are reviewed by eye before they are kept.
const BLESS_VARIABLE: &str = "TFII_BLESS_GOLDEN_IMAGES";

/// The query field's placeholder, as the native panel words it.
pub const PLACEHOLDER: &str = "Search windows and tabs";

/// The scales golden images are kept at, 100% and 200% (WE14).
pub const GOLDEN_SCALES: [(f64, &str); 2] = [(1.0, "100"), (2.0, "200")];

pub fn crate_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn repository_file(relative_path: &str) -> PathBuf {
    crate_directory().join("../../..").join(relative_path)
}

/// The Thyme theme's font, `JetBrains Mono`, vendored verbatim in
/// `third_party/jetbrainsmono`, so every host draws the same glyphs.
pub fn jetbrains_mono() -> &'static [u8] {
    static FONT: OnceLock<Vec<u8>> = OnceLock::new();
    FONT.get_or_init(|| {
        let font_path = repository_file("third_party/jetbrainsmono/JetBrainsMono-Regular.ttf");
        std::fs::read(&font_path)
            .unwrap_or_else(|read_error| panic!("reading {}: {read_error}", font_path.display()))
    })
}

/// The vendored font alone, with no fallbacks: the fonts every golden image
/// is drawn with, so they are the same on every host. The System theme's
/// own font, the platform's system font, may not be redistributed, so its
/// golden images use this font in its place.
pub fn vendored_fonts() -> PanelFonts<'static> {
    PanelFonts {
        primary: FontSource::new(jetbrains_mono(), 0),
        fallbacks: &[],
    }
}

fn theme_tokens(file_name: &str) -> serde_json::Value {
    let theme_path = repository_file(&format!("shared/theme/{file_name}"));
    let describe = |failure: &dyn std::fmt::Display| format!("{}: {failure}", theme_path.display());
    let theme_bytes =
        std::fs::read(&theme_path).unwrap_or_else(|read_error| panic!("{}", describe(&read_error)));
    let mut theme: serde_json::Value = serde_json::from_slice(&theme_bytes)
        .unwrap_or_else(|parse_error| panic!("{}", describe(&parse_error)));
    theme["tokens"].take()
}

pub fn parse_hex_colour(written: &str) -> PanelColour {
    let digits = written
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("{written} is not a #rrggbb colour"));
    let packed = u32::from_str_radix(digits, 16)
        .unwrap_or_else(|parse_error| panic!("{written}: {parse_error}"));
    PanelColour::from_packed_rgb(packed, "test colour").expect("six digits fit in 24 bits")
}

/// What the platform supplies for a theme's `system` tokens.
pub struct PlatformResolution {
    pub colours: &'static [(&'static str, &'static str)],
    pub font_sizes: [f64; 3],
    pub corner_radius: f64,
    pub outline_width: f64,
}

/// The System theme as macOS 27.2.1 resolves it, light and dark, read on
/// 13 December 2026 from `PlatformTheme.resolvedColours(of:in:)` in the
/// macOS panel, with `NSColor.systemBlue` as the accent colour, as a Mac
/// with the default accent has it: each colour strengthened
/// as shared/theme/README.md, Contrast, says. Font sizes are
/// `NSFont.systemFontSize` and `smallSystemFontSize`; the corner and the edge
/// are the panel's `PlatformTheme` values. The glow is drawn at strength 0,
/// so its colour, which no platform has, stands as the panel fill.
pub const SYSTEM_LIGHT: PlatformResolution = PlatformResolution {
    colours: &[
        ("panel_fill", "#ffffff"),
        ("primary_text", "#272727"),
        ("secondary_text", "#757575"),
        ("dim_text", "#757575"),
        ("divider_colour", "#939393"),
        ("selection_fill", "#0075dc"),
        ("selection_text", "#ffffff"),
        ("outline_colour", "#939393"),
        ("glow_colour", "#ffffff"),
    ],
    font_sizes: [13.0, 13.0, 11.0],
    corner_radius: 12.0,
    outline_width: 1.0,
};

pub const SYSTEM_DARK: PlatformResolution = PlatformResolution {
    colours: &[
        ("panel_fill", "#1e1e1e"),
        ("primary_text", "#dddddd"),
        ("secondary_text", "#9a9a9a"),
        ("dim_text", "#868686"),
        ("divider_colour", "#6a6a6a"),
        ("selection_fill", "#0077d2"),
        ("selection_text", "#ffffff"),
        ("outline_colour", "#6a6a6a"),
        ("glow_colour", "#1e1e1e"),
    ],
    font_sizes: [13.0, 13.0, 11.0],
    corner_radius: 12.0,
    outline_width: 1.0,
};

pub const SYSTEM_INCREASED_CONTRAST_LIGHT: PlatformResolution = PlatformResolution {
    colours: &[
        ("panel_fill", "#ffffff"),
        ("primary_text", "#000000"),
        ("secondary_text", "#3e3e3e"),
        ("dim_text", "#717171"),
        ("divider_colour", "#939393"),
        ("selection_fill", "#1e6ef4"),
        ("selection_text", "#ffffff"),
        ("outline_colour", "#939393"),
        ("glow_colour", "#ffffff"),
    ],
    ..SYSTEM_LIGHT
};

pub const SYSTEM_INCREASED_CONTRAST_DARK: PlatformResolution = PlatformResolution {
    colours: &[
        ("panel_fill", "#202020"),
        ("primary_text", "#ffffff"),
        ("secondary_text", "#bcbcbc"),
        ("dim_text", "#8f8f8f"),
        ("divider_colour", "#6b6b6b"),
        ("selection_fill", "#3d7baa"),
        ("selection_text", "#ffffff"),
        ("outline_colour", "#6b6b6b"),
        ("glow_colour", "#202020"),
    ],
    ..SYSTEM_DARK
};

/// A theme from its file, with `system` tokens taken from the resolution.
fn theme_from_file(file_name: &str, resolution: Option<&PlatformResolution>) -> PanelTheme {
    let tokens = theme_tokens(file_name);
    let colour = |token_name: &str| -> PanelColour {
        let written = tokens[token_name]
            .as_str()
            .unwrap_or_else(|| panic!("{file_name} has no colour {token_name}"));
        if written != "system" {
            return parse_hex_colour(written);
        }
        let platform = resolution
            .and_then(|resolution| {
                resolution
                    .colours
                    .iter()
                    .find(|(resolved_name, _)| *resolved_name == token_name)
            })
            .unwrap_or_else(|| panic!("no platform colour for {token_name}"));
        parse_hex_colour(platform.1)
    };
    let size = |token_name: &str, platform: Option<f64>| -> f64 {
        tokens[token_name].as_f64().unwrap_or_else(|| {
            platform.unwrap_or_else(|| panic!("no platform value for {token_name}"))
        })
    };
    let whole = |token_name: &str| -> u32 {
        let value = tokens[token_name]
            .as_u64()
            .unwrap_or_else(|| panic!("{file_name} has no whole number {token_name}"));
        u32::try_from(value).expect("the schema bounds whole numbers")
    };
    let sizes = resolution.map(|resolution| resolution.font_sizes);
    PanelTheme {
        panel_fill: colour("panel_fill"),
        primary_text: colour("primary_text"),
        secondary_text: colour("secondary_text"),
        dim_text: colour("dim_text"),
        divider_colour: colour("divider_colour"),
        selection_fill: colour("selection_fill"),
        selection_text: colour("selection_text"),
        outline_colour: colour("outline_colour"),
        glow_colour: colour("glow_colour"),
        outline_width: size(
            "outline_width",
            resolution.map(|resolution| resolution.outline_width),
        ),
        glow_passes: whole("glow_passes"),
        glow_radius: size("glow_radius", None),
        glow_strength: size("glow_strength", None),
        corner_radius: size(
            "corner_radius",
            resolution.map(|resolution| resolution.corner_radius),
        ),
        query_font_size: size("query_font_size", sizes.map(|sizes| sizes[0])),
        title_font_size: size("title_font_size", sizes.map(|sizes| sizes[1])),
        detail_font_size: size("detail_font_size", sizes.map(|sizes| sizes[2])),
        divider_width: size("divider_width", None),
        panel_width: size("panel_width", None),
        padding_horizontal: size("padding_horizontal", None),
        padding_vertical: size("padding_vertical", None),
        query_to_divider: size("query_to_divider", None),
        divider_to_list: size("divider_to_list", None),
        row_pitch: size("row_pitch", None),
        title_to_context_baseline: size("title_to_context_baseline", None),
        icon_size: size("icon_size", None),
        icon_to_text: size("icon_to_text", None),
        selection_inset: size("selection_inset", None),
        selection_corner_radius: size("selection_corner_radius", None),
        visible_rows: whole("visible_rows"),
    }
}

/// Thyme, read from `shared/theme/thyme.json` itself.
pub fn thyme_theme() -> PanelTheme {
    theme_from_file("thyme.json", None)
}

/// A frame of Thyme with one row of one title, at a size in pixels, and a
/// digit typed, so that a font may lack every letter but the title's.
pub fn draw_one_title(fonts: &PanelFonts, size: f64, title: &str) -> RenderedFrame {
    draw_one_title_with(&mut PanelRenderer::new(), fonts, size, title)
}

/// The same frame, drawn by a renderer that may have drawn others.
pub fn draw_one_title_with(
    renderer: &mut PanelRenderer,
    fonts: &PanelFonts,
    size: f64,
    title: &str,
) -> RenderedFrame {
    let theme = PanelTheme {
        title_font_size: size,
        ..thyme_theme()
    };
    FrameFixture {
        query: "7".to_owned(),
        rows: vec![row(title, &[], None)],
        ..FrameFixture::default()
    }
    .draw(renderer, &theme, fonts, 1.0)
    .expect("the frame draws")
}

/// Every built in theme as the renderer is given it: Thyme, and System in
/// macOS's light and dark appearances.
pub fn built_in_themes() -> Vec<(&'static str, PanelTheme)> {
    vec![
        ("thyme", thyme_theme()),
        (
            "system_light",
            theme_from_file("system.json", Some(&SYSTEM_LIGHT)),
        ),
        (
            "system_dark",
            theme_from_file("system.json", Some(&SYSTEM_DARK)),
        ),
    ]
}

/// The view model's words for the result count (`resultCountText`).
pub fn result_count_text(count: usize) -> String {
    match count {
        0 => "No results".to_owned(),
        1 => "1 result".to_owned(),
        _ => format!("{count} results"),
    }
}

/// A stand in for an application icon, in the frame's pixel layout: a
/// square of one colour inside a clear one pixel border.
pub fn icon_pixels(colour: PanelColour, side_pixels: u32) -> Vec<u8> {
    let side = usize::try_from(side_pixels).expect("icon sides are small");
    let mut pixels = vec![0; side * side * BYTES_PER_PIXEL];
    for row in 1..side.saturating_sub(1) {
        for column in 1..side.saturating_sub(1) {
            let start = (row * side + column) * BYTES_PER_PIXEL;
            pixels[start..start + BYTES_PER_PIXEL].copy_from_slice(&[
                colour.blue,
                colour.green,
                colour.red,
                u8::MAX,
            ]);
        }
    }
    pixels
}

#[derive(Clone, Debug)]
pub struct RowFixture {
    pub title: String,
    pub detail: String,
    /// The line under the detail line; empty for a row of two lines.
    pub neighbours: String,
    pub unavailable: bool,
    pub icon_colour: Option<PanelColour>,
}

/// A row of two lines: its detail line is the parts given, joined.
pub fn row(title: &str, detail_parts: &[&str], icon_colour: Option<&str>) -> RowFixture {
    RowFixture {
        title: title.to_owned(),
        detail: detail_parts.join(", "),
        neighbours: String::new(),
        unavailable: false,
        icon_colour: icon_colour.map(parse_hex_colour),
    }
}

/// A browser tab's row of three lines, as the view model splits the daemon's
/// line, each arrow after the panels' left-to-right mark.
pub fn tab_row(title: &str, place: &str, neighbours: &str, icon_colour: &str) -> RowFixture {
    RowFixture {
        detail: format!("Firefox · Browser tab {place}"),
        neighbours: neighbours
            .replace('←', "\u{200e}←")
            .replace('→', "\u{200e}→"),
        ..row(title, &[], Some(icon_colour))
    }
}

/// Everything one frame shows, owned, so a frame can borrow it.
#[derive(Clone, Debug, Default)]
pub struct FrameFixture {
    pub query: String,
    pub marked_text: String,
    /// The typed text after the marked text, when a word within the query
    /// is reconverted.
    pub query_after_marked: String,
    pub rows: Vec<RowFixture>,
    pub selected_row: Option<usize>,
    pub scroll_anchor_row: usize,
    pub notices: Vec<String>,
}

/// The side of a row's icon for a theme at a scale, as the renderer asks.
pub fn icon_side(theme: &PanelTheme, scale: f64) -> u32 {
    let side = (theme.icon_size * scale).round();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the theme bounds keep icon sides between 8 and 192"
    )]
    let side_pixels = side as u32;
    side_pixels
}

impl FrameFixture {
    /// Builds the frame and hands it to `use_frame`.
    pub fn with_frame<Outcome>(
        &self,
        theme: &PanelTheme,
        scale: f64,
        use_frame: impl FnOnce(&PanelFrame) -> Outcome,
    ) -> Outcome {
        let side_pixels = icon_side(theme, scale);
        let icons: Vec<Option<Vec<u8>>> = self
            .rows
            .iter()
            .map(|row| {
                row.icon_colour
                    .map(|colour| icon_pixels(colour, side_pixels))
            })
            .collect();
        let rows: Vec<PanelRow> = self
            .rows
            .iter()
            .zip(&icons)
            .map(|(row, icon)| PanelRow {
                title: &row.title,
                detail: &row.detail,
                neighbours: &row.neighbours,
                unavailable: row.unavailable,
                icon: icon.as_ref().map(|pixels| RowIcon {
                    side_pixels,
                    premultiplied_bgra: pixels,
                }),
            })
            .collect();
        let notices: Vec<&str> = self.notices.iter().map(String::as_str).collect();
        let result_count = result_count_text(self.rows.len());
        let frame = PanelFrame {
            query: &self.query,
            marked_text: &self.marked_text,
            query_after_marked: &self.query_after_marked,
            placeholder: PLACEHOLDER,
            result_count: &result_count,
            rows: &rows,
            selected_row: self.selected_row,
            scroll_anchor_row: self.scroll_anchor_row,
            notices: &notices,
            scale,
        };
        use_frame(&frame)
    }

    pub fn draw(
        &self,
        renderer: &mut PanelRenderer,
        theme: &PanelTheme,
        fonts: &PanelFonts,
        scale: f64,
    ) -> Result<RenderedFrame, DrawnPanelError> {
        self.with_frame(theme, scale, |frame| renderer.render(theme, fonts, frame))
    }

    /// Where a drawn frame's row `visible_index` places below the first is.
    pub fn row_geometry(&self, report: &FrameReport, visible_index: usize) -> RowGeometry {
        self.with_frame(&thyme_theme(), 1.0, |frame| {
            report.row_geometry(frame.rows, visible_index)
        })
    }
}

fn report_rows() -> Vec<RowFixture> {
    let mut unavailable = row(
        "Reports",
        &[
            "Window",
            "Finder",
            "~/Documents",
            "cannot be focused: the window is on a Space that cannot be reached",
        ],
        Some("#5aa9f8"),
    );
    unavailable.unavailable = true;
    vec![
        row(
            "Quarterly report.pdf",
            &["Window", "Preview", "~/Documents/Reports"],
            Some("#e05a47"),
        ),
        row(
            "report-draft.md: tfii",
            &["Editor tab", "RustRover", "tfii / docs"],
            Some("#3dbb6c"),
        ),
        row(
            "Weekly report and minutes of the planning meeting held on the last Thursday of the month, with every action and its owner",
            &["Tab", "Firefox", "intranet.example"],
            Some("#ff9500"),
        ),
        row("Report a bug", &["Tab", "Safari", "github.com"], None),
        unavailable,
        row("report.txt", &["Window", "TextEdit"], Some("#8e8e93")),
    ]
}

/// Browser tabs with neighbours on both sides, on one, cut, and unavailable,
/// beside a window's row of two lines.
fn tab_rows() -> Vec<RowFixture> {
    let mut asleep = tab_row(
        "Release notes",
        "52 of 52 · cannot be focused: the browser is not connected",
        "← Quarterly figures",
        "#ff9500",
    );
    asleep.unavailable = true;
    vec![
        tab_row(
            "TheScottBot/the-front-buttons",
            "24 of 52",
            "← Icons: The Front Buttons · → Your Repositories",
            "#ff9500",
        ),
        tab_row("Add-ons Manager", "1 of 52", "→ Inbox", "#ff9500"),
        row(
            "Quarterly report.pdf",
            &["Preview · Window"],
            Some("#e05a47"),
        ),
        tab_row(
            "Weekly minutes",
            "31 of 52",
            "← Minutes of the planning mee… · → Actions and their owners, …",
            "#ff9500",
        ),
        asleep,
    ]
}

fn note_rows(count: usize) -> Vec<RowFixture> {
    (1..=count)
        .map(|number| {
            row(
                &format!("Note {number}"),
                &["Window", "Notes", "iCloud"],
                Some("#ffcc00"),
            )
        })
        .collect()
}

/// One frame for every state the view model can be in (section 13): just
/// summoned, with results and a selection, with browser tabs and their
/// neighbours, scrolled to a selection below
/// the fold, composing with an input method, with no results, failed with
/// no results, with a focus failure beside its results, and with standing
/// notices.
pub fn golden_states() -> Vec<(&'static str, FrameFixture)> {
    let mut states = vec![
        ("summoned", FrameFixture::default()),
        (
            "results",
            FrameFixture {
                query: "report".to_owned(),
                rows: report_rows(),
                selected_row: Some(0),
                ..FrameFixture::default()
            },
        ),
        (
            "neighbours",
            FrameFixture {
                query: "tab".to_owned(),
                rows: tab_rows(),
                selected_row: Some(0),
                ..FrameFixture::default()
            },
        ),
        (
            "scrolled",
            FrameFixture {
                query: "note".to_owned(),
                rows: note_rows(14),
                selected_row: Some(11),
                ..FrameFixture::default()
            },
        ),
        (
            "composing",
            FrameFixture {
                query: "caf".to_owned(),
                marked_text: "\u{b4}".to_owned(),
                rows: report_rows().into_iter().take(3).collect(),
                selected_row: Some(1),
                ..FrameFixture::default()
            },
        ),
        (
            "no_results",
            FrameFixture {
                query: "a query long enough to pass the end of the field, so its start scrolls out of view".to_owned(),
                ..FrameFixture::default()
            },
        ),
        (
            "daemon_unreachable",
            FrameFixture {
                query: "notes".to_owned(),
                notices: vec![
                    "tfiid cannot be reached: no daemon is listening on its socket".to_owned(),
                ],
                ..FrameFixture::default()
            },
        ),
        (
            "focus_failed",
            FrameFixture {
                query: "report".to_owned(),
                rows: report_rows().into_iter().take(4).collect(),
                selected_row: Some(2),
                notices: vec![
                    "The window could not be focused: the application did not answer in time"
                        .to_owned(),
                ],
                ..FrameFixture::default()
            },
        ),
        (
            "standing_notices",
            FrameFixture {
                query: String::new(),
                rows: note_rows(3),
                selected_row: Some(0),
                notices: vec![
                    "Accessibility is not granted, so the double tap cannot be seen: grant it in System Settings, Privacy and Security, Accessibility".to_owned(),
                    "The theme Thyme Night is applied below the contrast it needs: dim_text on panel_fill is 3.12".to_owned(),
                ],
                ..FrameFixture::default()
            },
        ),
    ];
    states.extend(edge_states());
    states
}

/// The states at the edges of the view model's: composing into an empty
/// query, more notices than the list holds, and a selected row that cannot
/// be focused.
fn edge_states() -> Vec<(&'static str, FrameFixture)> {
    vec![
        (
            "composing_from_empty",
            FrameFixture {
                marked_text: "\u{b4}".to_owned(),
                rows: note_rows(2),
                selected_row: Some(0),
                ..FrameFixture::default()
            },
        ),
        (
            "notices_overflowing",
            FrameFixture {
                query: "report".to_owned(),
                rows: report_rows(),
                selected_row: Some(0),
                notices: vec![
                    "The window could not be focused: the application did not answer in time".to_owned(),
                    "Accessibility is not granted, so the double tap cannot be seen: grant it in System Settings, Privacy and Security, Accessibility".to_owned(),
                    "The theme Thyme Night is applied below the contrast it needs: dim_text on panel_fill is 3.12".to_owned(),
                    "The browser tabs provider is not running".to_owned(),
                    "The editor tabs provider stopped answering".to_owned(),
                    "Screen Recording is not granted, so window titles of other applications are hidden".to_owned(),
                    "The search is longer than 512 characters".to_owned(),
                    "The editor tabs provider was refused: it sent a reply larger than the protocol allows".to_owned(),
                    "The theme file could not be read, so the built in theme is shown in its place".to_owned(),
                    "The drawn panel could not be drawn, so the native panel is shown in its place".to_owned(),
                ],
                ..FrameFixture::default()
            },
        ),
        (
            "unavailable_selected",
            FrameFixture {
                query: "report".to_owned(),
                rows: report_rows(),
                selected_row: Some(4),
                ..FrameFixture::default()
            },
        ),
    ]
}

/// The states drawn again under the system's increased contrast or reduced
/// transparency, which change colours and edges but not layout.
pub const CONTRAST_STATES: [&str; 2] = ["results", "standing_notices"];

/// The built in themes as the panel draws them when the system asks for
/// increased contrast or reduced transparency (`Theme.effective(under:)`):
/// Thyme's glow goes, its outline at least 1 wide; System's colours are
/// macOS's increased contrast colours, read on 13 December 2026 from
/// `PlatformTheme.resolvedColours(of:in:)` in a process whose own defaults
/// set `increaseContrast`, with `NSColor.systemBlue` as the accent.
pub fn contrast_themes() -> Vec<(&'static str, PanelTheme)> {
    let thyme = thyme_theme();
    vec![
        (
            "thyme_glow_off",
            PanelTheme {
                glow_strength: 0.0,
                outline_width: thyme.outline_width.max(1.0),
                ..thyme
            },
        ),
        (
            "system_increased_contrast_light",
            theme_from_file("system.json", Some(&SYSTEM_INCREASED_CONTRAST_LIGHT)),
        ),
        (
            "system_increased_contrast_dark",
            theme_from_file("system.json", Some(&SYSTEM_INCREASED_CONTRAST_DARK)),
        ),
    ]
}

fn golden_path(golden_name: &str) -> PathBuf {
    crate_directory()
        .join("testdata")
        .join("golden")
        .join(format!("{golden_name}.png"))
}

/// Converts premultiplied BGRA to straight RGBA, the form a PNG file holds,
/// so the golden images are also the previews.
fn straight_rgba(premultiplied_bgra: &[u8]) -> Vec<u8> {
    let mut converted = Vec::with_capacity(premultiplied_bgra.len());
    for pixel in premultiplied_bgra.as_chunks::<BYTES_PER_PIXEL>().0 {
        let alpha = u32::from(pixel[3]);
        for premultiplied in [pixel[2], pixel[1], pixel[0]] {
            let straight = (u32::from(premultiplied) * 255 + alpha / 2)
                .checked_div(alpha)
                .map_or(0, |value| value.min(255));
            converted.push(u8::try_from(straight).expect("bounded by min"));
        }
        converted.push(pixel[3]);
    }
    converted
}

fn write_png(path: &PathBuf, width: u32, height: u32, straight_pixels: &[u8]) {
    let file = File::create(path)
        .unwrap_or_else(|create_error| panic!("creating {}: {create_error}", path.display()));
    let mut encoder = png::Encoder::new(BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().expect("writing the PNG header");
    writer
        .write_image_data(straight_pixels)
        .expect("writing the PNG pixels");
}

struct GoldenImage {
    width: u32,
    height: u32,
    straight_rgba: Vec<u8>,
}

fn read_png(path: &PathBuf) -> Result<GoldenImage, String> {
    let encoded = std::fs::read(path).map_err(|open_error| {
        format!(
            "no golden image at {} ({open_error}); write it with {BLESS_VARIABLE}=1 and review it",
            path.display()
        )
    })?;
    let describe = |failure: &dyn std::fmt::Display| format!("{}: {failure}", path.display());
    let mut reader = png::Decoder::new(std::io::Cursor::new(encoded.as_slice()))
        .read_info()
        .map_err(|decode_error| describe(&decode_error))?;
    let mut straight_rgba = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| describe(&"too large"))?
    ];
    let frame = reader
        .next_frame(&mut straight_rgba)
        .map_err(|decode_error| describe(&decode_error))?;
    let eight_bit_rgba =
        frame.color_type == png::ColorType::Rgba && frame.bit_depth == png::BitDepth::Eight;
    if !eight_bit_rgba {
        return Err(describe(&"not an eight bit RGBA image"));
    }
    straight_rgba.truncate(frame.buffer_size());
    Ok(GoldenImage {
        width: frame.width,
        height: frame.height,
        straight_rgba,
    })
}

/// Writes the golden image when blessing, and otherwise compares with it.
pub fn check_against_golden(golden_name: &str, drawn_frame: &RenderedFrame) -> Result<(), String> {
    if std::env::var_os(BLESS_VARIABLE).is_some() {
        let size = drawn_frame.report.size;
        write_png(
            &golden_path(golden_name),
            size.width_pixels,
            size.height_pixels,
            &straight_rgba(&drawn_frame.pixels),
        );
        return Ok(());
    }
    compare_with_golden(golden_name, drawn_frame)
}

/// Compares a frame with its golden image, never writing it, so a planted
/// change can be checked even while blessing. The error names the first
/// pixel and channel that differ.
pub fn compare_with_golden(golden_name: &str, drawn_frame: &RenderedFrame) -> Result<(), String> {
    let golden = read_png(&golden_path(golden_name))?;
    let size = drawn_frame.report.size;
    if golden.width != size.width_pixels || golden.height != size.height_pixels {
        return Err(format!(
            "{golden_name}: golden image is {} by {}, drawn_frame {} by {}",
            golden.width, golden.height, size.width_pixels, size.height_pixels
        ));
    }
    let rendered_rgba = straight_rgba(&drawn_frame.pixels);
    let channel_names = ["red", "green", "blue", "alpha"];
    for (index, (rendered_value, golden_value)) in
        rendered_rgba.iter().zip(&golden.straight_rgba).enumerate()
    {
        if rendered_value.abs_diff(*golden_value) > GOLDEN_TOLERANCE_PER_CHANNEL {
            let pixel_index = u32::try_from(index / 4).expect("frames are bounded");
            return Err(format!(
                "{golden_name}: pixel ({}, {}) {} is {rendered_value}, golden {golden_value}",
                pixel_index % size.width_pixels,
                pixel_index / size.width_pixels,
                channel_names[index % 4],
            ));
        }
    }
    Ok(())
}

/// The pixel at a column and row of a frame, premultiplied BGRA.
pub fn pixel_at(drawn_frame: &RenderedFrame, column: u32, row: u32) -> [u8; BYTES_PER_PIXEL] {
    let width = drawn_frame.report.size.width_pixels;
    let index = usize::try_from(row * width + column).expect("frames are bounded");
    drawn_frame.pixels.as_chunks::<BYTES_PER_PIXEL>().0[index]
}

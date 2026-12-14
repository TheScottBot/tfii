//! Shared fixtures and checks for the tray icon tests: the theme colours as
//! the theme files and the platform give them, golden image comparison, and
//! WCAG contrast.

use std::fs::File;
use std::io::BufWriter;
use std::path::PathBuf;

use proptest::prelude::*;
use tfii_tray_icon::{BYTES_PER_PIXEL, ThemeColour, TrayIconColours, TrayIconImage};

/// The sizes the golden images are kept at: the macOS menu bar's 16 and 18
/// point icons at 100 percent, Windows' 16 and 32 pixel small icons, 22 for
/// 18 points at 125 percent, and 44 for 22 points at 200 percent.
pub const GOLDEN_SIZES: [u32; 5] = [16, 18, 22, 32, 44];

/// Each channel of a straight alpha pixel may differ from the golden image by
/// this much, so a rounding difference between hosts is not a failure while
/// any real change of colour or shape is.
pub const GOLDEN_TOLERANCE_PER_CHANNEL: u8 = 1;

/// Set to write the golden images instead of comparing with them. The
/// written images are reviewed by eye before they are kept.
const BLESS_VARIABLE: &str = "TFII_BLESS_GOLDEN_IMAGES";

fn crate_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn golden_path(golden_name: &str) -> PathBuf {
    crate_directory()
        .join("testdata")
        .join("golden")
        .join(format!("{golden_name}.png"))
}

/// Reads `shared/theme/thyme.json` itself, so the tests follow the theme file
/// rather than a copy of its values.
pub fn thyme_colours() -> TrayIconColours {
    let theme_path = crate_directory().join("../../theme/thyme.json");
    let theme_text = std::fs::read_to_string(&theme_path)
        .unwrap_or_else(|read_error| panic!("reading {}: {read_error}", theme_path.display()));
    let theme: serde_json::Value = serde_json::from_str(&theme_text)
        .unwrap_or_else(|parse_error| panic!("parsing {}: {parse_error}", theme_path.display()));
    let token = |token_name: &str| {
        let written = theme["tokens"][token_name]
            .as_str()
            .unwrap_or_else(|| panic!("thyme.json has no colour {token_name}"));
        parse_hex_colour(written)
    };
    TrayIconColours {
        panel_fill: token("panel_fill"),
        outline_colour: token("outline_colour"),
        primary_text: token("primary_text"),
    }
}

fn parse_hex_colour(written: &str) -> ThemeColour {
    let digits = written
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("{written} is not a #rrggbb colour"));
    let packed = u32::from_str_radix(digits, 16)
        .unwrap_or_else(|parse_error| panic!("{written}: {parse_error}"));
    ThemeColour::from_packed_rgb(packed).expect("six hexadecimal digits fit in 24 bits")
}

/// The System theme as macOS 27.2.1 resolves it, read on 12 December 2026
/// with `NSAppearance.performAsCurrentDrawingAppearance` and each colour
/// converted to sRGB: `panel_fill` is `windowBackgroundColor`; `outline_colour`
/// and `primary_text` are `separatorColor` and `labelColor`, which carry
/// alpha, composited over that background. Light, then dark.
pub fn system_resolved_colours() -> [(&'static str, TrayIconColours); 2] {
    [
        (
            "System, macOS light",
            TrayIconColours {
                panel_fill: parse_hex_colour("#ffffff"),
                outline_colour: parse_hex_colour("#e6e6e6"),
                primary_text: parse_hex_colour("#272727"),
            },
        ),
        (
            "System, macOS dark",
            TrayIconColours {
                panel_fill: parse_hex_colour("#1e1e1e"),
                outline_colour: parse_hex_colour("#393939"),
                primary_text: parse_hex_colour("#dddddd"),
            },
        ),
    ]
}

/// Any opaque colour, for property tests over any theme.
pub fn any_colour() -> impl Strategy<Value = ThemeColour> {
    any::<(u8, u8, u8)>().prop_map(|(red, green, blue)| ThemeColour::new(red, green, blue))
}

/// One pixel of a rendered image, as the image stores it: premultiplied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PremultipliedPixel {
    pub blue: u8,
    pub green: u8,
    pub red: u8,
    pub alpha: u8,
}

pub fn pixel_at(image: &TrayIconImage, column: u32, row: u32) -> PremultipliedPixel {
    let size_pixels = image.size().pixels();
    let offset = usize::try_from(row * size_pixels + column).expect("fits") * BYTES_PER_PIXEL;
    let pixels = image.pixels();
    PremultipliedPixel {
        blue: pixels[offset],
        green: pixels[offset + 1],
        red: pixels[offset + 2],
        alpha: pixels[offset + 3],
    }
}

/// An opaque pixel of exactly this colour.
pub fn opaque(colour: ThemeColour) -> PremultipliedPixel {
    PremultipliedPixel {
        blue: colour.blue,
        green: colour.green,
        red: colour.red,
        alpha: u8::MAX,
    }
}

/// The image's pixels, four bytes each: blue, green, red, alpha.
pub fn pixel_bytes(image: &TrayIconImage) -> &[[u8; BYTES_PER_PIXEL]] {
    image.pixels().as_chunks::<BYTES_PER_PIXEL>().0
}

/// Converts the image's premultiplied BGRA to straight RGBA, the form a PNG
/// file holds, so the golden images are also the previews.
pub fn straight_rgba(image: &TrayIconImage) -> Vec<u8> {
    let mut converted = Vec::with_capacity(image.pixels().len());
    for pixel in pixel_bytes(image) {
        let alpha = pixel[3];
        for premultiplied in [pixel[2], pixel[1], pixel[0]] {
            converted.push(unpremultiply(premultiplied, alpha));
        }
        converted.push(alpha);
    }
    converted
}

fn unpremultiply(premultiplied: u8, alpha: u8) -> u8 {
    if alpha == 0 {
        return 0;
    }
    let scaled = (u32::from(premultiplied) * 255 + u32::from(alpha) / 2) / u32::from(alpha);
    u8::try_from(scaled.min(255)).expect("bounded by min")
}

fn write_png(path: &PathBuf, size_pixels: u32, straight_pixels: &[u8]) {
    let file = File::create(path)
        .unwrap_or_else(|create_error| panic!("creating {}: {create_error}", path.display()));
    let mut encoder = png::Encoder::new(BufWriter::new(file), size_pixels, size_pixels);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("writing the PNG header");
    writer
        .write_image_data(straight_pixels)
        .expect("writing the PNG pixels");
}

fn read_png(path: &PathBuf) -> Result<(u32, Vec<u8>), String> {
    let contents = std::fs::read(path).map_err(|open_error| {
        format!(
            "no golden image at {} ({open_error}); write it with {BLESS_VARIABLE}=1 and review it",
            path.display()
        )
    })?;
    decode_png(&contents).map_err(|decode_error| format!("{}: {decode_error}", path.display()))
}

/// Decodes a square eight bit RGBA PNG, as the golden images and the app
/// icon's images are, to its width and straight RGBA pixels. Any other
/// form, and any damaged chunk, is an error.
pub fn decode_png(contents: &[u8]) -> Result<(u32, Vec<u8>), String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(contents))
        .read_info()
        .map_err(|decode_error| decode_error.to_string())?;
    let buffer_size = reader
        .output_buffer_size()
        .ok_or_else(|| "image too large".to_owned())?;
    let mut decoded = vec![0; buffer_size];
    let frame = reader
        .next_frame(&mut decoded)
        .map_err(|decode_error| decode_error.to_string())?;
    if frame.color_type != png::ColorType::Rgba
        || frame.bit_depth != png::BitDepth::Eight
        || frame.width != frame.height
    {
        return Err("not a square eight bit RGBA image".to_owned());
    }
    decoded.truncate(frame.buffer_size());
    Ok((frame.width, decoded))
}

/// Writes the golden image when blessing, and otherwise compares with it.
pub fn check_against_golden(golden_name: &str, image: &TrayIconImage) -> Result<(), String> {
    if std::env::var_os(BLESS_VARIABLE).is_some() {
        write_png(
            &golden_path(golden_name),
            image.size().pixels(),
            &straight_rgba(image),
        );
        return Ok(());
    }
    compare_with_golden(golden_name, image)
}

/// Compares the image with its golden image, never writing it, so a planted
/// change can be checked even while blessing. The error names the first
/// pixel and channel that differ.
pub fn compare_with_golden(golden_name: &str, image: &TrayIconImage) -> Result<(), String> {
    let path = golden_path(golden_name);
    let rendered = straight_rgba(image);
    let size_pixels = image.size().pixels();
    let (golden_size, golden) = read_png(&path)?;
    if golden_size != size_pixels || golden.len() != rendered.len() {
        return Err(format!(
            "{golden_name}: golden image is {golden_size} pixels, rendered {size_pixels}"
        ));
    }
    let channel_names = ["red", "green", "blue", "alpha"];
    for (index, (rendered_value, golden_value)) in rendered.iter().zip(&golden).enumerate() {
        if rendered_value.abs_diff(*golden_value) > GOLDEN_TOLERANCE_PER_CHANNEL {
            let pixel_index = u32::try_from(index / 4).expect("fits");
            return Err(format!(
                "{golden_name}: pixel ({}, {}) {} is {rendered_value}, golden {golden_value}",
                pixel_index % size_pixels,
                pixel_index / size_pixels,
                channel_names[index % 4],
            ));
        }
    }
    Ok(())
}

/// WCAG 2.x relative luminance of an sRGB colour.
fn relative_luminance(colour: ThemeColour) -> f64 {
    let linear = |channel: u8| {
        let encoded = f64::from(channel) / 255.0;
        if encoded <= 0.040_45 {
            encoded / 12.92
        } else {
            ((encoded + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(colour.red) + 0.7152 * linear(colour.green) + 0.0722 * linear(colour.blue)
}

/// WCAG 2.x contrast ratio, from 1 (none) to 21.
pub fn contrast_ratio(first: ThemeColour, second: ThemeColour) -> f64 {
    let first_luminance = relative_luminance(first);
    let second_luminance = relative_luminance(second);
    let (lighter, darker) = if first_luminance >= second_luminance {
        (first_luminance, second_luminance)
    } else {
        (second_luminance, first_luminance)
    };
    (lighter + 0.05) / (darker + 0.05)
}

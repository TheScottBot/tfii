//! The app icon's images: the iconset names `iconutil` expects, at every
//! size it names that the renderer can draw, and PNG files that decode to
//! exactly the renderer's pixels.

use tfii_tray_icon::{
    APP_ICONSET, BYTES_PER_PIXEL, MAXIMUM_TRAY_ICON_PIXELS, TrayIconImage, TrayIconSize,
    TrayIconState, encode_png, render_template_mask, render_tray_icon,
};

use crate::support::{decode_png, pixel_bytes, straight_rgba, thyme_colours};

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

#[test]
fn the_iconset_names_every_size_iconutil_takes_up_to_the_renderers_bound() {
    let listed: Vec<(&str, u32)> = APP_ICONSET
        .iter()
        .map(|entry| (entry.file_name, entry.pixels))
        .collect();
    assert_eq!(
        listed,
        [
            ("icon_16x16.png", 16),
            ("icon_16x16@2x.png", 32),
            ("icon_32x32.png", 32),
            ("icon_32x32@2x.png", 64),
            ("icon_128x128.png", 128),
            ("icon_128x128@2x.png", 256),
            ("icon_256x256.png", 256),
        ],
    );
    // iconutil's 256 at 2x and both 512s are left out because the renderer
    // stops at 256; macOS scales the largest image given up for them.
    assert!(TrayIconSize::new(512).is_err() && MAXIMUM_TRAY_ICON_PIXELS == 256);
}

#[test]
fn each_iconset_name_states_its_own_size() {
    for entry in APP_ICONSET {
        let stem = entry
            .file_name
            .strip_prefix("icon_")
            .and_then(|rest| rest.strip_suffix(".png"))
            .unwrap_or_else(|| panic!("{} is not an iconutil name", entry.file_name));
        let (points, scale) = match stem.strip_suffix("@2x") {
            Some(single) => (single, 2),
            None => (stem, 1),
        };
        let (width, height) = points
            .split_once('x')
            .unwrap_or_else(|| panic!("{} has no width by height", entry.file_name));
        assert_eq!(width, height, "{}", entry.file_name);
        let point_size: u32 = width.parse().expect("a whole number of points");
        assert_eq!(point_size * scale, entry.pixels, "{}", entry.file_name);
        assert!(
            TrayIconSize::new(entry.pixels).is_ok(),
            "{}",
            entry.file_name
        );
    }
}

/// Premultiplies straight RGBA back to the renderer's blue, green, red and
/// alpha, rounding to nearest.
fn premultiplied_bgra(straight: &[u8]) -> Vec<u8> {
    let premultiply = |channel: u8, alpha: u8| {
        let scaled = (u32::from(channel) * u32::from(alpha) + 127) / 255;
        u8::try_from(scaled).expect("at most 255")
    };
    let (pixels, _) = straight.as_chunks::<BYTES_PER_PIXEL>();
    pixels
        .iter()
        .flat_map(|&[red, green, blue, alpha]| {
            [
                premultiply(blue, alpha),
                premultiply(green, alpha),
                premultiply(red, alpha),
                alpha,
            ]
        })
        .collect()
}

fn check_round_trip(description: &str, image: &TrayIconImage) {
    let encoded = encode_png(image);
    let (decoded_size, decoded) =
        decode_png(&encoded).unwrap_or_else(|failure| panic!("{description}: {failure}"));
    assert_eq!(decoded_size, image.size().pixels(), "{description}");
    assert_eq!(
        decoded,
        straight_rgba(image),
        "{description}: straight pixels"
    );
    assert_eq!(
        premultiplied_bgra(&decoded),
        pixel_bytes(image).as_flattened(),
        "{description}: premultiplied again, the renderer's own bytes",
    );
}

#[test]
fn a_png_decodes_to_the_renderers_exact_pixels() {
    let colours = thyme_colours();
    // The iconset's sizes, both bounds, and an odd size, so a row's length
    // is not always a multiple of anything convenient; 256 spans several
    // of the encoder's blocks.
    for size_pixels in [8, 16, 17, 32, 64, 128, 255, 256] {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        for state in [TrayIconState::Active, TrayIconState::Muted] {
            check_round_trip(
                &format!("Thyme {state:?} at {size_pixels}"),
                &render_tray_icon(size, &colours, state),
            );
            check_round_trip(
                &format!("template {state:?} at {size_pixels}"),
                &render_template_mask(size, state),
            );
        }
    }
}

/// CRC-32 as PNG defines it, bit by bit, written apart from the encoder's.
fn reference_crc(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// zlib's Adler-32, written apart from the encoder's.
fn reference_adler(bytes: &[u8]) -> u32 {
    let (low, high) = bytes.iter().fold((1_u32, 0_u32), |(low, high), &byte| {
        let low = (low + u32::from(byte)) % 65_521;
        (low, (high + low) % 65_521)
    });
    high * 65_536 + low
}

#[test]
fn a_png_is_signed_ordered_and_every_chunk_checksummed() {
    let size = TrayIconSize::new(256).expect("in range");
    let image = render_tray_icon(size, &thyme_colours(), TrayIconState::Active);
    let encoded = encode_png(&image);
    assert!(encoded.starts_with(&PNG_SIGNATURE), "the PNG signature");
    let mut rest = &encoded[PNG_SIGNATURE.len()..];
    let mut chunk_types = Vec::new();
    let mut compressed = Vec::new();
    while !rest.is_empty() {
        let (length_bytes, after_length) = rest.split_first_chunk::<4>().expect("a length");
        let length = usize::try_from(u32::from_be_bytes(*length_bytes)).expect("fits");
        let (typed, after_body) = after_length.split_at(4 + length);
        let (crc_bytes, after_crc) = after_body.split_first_chunk::<4>().expect("a CRC");
        assert_eq!(
            u32::from_be_bytes(*crc_bytes),
            reference_crc(typed),
            "the CRC of chunk {}",
            chunk_types.len(),
        );
        if typed.starts_with(b"IDAT") {
            compressed.extend_from_slice(&typed[4..]);
        }
        chunk_types.push(String::from_utf8_lossy(&typed[..4]).into_owned());
        rest = after_crc;
    }
    assert_eq!(chunk_types.first().map(String::as_str), Some("IHDR"));
    assert_eq!(chunk_types.last().map(String::as_str), Some("IEND"));
    assert!(
        chunk_types[1..chunk_types.len() - 1]
            .iter()
            .all(|chunk_type| chunk_type == "IDAT"),
        "{chunk_types:?}",
    );
    // A decoder need not check the zlib stream's own checksum, so it is
    // checked here: over each row's filter byte, none, and its pixels.
    let row_length = 256 * BYTES_PER_PIXEL;
    let rows: Vec<u8> = straight_rgba(&image)
        .chunks(row_length)
        .flat_map(|row| std::iter::once(0).chain(row.iter().copied()))
        .collect();
    let (_, adler_bytes) = compressed.split_last_chunk::<4>().expect("a zlib checksum");
    assert_eq!(u32::from_be_bytes(*adler_bytes), reference_adler(&rows));
}

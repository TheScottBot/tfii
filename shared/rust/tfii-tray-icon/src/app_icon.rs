//! The app icon: the tray icon's interrobang, as macOS's `iconutil` takes it
//! to make an `.icns` file for an app bundle. The tray icon itself is drawn
//! at run time and no file of it is shipped (section 13); the app icon is a
//! separate artefact, made from the same drawing when a release is built,
//! so the panel app and the background items show the interrobang in
//! Finder and in System Settings.
//!
//! The PNG files are written here, with no dependency: the pixels are
//! stored uncompressed in zlib's stored blocks, which every decoder reads,
//! and `iconutil` compresses them again into the `.icns` file.

use crate::{BYTES_PER_PIXEL, TrayIconImage};

/// One image of an iconset folder: the file name `iconutil` expects and the
/// icon's size in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AppIconsetEntry {
    pub file_name: &'static str,
    pub pixels: u32,
}

/// Every image `iconutil` names whose size the renderer can draw: 16, 32,
/// 128 and 256 points, and 16, 32 and 128 at 2x. The 256 at 2x and both
/// 512s are left out, since the renderer stops at 256 pixels; macOS scales
/// the largest image given for them, and System Settings and the Finder's
/// usual views show the icon at 128 points or less.
pub const APP_ICONSET: [AppIconsetEntry; 7] = [
    AppIconsetEntry {
        file_name: "icon_16x16.png",
        pixels: 16,
    },
    AppIconsetEntry {
        file_name: "icon_16x16@2x.png",
        pixels: 32,
    },
    AppIconsetEntry {
        file_name: "icon_32x32.png",
        pixels: 32,
    },
    AppIconsetEntry {
        file_name: "icon_32x32@2x.png",
        pixels: 64,
    },
    AppIconsetEntry {
        file_name: "icon_128x128.png",
        pixels: 128,
    },
    AppIconsetEntry {
        file_name: "icon_128x128@2x.png",
        pixels: 256,
    },
    AppIconsetEntry {
        file_name: "icon_256x256.png",
        pixels: 256,
    },
];

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
/// Eight bits a channel, colour with alpha (RGBA), the standard compression
/// and filtering, no interlacing.
const BIT_DEPTH: u8 = 8;
const COLOUR_TYPE_RGBA: u8 = 6;
/// A zlib header for deflate with a 32 KiB window and no dictionary; its
/// check bits make it a multiple of 31.
const ZLIB_HEADER: [u8; 2] = [0x78, 0x01];
/// The most a stored deflate block holds.
const STORED_BLOCK_LIMIT: usize = 0xffff;
/// Each row opens with its filter type; none is used.
const FILTER_NONE: u8 = 0;

/// The image as a PNG file: eight bit RGBA with straight alpha, the form a
/// PNG holds, so each colour is the premultiplied one divided by its alpha,
/// rounded to nearest. Premultiplying again gives back the renderer's own
/// bytes exactly, since the rendered colour never exceeds its alpha.
#[must_use]
pub fn encode_png(image: &TrayIconImage) -> Vec<u8> {
    let side_pixels = image.size().pixels();
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&side_pixels.to_be_bytes());
    header.extend_from_slice(&side_pixels.to_be_bytes());
    header.extend_from_slice(&[BIT_DEPTH, COLOUR_TYPE_RGBA, 0, 0, 0]);

    let mut file = Vec::new();
    file.extend_from_slice(&PNG_SIGNATURE);
    write_chunk(&mut file, *b"IHDR", &header);
    write_chunk(&mut file, *b"IDAT", &zlib_stored(&filtered_rows(image)));
    write_chunk(&mut file, *b"IEND", &[]);
    file
}

/// The rows, top first, each opened by its filter type and holding straight
/// RGBA pixels.
fn filtered_rows(image: &TrayIconImage) -> Vec<u8> {
    let side_pixels = usize::from(image.size().side_pixels());
    let mut rows = Vec::with_capacity(image.pixels().len() + side_pixels);
    let (pixels, _) = image.pixels().as_chunks::<BYTES_PER_PIXEL>();
    // The smallest size is 8, so a row is never empty.
    for row in pixels.chunks(side_pixels) {
        rows.push(FILTER_NONE);
        for &[blue, green, red, alpha] in row {
            rows.extend_from_slice(&[
                unpremultiplied(red, alpha),
                unpremultiplied(green, alpha),
                unpremultiplied(blue, alpha),
                alpha,
            ]);
        }
    }
    rows
}

/// The colour divided by its alpha, rounded to nearest; a fully clear pixel
/// is black. At most 255 times 255 plus a half, so `u16` holds every step.
fn unpremultiplied(premultiplied: u8, alpha: u8) -> u8 {
    match u16::from(alpha) {
        0 => 0,
        divisor => {
            let rounded = (u16::from(premultiplied) * 255 + divisor / 2) / divisor;
            u8::try_from(rounded).unwrap_or(u8::MAX)
        }
    }
}

/// A zlib stream holding the bytes in stored deflate blocks.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let block_count = raw.len().div_ceil(STORED_BLOCK_LIMIT).max(1);
    let mut stream = Vec::with_capacity(raw.len() + 5 * block_count + 6);
    stream.extend_from_slice(&ZLIB_HEADER);
    let mut blocks = raw.chunks(STORED_BLOCK_LIMIT).peekable();
    if blocks.peek().is_none() {
        write_stored_block(&mut stream, &[], true);
    }
    while let Some(block) = blocks.next() {
        write_stored_block(&mut stream, block, blocks.peek().is_none());
    }
    stream.extend_from_slice(&adler32(raw).to_be_bytes());
    stream
}

/// One stored block: its final flag and type in the first byte (type 0, so
/// the block starts on a byte boundary), then its length and the length's
/// complement, least significant byte first, then the bytes.
fn write_stored_block(stream: &mut Vec<u8>, block: &[u8], is_final: bool) {
    let length = u16::try_from(block.len()).unwrap_or(u16::MAX);
    stream.push(u8::from(is_final));
    stream.extend_from_slice(&length.to_le_bytes());
    stream.extend_from_slice(&(!length).to_le_bytes());
    stream.extend_from_slice(block);
}

fn write_chunk(file: &mut Vec<u8>, chunk_type: [u8; 4], body: &[u8]) {
    let length = u32::try_from(body.len()).unwrap_or(u32::MAX);
    file.extend_from_slice(&length.to_be_bytes());
    let checked_start = file.len();
    file.extend_from_slice(&chunk_type);
    file.extend_from_slice(body);
    let crc = crc32(&file[checked_start..]);
    file.extend_from_slice(&crc.to_be_bytes());
}

/// CRC-32 with the polynomial PNG names, a table entry per byte value.
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = crc32_table();
    let mut crc = u32::MAX;
    for &byte in bytes {
        let index = usize::from(u8::try_from((crc ^ u32::from(byte)) & 0xff).unwrap_or(0));
        crc = TABLE[index] ^ (crc >> 8);
    }
    !crc
}

const fn crc32_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut entry = 0;
    while entry < 256 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the entry is below 256, so it fits"
        )]
        let mut value = entry as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                (value >> 1) ^ 0xedb8_8320
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[entry] = value;
        entry += 1;
    }
    table
}

/// zlib's Adler-32 of the uncompressed bytes.
fn adler32(bytes: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    let mut low = 1_u32;
    let mut high = 0_u32;
    for &byte in bytes {
        low = (low + u32::from(byte)) % MODULUS;
        high = (high + low) % MODULUS;
    }
    (high << 16) | low
}

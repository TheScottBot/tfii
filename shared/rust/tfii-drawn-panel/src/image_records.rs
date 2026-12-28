//! The records of a font's `sbix` table that `harfrust`'s reader passes over.
//! `Apple Color Emoji` keeps an emoji that faces right as a record of type
//! `flip`, which holds the number of the glyph it mirrors.

use harfrust::GlyphId;

/// More tables than any real font has.
const MAXIMUM_TABLES_SEARCHED: usize = 256;

fn number_16(bytes: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    Some(u16::from_be_bytes(bytes.get(at..end)?.try_into().ok()?))
}

fn number_32(bytes: &[u8], at: usize) -> Option<usize> {
    let end = at.checked_add(4)?;
    let number = u32::from_be_bytes(bytes.get(at..end)?.try_into().ok()?);
    usize::try_from(number).ok()
}

/// The file from the start of the face's `sbix` table.
pub(crate) fn image_table(file: &[u8], face_index: u32) -> Option<&[u8]> {
    let face = if file.starts_with(b"ttcf") {
        number_32(file, usize::try_from(face_index).ok()? * 4 + 12)?
    } else {
        0
    };
    let tables = usize::from(number_16(file, face.checked_add(4)?)?);
    let table = (0..tables.min(MAXIMUM_TABLES_SEARCHED))
        .map(|table| face + 12 + table * 16)
        .find(|record| file.get(*record..*record + 4) == Some(b"sbix"))?;
    file.get(number_32(file, table + 8)?..)
}

/// What a strike has for a glyph, where that is not an image itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageRecord {
    /// The mirror image of this glyph's.
    Mirrored(GlyphId),
    /// Of any other type.
    Other,
}

pub(crate) fn image_record(table: &[u8], strike: usize, glyph: GlyphId) -> Option<ImageRecord> {
    let strike = table.get(number_32(table, strike.checked_mul(4)?.checked_add(8)?)?..)?;
    let place = usize::try_from(glyph.to_u32()).ok()?.checked_mul(4)?;
    let start = number_32(strike, place.checked_add(4)?)?;
    let end = number_32(strike, place.checked_add(8)?)?;
    // Two places in pixels come before the type.
    let record = strike.get(start..end)?.get(4..)?;
    Some(match record.strip_prefix(b"flip") {
        Some(mirrored) => ImageRecord::Mirrored(GlyphId::from(number_16(mirrored, 0)?)),
        None => ImageRecord::Other,
    })
}

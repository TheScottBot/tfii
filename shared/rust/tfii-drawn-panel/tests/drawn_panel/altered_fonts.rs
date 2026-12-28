//! The vendored font with one of its tables replaced, for fonts no real
//! file gives: one that has a character the theme's font lacks, one that
//! cannot be shaped with, and ones that measure or place a glyph otherwise.

/// Where a font file's table records start, and the length of each.
const TABLE_RECORDS_START: usize = 12;
const TABLE_RECORD_BYTES: usize = 16;

/// Where the font's record of the table `tag` starts.
fn record_of(font: &[u8], tag: [u8; 4]) -> usize {
    let table_count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    (0..table_count)
        .map(|record| TABLE_RECORDS_START + record * TABLE_RECORD_BYTES)
        .find(|start| font[*start..start + 4] == tag)
        .expect("the font has the table")
}

/// `font` with the table `tag`, which it must have, replaced: the new one is
/// put at the end of the file and the table's record names it there.
pub fn with_table(font: &[u8], tag: [u8; 4], table: &[u8]) -> Vec<u8> {
    let record_start = record_of(font, tag);
    let mut altered = font.to_vec();
    altered.resize(font.len().next_multiple_of(4), 0);
    let table_start = u32::try_from(altered.len()).expect("a small font");
    let table_length = u32::try_from(table.len()).expect("a small table");
    altered[record_start + 8..record_start + 12].copy_from_slice(&table_start.to_be_bytes());
    altered[record_start + 12..record_start + 16].copy_from_slice(&table_length.to_be_bytes());
    altered.extend_from_slice(table);
    altered
}

/// The glyph the vendored font draws a character with.
pub fn glyph_of(font: &[u8], character: char) -> u16 {
    ttf_parser::Face::parse(font, 0)
        .expect("the vendored font parses")
        .glyph_index(character)
        .expect("the vendored font has the character")
        .0
}

fn big_endian(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

/// The font with a `cmap` that has `characters` alone, each drawn as the
/// letter A.
pub fn having_only(font: &[u8], characters: &[char]) -> Vec<u8> {
    let drawn: Vec<_> = characters.iter().map(|written| (*written, 'A')).collect();
    drawing_only(font, &drawn)
}

/// The font with a `cmap` that has the first character of each pair alone,
/// drawn as the letter that is the second.
pub fn drawing_only(font: &[u8], drawn: &[(char, char)]) -> Vec<u8> {
    having_only_maps(font, &[(WINDOWS_FULL_UNICODE, drawn)])
}

/// A platform and one of its encodings, as a `cmap` names them.
pub type MapEncoding = [u16; 2];
pub const UNICODE_FULL: MapEncoding = [0, 4];
pub const WINDOWS_FULL_UNICODE: MapEncoding = [3, 10];

/// The font with a `cmap` of several maps, in the order of their encodings,
/// each having some characters, each drawn as the letter beside it.
pub fn having_only_maps(font: &[u8], maps: &[(MapEncoding, &[(char, char)])]) -> Vec<u8> {
    let map_count = u16::try_from(maps.len()).expect("a few maps");
    let mut table = big_endian(&[0, map_count]);
    let mut subtables = Vec::new();
    let subtables_start = 4 + 8 * maps.len();
    for (encoding, drawn) in maps {
        let start = u32::try_from(subtables_start + subtables.len()).expect("small maps");
        table.extend(big_endian(encoding));
        table.extend(start.to_be_bytes());
        let mut sorted = drawn.to_vec();
        sorted.sort_unstable();
        let group_count = u32::try_from(sorted.len()).expect("a few characters");
        // Format 12: its length, no language, then a group a character.
        subtables.extend(big_endian(&[12, 0]));
        for value in [16 + 12 * group_count, 0, group_count] {
            subtables.extend(value.to_be_bytes());
        }
        for (character, letter) in sorted {
            let glyph = u32::from(glyph_of(font, letter));
            for value in [u32::from(character), u32::from(character), glyph] {
                subtables.extend(value.to_be_bytes());
            }
        }
    }
    table.extend(subtables);
    with_table(font, *b"cmap", &table)
}

/// How many times over the font below doubles a letter A: past any bound a
/// shaper has on a text's length.
const DOUBLINGS: u16 = 24;

/// A `GSUB` or `GPOS` with one feature, used in every script, that does
/// each of `lookup_list`'s lookups in turn.
fn layout_table(feature: [u8; 4], lookup_count: u16, lookup_list: &[u8]) -> Vec<u8> {
    let script_list = big_endian(&[
        1, 0x4446, 0x4c54, 8, // One script, `DFLT`, 8 bytes in,
        4, 0, // whose one language system
        0, 0xffff, 1, 0, // has the first feature.
    ]);
    let mut feature_list = big_endian(&[1]);
    feature_list.extend(feature);
    feature_list.extend(big_endian(&[8, 0, lookup_count]));
    feature_list.extend((0..lookup_count).flat_map(u16::to_be_bytes));
    let header_bytes = 10;
    let features_start = header_bytes + script_list.len();
    let lookups_start = features_start + feature_list.len();
    let mut table = big_endian(&[1, 0, 10]);
    for start in [features_start, lookups_start] {
        table.extend(u16::try_from(start).expect("a small table").to_be_bytes());
    }
    for list in [&script_list, &feature_list, lookup_list] {
        table.extend(list);
    }
    table
}

/// The font with a `GSUB` whose substitutions, each sound, replace the glyph
/// of the letter A with two of it, `DOUBLINGS` times one after another. A
/// text with the glyph cannot be shaped, and any other text can.
pub fn failing_to_shape(font: &[u8]) -> Vec<u8> {
    let glyph = glyph_of(font, 'A');
    // Every lookup is the same one, which follows their offsets.
    let mut lookup_list = big_endian(&[DOUBLINGS]);
    lookup_list.extend((0..DOUBLINGS).flat_map(|_| (2 + 2 * DOUBLINGS).to_be_bytes()));
    lookup_list.extend(big_endian(&[
        2, 0, 1, 8, // A multiple substitution, its one subtable 8 bytes in,
        1, 8, 1, 14, // with its coverage and its one sequence:
        1, 1, glyph, // the glyph
        2, glyph, glyph, // becomes two.
    ]));
    with_table(
        font,
        *b"GSUB",
        &layout_table(*b"ccmp", DOUBLINGS, &lookup_list),
    )
}

/// The font with a `GPOS` that draws the letter A so many units to the right
/// of its place and above it, taking the room it takes without.
pub fn moving_the_letter_a(font: &[u8], [right, up]: [u16; 2]) -> Vec<u8> {
    let glyph = glyph_of(font, 'A');
    let lookup_list = big_endian(&[
        1, 4, // One lookup, 4 bytes in:
        1, 0, 1, 8, // a single adjustment, its one subtable 8 bytes in,
        1, 10, 3, right, up, // with its coverage, and both its offsets,
        1, 1, glyph, // for the glyph.
    ]);
    with_table(font, *b"GPOS", &layout_table(*b"kern", 1, &lookup_list))
}

/// The font with its glyphs as they are and another number of units to the
/// em, so that all of it is drawn larger or smaller.
pub fn with_units_per_em(font: &[u8], units_per_em: u16) -> Vec<u8> {
    let record = record_of(font, *b"head");
    let [start, length] = [record + 8, record + 12].map(|field| {
        let value = font[field..field + 4].try_into().expect("four bytes");
        usize::try_from(u32::from_be_bytes(value)).expect("within the font")
    });
    let mut head = font[start..start + length].to_vec();
    head[18..20].copy_from_slice(&units_per_em.to_be_bytes());
    with_table(font, *b"head", &head)
}

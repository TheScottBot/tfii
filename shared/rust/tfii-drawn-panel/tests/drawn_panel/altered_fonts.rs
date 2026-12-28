//! The vendored font with one of its tables replaced, for fonts no real
//! file gives: one that has a character the theme's font lacks, one that
//! cannot be shaped with, ones that measure or place a glyph otherwise, and
//! ones with characters and no way to draw them.

use harfrust::{Font, GlyphId};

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
    let glyph = read(font)
        .charmap()
        .map_unicode(character)
        .expect("the vendored font has the character");
    u16::try_from(glyph.to_u32()).expect("a font has at most 65,535 glyphs")
}

fn read(font: &[u8]) -> Font {
    Font::new(font.to_vec(), 0).expect("the vendored font reads")
}

/// Where a table's bytes are in the file.
fn table_range(font: &[u8], tag: [u8; 4]) -> std::ops::Range<usize> {
    let record = record_of(font, tag);
    let [start, length] = [record + 8, record + 12].map(|field| {
        let value = font[field..field + 4].try_into().expect("four bytes");
        usize::try_from(u32::from_be_bytes(value)).expect("within the font")
    });
    start..start + length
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
    let mut head = font[table_range(font, *b"head")].to_vec();
    head[18..20].copy_from_slice(&units_per_em.to_be_bytes());
    with_table(font, *b"head", &head)
}

/// The font with its outlines in a table no reader here draws, as `PingFang`
/// has its own on macOS 27: every character is there, and none can be drawn.
pub fn without_outlines(font: &[u8]) -> Vec<u8> {
    renaming_table(font, *b"glyf", *b"hvgl")
}

/// The font with one of its tables under a name that nothing reads.
pub fn without_table(font: &[u8], tag: [u8; 4]) -> Vec<u8> {
    renaming_table(font, tag, *b"none")
}

fn renaming_table(font: &[u8], tag: [u8; 4], name: [u8; 4]) -> Vec<u8> {
    let record = record_of(font, tag);
    let mut altered = font.to_vec();
    altered[record..record + 4].copy_from_slice(&name);
    altered
}

/// Where each glyph's outline starts within `glyf`, and where the last ends.
fn outline_starts(font: &[u8]) -> Vec<u32> {
    let locations = &font[table_range(font, *b"loca")];
    let head = &font[table_range(font, *b"head")];
    if head[51] == 0 {
        let halves = locations.as_chunks::<2>().0.iter();
        halves
            .map(|half| u32::from(u16::from_be_bytes(*half)) * 2)
            .collect()
    } else {
        let starts = locations.as_chunks::<4>().0.iter();
        starts.map(|start| u32::from_be_bytes(*start)).collect()
    }
}

/// The font with other outlines for some glyphs, each the bytes given.
fn with_outlines(font: &[u8], outlines: &[(u16, &[u8])]) -> Vec<u8> {
    let starts = outline_starts(font);
    let old = &font[table_range(font, *b"glyf")];
    let mut glyphs = Vec::new();
    let mut locations = Vec::new();
    for (glyph, place) in (0_u16..).zip(starts.windows(2)) {
        locations.extend(u32::try_from(glyphs.len()).expect("small").to_be_bytes());
        let [start, end] = [place[0], place[1]].map(|place| usize::try_from(place).expect("small"));
        let replaced = outlines.iter().find(|(replaced, _)| *replaced == glyph);
        glyphs.extend(replaced.map_or(&old[start..end], |(_, outline)| outline));
        glyphs.resize(glyphs.len().next_multiple_of(4), 0);
    }
    locations.extend(u32::try_from(glyphs.len()).expect("small").to_be_bytes());
    let mut head = font[table_range(font, *b"head")].to_vec();
    head[50..52].copy_from_slice(&1_u16.to_be_bytes());
    let altered = with_table(font, *b"glyf", &glyphs);
    with_table(&with_table(&altered, *b"loca", &locations), *b"head", &head)
}

/// The font whose glyph for each character has no outline, as a space's.
pub fn drawing_blank(font: &[u8], characters: &[char]) -> Vec<u8> {
    let blank: Vec<(u16, &[u8])> = characters
        .iter()
        .map(|character| (glyph_of(font, *character), [].as_slice()))
        .collect();
    with_outlines(font, &blank)
}

/// The font whose glyph for the character is an outline that ends before it
/// says it does, so that it cannot be read.
pub fn with_a_damaged_outline(font: &[u8], character: char) -> Vec<u8> {
    let cut_short = big_endian(&[1, 0, 0, 600, 700, 400]);
    with_outlines(font, &[(glyph_of(font, character), &cut_short)])
}

/// The font whose glyph for the character is a line from its origin and back,
/// which has an outline and no area.
pub fn with_a_line_for_an_outline(font: &[u8], character: char, to: [u16; 2]) -> Vec<u8> {
    // One contour of three points on the curve, the last two the same, its
    // places written as 16 bits each.
    let [across, up] = to;
    let mut outline = big_endian(&[1, 0, 0, across, up, 2, 0]);
    outline.extend([1, 1, 1]);
    outline.extend(big_endian(&[0, across, 0, 0, up, 0]));
    with_outlines(font, &[(glyph_of(font, character), &outline)])
}

/// The font whose glyph for the character is a round shape gone around 10,000
/// times, one contour of 40,000 points that are all off the curve.
pub fn with_an_enormous_outline(font: &[u8], character: char) -> Vec<u8> {
    const TURNS: u16 = 10_000;
    let back = (-600_i16).cast_unsigned();
    let mut outline = big_endian(&[1, 0, 0, 600, 600, TURNS * 4 - 1, 0]);
    outline.extend(vec![0; usize::from(TURNS) * 4]);
    for turn in [[600, 0, back, 0], [0, 600, 0, back]] {
        outline.extend(big_endian(&turn).repeat(usize::from(TURNS)));
    }
    with_outlines(font, &[(glyph_of(font, character), &outline)])
}

/// The font with a `GSUB` that puts one glyph in place of the letters, which
/// follow one another in the text: that of the character `drawn_as`.
pub fn joining(font: &[u8], letters: &[char], drawn_as: char) -> Vec<u8> {
    let glyphs: Vec<u16> = letters
        .iter()
        .map(|letter| glyph_of(font, *letter))
        .collect();
    let letter_count = u16::try_from(glyphs.len()).expect("a few letters");
    let mut lookup_list = big_endian(&[
        1,
        4, // One lookup, 4 bytes in:
        4,
        0,
        1,
        8, // a ligature substitution, its one subtable 8 bytes in,
        1,
        8,
        1,
        14, // with its coverage and its one set:
        1,
        1,
        glyphs[0], // the first letter,
        1,
        4, // and in the set one ligature, 4 bytes in,
        glyph_of(font, drawn_as),
        letter_count, // of all of them.
    ]);
    lookup_list.extend(big_endian(&glyphs[1..]));
    with_table(font, *b"GSUB", &layout_table(*b"ccmp", 1, &lookup_list))
}

/// A collection file of the fonts, in their order.
pub fn collection(fonts: &[&[u8]]) -> Vec<u8> {
    let count = u32::try_from(fonts.len()).expect("a few fonts");
    let mut file = b"ttcf\0\x01\0\0".to_vec();
    file.extend(count.to_be_bytes());
    let mut start = file.len() + 4 * fonts.len();
    let starts: Vec<usize> = fonts
        .iter()
        .map(|font| {
            let next = (start + font.len()).next_multiple_of(4);
            std::mem::replace(&mut start, next)
        })
        .collect();
    for start in &starts {
        file.extend(u32::try_from(*start).expect("small").to_be_bytes());
    }
    for (start, font) in starts.iter().zip(fonts) {
        file.resize(*start, 0);
        let mut font = font.to_vec();
        let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
        for table in 0..tables {
            // Each table's place is from the start of the file.
            let place = 12 + 16 * table + 8;
            let within = u32::from_be_bytes(font[place..place + 4].try_into().expect("four"));
            let moved = within + u32::try_from(*start).expect("small");
            font[place..place + 4].copy_from_slice(&moved.to_be_bytes());
        }
        file.extend(font);
    }
    file
}

/// A glyph's image in an `sbix` table: its corner's place, across and up
/// from the glyph's origin, its type, and its file, which for the type
/// `flip` is the number of the glyph it mirrors.
pub struct GlyphImageFile<'file> {
    pub character: char,
    pub corner: [u16; 2],
    pub kind: [u8; 4],
    pub file: &'file [u8],
}

/// The font, its outlines gone, with images for some characters in strikes
/// of so many pixels to the em each.
pub fn drawing_images(font: &[u8], strikes: &[(u16, &[GlyphImageFile])]) -> Vec<u8> {
    let glyph_count = read(font).num_glyphs();
    let mut table = big_endian(&[1, 1]);
    table.extend(u32::try_from(strikes.len()).expect("a few").to_be_bytes());
    let mut strike_tables = Vec::new();
    for (pixels_per_em, images) in strikes {
        let start = 8 + 4 * strikes.len() + strike_tables.len();
        table.extend(u32::try_from(start).expect("small").to_be_bytes());
        let mut offsets = Vec::new();
        let mut files = Vec::new();
        let files_start = 4 + 4 * (glyph_count + 1);
        for glyph in 0..=glyph_count {
            let start = files_start + u32::try_from(files.len()).expect("small");
            offsets.extend(start.to_be_bytes());
            let drawn = |image: &&GlyphImageFile| {
                read(font).charmap().map_unicode(image.character) == Some(GlyphId::new(glyph))
            };
            if let Some(image) = images.iter().find(drawn) {
                files.extend(big_endian(&image.corner));
                files.extend(image.kind);
                files.extend(image.file);
            }
        }
        strike_tables.extend(big_endian(&[*pixels_per_em, 72]));
        strike_tables.extend(offsets);
        strike_tables.extend(files);
    }
    table.extend(strike_tables);
    let imageless = without_outlines(font);
    renaming_table(
        &with_table(&imageless, *b"GPOS", &table),
        *b"GPOS",
        *b"sbix",
    )
}

/// The font, its outlines gone, with one image as Google's fonts have them,
/// in `CBDT` and `CBLC`, in a strike of so many pixels to the em. The image is
/// a square, and its corner here is its top left.
pub fn drawing_a_google_image(
    font: &[u8],
    pixels_per_em: u8,
    side: u8,
    image: &GlyphImageFile,
) -> Vec<u8> {
    let glyph = glyph_of(font, image.character);
    let [left, top] = image
        .corner
        .map(|place| u8::try_from(place).expect("small"));
    let file_length = u32::try_from(image.file.len()).expect("small");
    let mut images = big_endian(&[3, 0]);
    images.extend([side, side, left, top, side]);
    images.extend(file_length.to_be_bytes());
    images.extend(image.file);
    let words =
        |words: &[u32]| -> Vec<u8> { words.iter().flat_map(|word| word.to_be_bytes()).collect() };
    let mut places = big_endian(&[3, 0]);
    // One strike, whose list of one table starts after its 48 bytes.
    places.extend(words(&[1, 56, 24, 1, 0]));
    places.extend([0; 24]);
    places.extend(big_endian(&[glyph, glyph]));
    places.extend([pixels_per_em, pixels_per_em, 32, 1]);
    places.extend(big_endian(&[glyph, glyph]));
    // The table: format 1, of images in format 17, the first 4 bytes in.
    places.extend(words(&[8]));
    places.extend(big_endian(&[1, 17]));
    places.extend(words(&[4, 0, 9 + file_length]));
    let imageless = without_outlines(font);
    let with_images = with_table(&imageless, *b"GPOS", &images);
    let with_places = with_table(&with_images, *b"GDEF", &places);
    let renamed = renaming_table(&with_places, *b"GPOS", *b"CBDT");
    renaming_table(&renamed, *b"GDEF", *b"CBLC")
}

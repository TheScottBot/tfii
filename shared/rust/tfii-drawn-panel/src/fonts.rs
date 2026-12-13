//! The fonts a frame is drawn from: the theme's font, then the system's
//! fallback fonts in the order the platform gives them (CoreText's cascade
//! list on macOS, DirectWrite's fallback on Windows). The renderer only
//! borrows their bytes; the platform owns them, usually as mapped files, so
//! a large font such as `Apple Color Emoji` is never copied.

use crate::DrawnPanelError;
use crate::bounds::MAXIMUM_FALLBACK_FONTS;
use rustybuzz::ttf_parser;

/// One face: a font file's bytes, and which face of a collection it is.
#[derive(Clone, Copy, Debug)]
pub struct FontSource<'font> {
    pub bytes: &'font [u8],
    pub face_index: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct PanelFonts<'font> {
    /// The theme's font, which every character it has is drawn in.
    pub primary: FontSource<'font>,
    /// Tried in order for each character the theme's font lacks.
    pub fallbacks: &'font [FontSource<'font>],
}

impl PanelFonts<'_> {
    pub(crate) fn check(&self) -> Result<(), DrawnPanelError> {
        if self.fallbacks.len() > MAXIMUM_FALLBACK_FONTS {
            return Err(DrawnPanelError::TooManyFallbackFonts {
                maximum: MAXIMUM_FALLBACK_FONTS,
            });
        }
        Ok(())
    }
}

/// Collections hold a few dozen faces at most; a file claiming more is
/// searched no further than this.
const MAXIMUM_FACES_SEARCHED: u32 = 1024;

/// The bytes of a collection's header before its table of face offsets.
const COLLECTION_HEADER_BYTES: u64 = 12;

/// Whether the bytes can hold the face at all, checked before `ttf-parser`
/// reads them: OpenType's offsets are 32 bits, so a file past 4 GiB is not
/// a font, and a collection's table of faces must lie within the file and
/// hold the face asked for. `ttf-parser` asserts the first two in a debug
/// build, so a collection whose header claims 2^32 - 1 faces would panic.
fn face_is_addressable(bytes: &[u8], face_index: u32) -> bool {
    let Ok(length) = u32::try_from(bytes.len()) else {
        return false;
    };
    if !bytes.starts_with(b"ttcf") {
        return true;
    }
    let Some(count_bytes) = bytes.get(8..12) else {
        return false;
    };
    let face_count = u32::from_be_bytes([
        count_bytes[0],
        count_bytes[1],
        count_bytes[2],
        count_bytes[3],
    ]);
    let table_end = COLLECTION_HEADER_BYTES + u64::from(face_count) * 4;
    face_index < face_count && table_end <= u64::from(length)
}

/// Reads one face for its tables, or `None` when the bytes cannot hold it.
pub(crate) fn read_face(bytes: &[u8], face_index: u32) -> Option<ttf_parser::Face<'_>> {
    if !face_is_addressable(bytes, face_index) {
        return None;
    }
    ttf_parser::Face::parse(bytes, face_index).ok()
}

/// Reads one face for shaping, or `None` when the bytes cannot hold it.
fn read_shaping_face(bytes: &[u8], face_index: u32) -> Option<rustybuzz::Face<'_>> {
    if !face_is_addressable(bytes, face_index) {
        return None;
    }
    rustybuzz::Face::from_slice(bytes, face_index).filter(|face| face.units_per_em() > 0)
}

fn postscript_name_of(face: &ttf_parser::Face) -> Option<String> {
    name_of(face, ttf_parser::name_id::POST_SCRIPT_NAME)
}

/// The face's name with this ID, as `postscript_name_of` reads it.
fn name_of(face: &ttf_parser::Face, wanted_id: u16) -> Option<String> {
    let names = face.names();
    let records = || {
        names
            .into_iter()
            .filter(move |name| name.name_id == wanted_id)
    };
    // A PostScript name is ASCII, so a Macintosh record is read as it is
    // when the font has no Unicode one, as some of Apple's fonts do not.
    records()
        .filter(ttf_parser::name::Name::is_unicode)
        .find_map(|name| name.to_string())
        .or_else(|| {
            records()
                .find(|name| name.name.is_ascii())
                .map(|name| name.name.iter().map(|byte| char::from(*byte)).collect())
        })
}

/// The name IDs of the PostScript names a variable face's named instances
/// carry in its `fvar` table, read with every offset checked.
fn instance_postscript_name_ids(face: &ttf_parser::Face) -> Vec<u16> {
    let Some(table) = face.raw_face().table(ttf_parser::Tag::from_bytes(b"fvar")) else {
        return Vec::new();
    };
    let read_u16 = |offset: usize| {
        table
            .get(offset..offset + 2)
            .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
    };
    let (
        Some(axes_offset),
        Some(axis_count),
        Some(axis_size),
        Some(instance_count),
        Some(instance_size),
    ) = (
        read_u16(4),
        read_u16(8),
        read_u16(10),
        read_u16(12),
        read_u16(14),
    )
    else {
        return Vec::new();
    };
    let instance_size = usize::from(instance_size);
    // An instance carries a PostScript name ID only when its record has
    // room for one after its coordinates.
    let name_offset_in_record = 4 + 4 * usize::from(axis_count);
    if instance_size < name_offset_in_record + 2 {
        return Vec::new();
    }
    let instances_start =
        usize::from(axes_offset) + usize::from(axis_size) * usize::from(axis_count);
    (0..usize::from(instance_count))
        .filter_map(|instance| {
            read_u16(instances_start + instance * instance_size + name_offset_in_record)
        })
        .collect()
}

/// Whether the face carries the PostScript name, as its own or as one of
/// its named instances'.
fn carries_postscript_name(face: &ttf_parser::Face, postscript_name: &str) -> bool {
    postscript_name_of(face).as_deref() == Some(postscript_name)
        || instance_postscript_name_ids(face)
            .into_iter()
            .any(|name_id| name_of(face, name_id).as_deref() == Some(postscript_name))
}

/// Which face of a font file carries this PostScript name: CoreText names a
/// fallback font by its file and PostScript name, not by its index within a
/// collection such as `Hiragino Sans GB.ttc`, and the name may be a named
/// instance's of a variable face, which is drawn at its default instance. A
/// file holding one face is that face whatever the name, since a variable
/// font such as `SFNS.ttf` gives each named instance a PostScript name of
/// its own. `None` when no face of a collection carries the name, or the
/// bytes are not a font.
#[must_use]
pub fn face_index_for_postscript_name(bytes: &[u8], postscript_name: &str) -> Option<u32> {
    let Some(face_count) = ttf_parser::fonts_in_collection(bytes) else {
        return read_face(bytes, 0).map(|_| 0);
    };
    (0..face_count.min(MAXIMUM_FACES_SEARCHED)).find(|face_index| {
        read_face(bytes, *face_index)
            .is_some_and(|face| carries_postscript_name(&face, postscript_name))
    })
}

/// A face read for shaping, read once per frame and only when needed.
enum FaceSlot<'font> {
    NotYetRead,
    Unreadable,
    Read(Box<rustybuzz::Face<'font>>),
}

/// The fonts of one frame, read as they are needed: the theme's font at
/// once, since nothing draws without it, and a fallback font the first time
/// a character the fonts before it lack is met.
pub(crate) struct FontSet<'font> {
    sources: Vec<FontSource<'font>>,
    faces: Vec<FaceSlot<'font>>,
    /// Shaping plans made this frame, by font, direction, script and
    /// language. Making a plan costs far more than shaping a short piece,
    /// and text that changes direction or font at every character would
    /// otherwise make one per character.
    plans: Vec<(PlanKey, rustybuzz::ShapePlan)>,
}

/// What a shaping plan depends on.
#[derive(PartialEq)]
struct PlanKey {
    font_index: usize,
    direction: rustybuzz::Direction,
    script: rustybuzz::Script,
    language: Option<rustybuzz::Language>,
}

/// Plans kept a frame at most: each font has at most a few directions and
/// scripts in one frame, and past this a plan is made and not kept.
const MAXIMUM_PLANS: usize = 256;

impl<'font> FontSet<'font> {
    pub(crate) fn new(fonts: &PanelFonts<'font>) -> Result<Self, DrawnPanelError> {
        fonts.check()?;
        let mut sources = Vec::with_capacity(1 + fonts.fallbacks.len());
        sources.push(fonts.primary);
        sources.extend_from_slice(fonts.fallbacks);
        let mut faces: Vec<FaceSlot> = sources.iter().map(|_| FaceSlot::NotYetRead).collect();
        let primary = read_shaping_face(fonts.primary.bytes, fonts.primary.face_index)
            .ok_or(DrawnPanelError::PrimaryFontUnreadable)?;
        faces[0] = FaceSlot::Read(Box::new(primary));
        Ok(Self {
            sources,
            faces,
            plans: Vec::new(),
        })
    }

    /// Shapes a buffer whose direction is set with one font, through a plan
    /// kept for the rest of the frame. `None` when the font cannot be read.
    pub(crate) fn shape(
        &mut self,
        font_index: usize,
        mut buffer: rustybuzz::UnicodeBuffer,
    ) -> Option<(rustybuzz::GlyphBuffer, i32)> {
        buffer.guess_segment_properties();
        let key = PlanKey {
            font_index,
            direction: buffer.direction(),
            script: buffer.script(),
            language: buffer.language(),
        };
        self.face(font_index)?;
        let FaceSlot::Read(face) = &self.faces[font_index] else {
            return None;
        };
        let units_per_em = face.units_per_em();
        if let Some((_, plan)) = self.plans.iter().find(|(known, _)| *known == key) {
            return Some((rustybuzz::shape_with_plan(face, plan, buffer), units_per_em));
        }
        let plan = rustybuzz::ShapePlan::new(
            face,
            key.direction,
            Some(key.script),
            key.language.as_ref(),
            &[],
        );
        let shaped = rustybuzz::shape_with_plan(face, &plan, buffer);
        if self.plans.len() < MAXIMUM_PLANS {
            self.plans.push((key, plan));
        }
        Some((shaped, units_per_em))
    }

    pub(crate) fn face(&mut self, font_index: usize) -> Option<&rustybuzz::Face<'font>> {
        let slot = self.faces.get_mut(font_index)?;
        if matches!(slot, FaceSlot::NotYetRead) {
            let source = self.sources[font_index];
            *slot = read_shaping_face(source.bytes, source.face_index)
                .map_or(FaceSlot::Unreadable, |face| FaceSlot::Read(Box::new(face)));
        }
        match slot {
            FaceSlot::Read(face) => Some(face),
            FaceSlot::NotYetRead | FaceSlot::Unreadable => None,
        }
    }

    pub(crate) fn covers(&mut self, font_index: usize, character: char) -> bool {
        self.face(font_index).is_some_and(|face| {
            face.glyph_index(character)
                .is_some_and(|glyph| glyph.0 != 0)
        })
    }

    /// The first font, the theme's then each fallback in order, that has the
    /// character.
    pub(crate) fn first_covering(&mut self, character: char) -> Option<usize> {
        (0..self.sources.len()).find(|font_index| self.covers(*font_index, character))
    }

    pub(crate) fn first_covering_both(&mut self, first: char, second: char) -> Option<usize> {
        (0..self.sources.len())
            .find(|font_index| self.covers(*font_index, first) && self.covers(*font_index, second))
    }

    /// Every fallback font read so far that could not be read as a font.
    /// All are read before a frame's report is written, so none is missed.
    pub(crate) fn unreadable_fallbacks(&mut self) -> u32 {
        let mut unreadable = 0;
        for font_index in 1..self.sources.len() {
            if self.face(font_index).is_none() {
                unreadable += 1;
            }
        }
        unreadable
    }

    /// Which fonts these are, by where their bytes are, so glyph images kept
    /// from an earlier frame are dropped when the fonts change.
    pub(crate) fn identity(&self) -> Vec<(usize, usize, u32)> {
        self.sources
            .iter()
            .map(|source| {
                (
                    source.bytes.as_ptr().addr(),
                    source.bytes.len(),
                    source.face_index,
                )
            })
            .collect()
    }
}

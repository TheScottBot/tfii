//! The fonts a frame is drawn from: the theme's font, then the system's
//! fallback fonts in the order the platform gives them (CoreText's cascade
//! list on macOS, DirectWrite's fallback on Windows). The renderer reads
//! their bytes where they are, usually in mapped files, and never copies
//! them, so a font as large as `Apple Color Emoji` costs nothing to give.

use std::sync::Arc;

use harfrust::{Buffer, Direction, ShapeOptions, ShapePlan, ShaperFont};

use crate::DrawnPanelError;
use crate::bounds::MAXIMUM_FALLBACK_FONTS;

/// Whatever owns a font file's bytes: a mapped file, a `Vec` or a static
/// slice. `harfrust` keeps a share of the owner while it reads the font, and
/// has no way to read bytes it is only lent for a while.
pub type FontBytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

/// One face: a font file's bytes, and which face of a collection it is.
/// Cloning it shares the bytes. The renderer lets go of every share before
/// a call returns, so nothing of a font is held between frames.
#[derive(Clone)]
pub struct FontSource {
    pub bytes: FontBytes,
    pub face_index: u32,
}

impl FontSource {
    /// A face of the font whose bytes `owner` gives, which must be the same
    /// bytes each time it is asked.
    pub fn new(owner: impl AsRef<[u8]> + Send + Sync + 'static, face_index: u32) -> Self {
        Self {
            bytes: Arc::new(owner),
            face_index,
        }
    }

    pub(crate) fn font_bytes(&self) -> &[u8] {
        (*self.bytes).as_ref()
    }
}

/// Names the face and the length of its file, not the bytes.
impl std::fmt::Debug for FontSource {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FontSource")
            .field("length", &self.font_bytes().len())
            .field("face_index", &self.face_index)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub struct PanelFonts<'font> {
    /// The theme's font, which every character it has is drawn in.
    pub primary: FontSource,
    /// Tried in order for each character the theme's font lacks.
    pub fallbacks: &'font [FontSource],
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

/// A face read once per frame, and only when needed.
struct ReadFace<'font> {
    tables: ttf_parser::Face<'font>,
    /// The same face as `harfrust` reads it, sharing the font's bytes, with
    /// what it works out about the font's layout tables.
    shaping: harfrust::Font,
    /// Whether shaping with it has failed in this frame. It is not tried
    /// again, since a font that fails can take long to do so.
    failed_to_shape: bool,
}

impl<'font> ReadFace<'font> {
    /// `None` when the bytes cannot hold the face.
    fn read(source: &'font FontSource) -> Option<Self> {
        let tables = read_face(source.font_bytes(), source.face_index)
            .filter(|face| face.units_per_em() > 0)?;
        let shaping = harfrust::Font::new(Arc::clone(&source.bytes), source.face_index)?;
        Some(Self {
            tables,
            shaping,
            failed_to_shape: false,
        })
    }
}

enum FaceSlot<'font> {
    NotYetRead,
    Unreadable,
    Read(Box<ReadFace<'font>>),
}

/// The fonts of one frame, read as they are needed: the theme's font at
/// once, since nothing draws without it, and a fallback font the first time
/// a character the fonts before it lack is met.
pub(crate) struct FontSet<'font> {
    sources: Vec<&'font FontSource>,
    faces: Vec<FaceSlot<'font>>,
    /// Shaping plans made this frame, by font, direction and
    /// script. Making a plan costs far more than shaping a short piece,
    /// and text that changes direction or font at every character would
    /// otherwise make one per character.
    plans: Vec<(PlanKey, ShapePlan)>,
    /// The text being shaped, then its glyphs, kept so that its memory is
    /// used again.
    buffer: Buffer,
    /// How many fonts have failed to shape a text in this frame.
    failed_fonts: usize,
}

/// What a shaping plan depends on. The language is left out, since no text's
/// language is known here.
#[derive(PartialEq)]
struct PlanKey {
    font_index: usize,
    direction: Direction,
    script: Option<harfrust::Script>,
}

/// Plans kept a frame at most: each font has at most a few directions and
/// scripts in one frame, and past this a plan is made and not kept.
const MAXIMUM_PLANS: usize = 256;

impl<'font> FontSet<'font> {
    pub(crate) fn new(fonts: &'font PanelFonts<'font>) -> Result<Self, DrawnPanelError> {
        fonts.check()?;
        let sources: Vec<&FontSource> = std::iter::once(&fonts.primary)
            .chain(fonts.fallbacks)
            .collect();
        let mut faces: Vec<FaceSlot> = sources.iter().map(|_| FaceSlot::NotYetRead).collect();
        let primary =
            ReadFace::read(&fonts.primary).ok_or(DrawnPanelError::PrimaryFontUnreadable)?;
        faces[0] = FaceSlot::Read(Box::new(primary));
        Ok(Self {
            sources,
            faces,
            plans: Vec::new(),
            buffer: Buffer::new(),
            failed_fonts: 0,
        })
    }

    /// Shapes text of one direction with one font, through a plan kept for
    /// the rest of the frame, and gives its glyphs with the font's units per
    /// em. `None` when the font cannot be read, or cannot shape the text; a
    /// font that fails so is left out for the rest of the frame.
    pub(crate) fn shape(
        &mut self,
        font_index: usize,
        text: &str,
        direction: Direction,
    ) -> Option<(&Buffer, u16)> {
        let face = self.read(font_index)?;
        if face.failed_to_shape {
            return None;
        }
        let units_per_em = face.tables.units_per_em();
        // A share of the font, not a copy of it.
        let font = face.shaping.clone();
        self.buffer.clear();
        self.buffer.push_str(text);
        self.buffer.set_direction(direction);
        self.buffer.guess_segment_properties();
        let key = PlanKey {
            font_index,
            direction,
            script: self.buffer.script(),
        };
        let known = self.plans.iter().position(|(known, _)| *known == key);
        let made = known
            .is_none()
            .then(|| ShapePlan::new(&font, direction, key.script, None, &[]));
        let plan = known.map(|place| &self.plans[place].1).or(made.as_ref());
        let outcome = harfrust::shape(
            &ShaperFont::new(&font),
            &mut self.buffer,
            ShapeOptions::new().plan(plan),
        );
        // Past its bounds on work and length, `harfrust` stops and says so
        // only through the buffer, whose glyphs are then not all there.
        let shaped = outcome.is_ok() && self.buffer.allocation_successful();
        if let Some(plan) = made
            && self.plans.len() < MAXIMUM_PLANS
        {
            self.plans.push((key, plan));
        }
        if !shaped {
            if let Some(FaceSlot::Read(face)) = self.faces.get_mut(font_index) {
                face.failed_to_shape = true;
                self.failed_fonts += 1;
            }
            return None;
        }
        Some((&self.buffer, units_per_em))
    }

    /// Does `work` until no font fails to shape a text during it, so that all
    /// it measures and places is with the same fonts. A font fails once a
    /// frame at most, so this ends.
    pub(crate) fn with_settled_fonts<Done>(
        &mut self,
        mut work: impl FnMut(&mut Self) -> Done,
    ) -> Done {
        loop {
            let failed_before = self.failed_fonts;
            let done = work(self);
            if self.failed_fonts == failed_before {
                return done;
            }
        }
    }

    fn read(&mut self, font_index: usize) -> Option<&ReadFace<'font>> {
        let slot = self.faces.get_mut(font_index)?;
        if matches!(slot, FaceSlot::NotYetRead) {
            *slot = ReadFace::read(self.sources[font_index])
                .map_or(FaceSlot::Unreadable, |face| FaceSlot::Read(Box::new(face)));
        }
        match slot {
            FaceSlot::Read(face) => Some(face),
            FaceSlot::NotYetRead | FaceSlot::Unreadable => None,
        }
    }

    pub(crate) fn face(&mut self, font_index: usize) -> Option<&ttf_parser::Face<'font>> {
        self.read(font_index).map(|face| &face.tables)
    }

    /// Whether the font was read and has not failed in this frame.
    pub(crate) fn can_shape(&mut self, font_index: usize) -> bool {
        self.read(font_index)
            .is_some_and(|face| !face.failed_to_shape)
    }

    /// Whether text with the character can be drawn in the font, by the
    /// character map it is shaped with: `ttf-parser` takes some fonts'
    /// characters from a map that `harfrust` passes over.
    pub(crate) fn covers(&mut self, font_index: usize, character: char) -> bool {
        self.read(font_index).is_some_and(|face| {
            !face.failed_to_shape
                && face
                    .shaping
                    .charmap()
                    .map_unicode(u32::from(character))
                    .is_some_and(|glyph| glyph.to_u32() != 0)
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

    /// Every fallback font that could not be read as a font, or failed to
    /// shape text it has the characters of. All are read before a frame's
    /// report is written, so none is missed.
    pub(crate) fn unusable_fallbacks(&mut self) -> u32 {
        let mut unusable = 0;
        for font_index in 1..self.sources.len() {
            if self
                .read(font_index)
                .is_none_or(|face| face.failed_to_shape)
            {
                unusable += 1;
            }
        }
        unusable
    }

    /// Which fonts these are, by where their bytes are, so glyph images kept
    /// from an earlier frame are dropped when the fonts change.
    pub(crate) fn identity(&self) -> Vec<(usize, usize, u32)> {
        self.sources
            .iter()
            .map(|source| {
                let bytes = source.font_bytes();
                (bytes.as_ptr().addr(), bytes.len(), source.face_index)
            })
            .collect()
    }
}

//! The fonts a frame is drawn from: the theme's font, then the system's
//! fallback fonts in the order the platform gives them (CoreText's cascade
//! list on macOS, DirectWrite's fallback on Windows). The renderer reads
//! their bytes where they are, usually in mapped files, and never copies
//! them, so a font as large as `Apple Color Emoji` costs nothing to give.

use std::collections::HashMap;
use std::sync::Arc;

use harfrust::font::name::NameId;
use harfrust::font::{Font, Format, Kind};
use harfrust::{Buffer, Direction, ShapeOptions, ShapePlan, ShaperFont};

use crate::DrawnPanelError;
use crate::bounds::{INK_WORK_OF_A_GLYPH, MAXIMUM_FALLBACK_FONTS, MAXIMUM_INK_WORK};
use crate::characters::{continues_cluster, is_seen};
use crate::glyph::{DrawnFace, shows_ink};
use crate::image_records::image_table;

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

/// Reads one face, or `None` when the bytes cannot hold it, or lack a table
/// every font has: `head`, with units per em within `OpenType`'s bounds,
/// `hhea` and `maxp`. `harfrust` alone reads more, such as Type 1 fonts, and
/// stands values of its own in for the tables that are not there.
pub(crate) fn read_face(source: &FontSource) -> Option<Font> {
    let font = Font::new(Arc::clone(&source.bytes), source.face_index)?;
    let metrics = font.metrics();
    let is_whole = metrics.raw_units_per_em == metrics.units_per_em
        && metrics.num_glyphs > 0
        && metrics.hhea_line.is_some();
    (matches!(font.kind(), Kind::Sfnt(..)) && is_whole).then_some(font)
}

/// Whether the face carries the PostScript name, as its own or as one of
/// its named instances'.
fn carries_postscript_name(font: &Font, postscript_name: &str) -> bool {
    let names = font.names();
    std::iter::once(NameId::POSTSCRIPT_NAME)
        .chain(
            font.named_instances()
                .iter()
                .filter_map(|instance| instance.postscript_name()),
        )
        .filter_map(|name_id| names.get(name_id))
        .flat_map(|name| name.iter())
        .any(|written| written.name().chars().eq(postscript_name.chars()))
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
pub fn face_index_for_postscript_name(bytes: &FontBytes, postscript_name: &str) -> Option<u32> {
    let read = |face_index| {
        read_face(&FontSource {
            bytes: Arc::clone(bytes),
            face_index,
        })
    };
    let file = (**bytes).as_ref();
    if !file.starts_with(b"ttcf") {
        return read(0).map(|_| 0);
    }
    let Some(Format::Sfnt(face_count)) = Format::new(file) else {
        return None;
    };
    (0..face_count.min(MAXIMUM_FACES_SEARCHED)).find(|face_index| {
        read(*face_index).is_some_and(|font| carries_postscript_name(&font, postscript_name))
    })
}

/// A face read once per frame, and only when needed.
struct ReadFace<'font> {
    font: Font,
    image_table: Option<&'font [u8]>,
    /// Whether shaping with it has failed in this frame. It is not tried
    /// again, since a font that fails can take long to do so.
    failed_to_shape: bool,
    /// Whether anything is seen of each glyph asked about in this frame.
    ink: HashMap<u32, bool>,
}

impl<'font> ReadFace<'font> {
    fn read(source: &'font FontSource) -> Option<Self> {
        Some(Self {
            font: read_face(source)?,
            image_table: image_table(source.font_bytes(), source.face_index),
            failed_to_shape: false,
            ink: HashMap::new(),
        })
    }

    fn drawn(&self) -> DrawnFace<'_> {
        DrawnFace {
            font: &self.font,
            image_table: self.image_table,
        }
    }

    /// Whether anything is seen of the glyph. Past the bound on `work`, which
    /// is that of the whole frame, it is taken as seen.
    fn shows_ink(&mut self, glyph_id: u32, work: &mut usize) -> bool {
        if let Some(known) = self.ink.get(&glyph_id) {
            return *known;
        }
        if *work >= MAXIMUM_INK_WORK {
            return true;
        }
        let (is_seen, points) = shows_ink(self.drawn(), glyph_id);
        *work += points + INK_WORK_OF_A_GLYPH;
        self.ink.insert(glyph_id, is_seen);
        is_seen
    }

    /// The glyph the font has for the character, before any shaping.
    fn glyph_of(&self, character: char) -> Option<u32> {
        let glyph = self.font.charmap().map_unicode(character)?;
        Some(glyph.to_u32())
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
    /// The work done in this frame to tell which glyphs are seen.
    ink_work: usize,
}

/// A text shaped with one font.
pub(crate) struct ShapedText {
    pub(crate) glyphs: Buffer,
    pub(crate) units_per_em: u16,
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
            ink_work: 0,
        })
    }

    /// Shapes text of one direction with one font, through a plan kept for
    /// the rest of the frame. `None` when the font cannot be read, or cannot
    /// shape the text; a font that fails so is left out for the rest of the
    /// frame. The glyphs' memory is used again once given to `take_back`.
    pub(crate) fn shape(
        &mut self,
        font_index: usize,
        text: &str,
        direction: Direction,
    ) -> Option<ShapedText> {
        let face = self.read(font_index)?;
        if face.failed_to_shape {
            return None;
        }
        // A share of the font, not a copy of it.
        let font = face.font.clone();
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
        Some(ShapedText {
            glyphs: std::mem::take(&mut self.buffer),
            units_per_em: font.units_per_em(),
        })
    }

    pub(crate) fn take_back(&mut self, shaped: ShapedText) {
        self.buffer = shaped.glyphs;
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

    fn read(&mut self, font_index: usize) -> Option<&mut ReadFace<'font>> {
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

    pub(crate) fn font(&mut self, font_index: usize) -> Option<&Font> {
        self.read(font_index).map(|face| &face.font)
    }

    /// Whether the font was read and has not failed in this frame.
    pub(crate) fn can_shape(&mut self, font_index: usize) -> bool {
        self.read(font_index)
            .is_some_and(|face| !face.failed_to_shape)
    }

    /// The font as its glyphs are drawn from it.
    pub(crate) fn drawn(&mut self, font_index: usize) -> Option<DrawnFace<'_>> {
        self.read(font_index).map(|face| face.drawn())
    }

    /// Whether the font draws the character: it has a glyph for it, and
    /// something is seen of the glyph, unless nothing is to be seen. A mark
    /// is taken as drawn, since fonts have blank glyphs for marks that
    /// shaping joins to their letters.
    pub(crate) fn covers(&mut self, font_index: usize, character: char) -> bool {
        let mut work = self.ink_work;
        let covers = self.read(font_index).is_some_and(|face| {
            !face.failed_to_shape
                && face.glyph_of(character).is_some_and(|glyph| {
                    !is_seen(character)
                        || continues_cluster(character)
                        || face.shows_ink(glyph, &mut work)
                })
        });
        self.ink_work = work;
        covers
    }

    /// The glyph the font has for the character, before any shaping.
    pub(crate) fn glyph_of(&mut self, font_index: usize, character: char) -> Option<u32> {
        self.read(font_index)?.glyph_of(character)
    }

    pub(crate) fn count(&self) -> usize {
        self.sources.len()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Fonts of enormous outlines are not gone through for each character of
    /// a frame: past the bound a glyph is taken as seen, and one drawn blank
    /// is then counted. The bound is one for all the fonts of the frame.
    #[test]
    fn past_the_frames_bound_on_work_a_glyph_is_taken_as_seen() {
        let bytes: &'static [u8] =
            include_bytes!("../../../../third_party/jetbrainsmono/JetBrainsMono-Regular.ttf");
        let source = FontSource::new(bytes, 0);
        let [mut one, mut other] = [(); 2].map(|()| ReadFace::read(&source).expect("it reads"));
        let [space, letter] = [' ', 'e'].map(|character| one.glyph_of(character).expect("mapped"));
        let mut work = 0;
        assert!(one.shows_ink(letter, &mut work));
        assert!(work > INK_WORK_OF_A_GLYPH + 10);
        work = MAXIMUM_INK_WORK - 1;
        assert!(!one.shows_ink(space, &mut work));
        assert!(work >= MAXIMUM_INK_WORK);
        assert!(other.shows_ink(space, &mut work));
        assert!(!one.shows_ink(space, &mut work), "what is known stays");

        let fonts = PanelFonts {
            primary: source.clone(),
            fallbacks: std::slice::from_ref(&source),
        };
        let mut set = FontSet::new(&fonts).expect("it reads");
        assert!(set.covers(0, 'e') && set.covers(1, 'e'));
        assert!(set.ink_work > 2 * INK_WORK_OF_A_GLYPH);
    }
}

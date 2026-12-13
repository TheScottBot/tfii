//! Which windows are published, and what is said about each (sections 4 and
//! 9). The rule lives here once: a window is published only with a title and
//! either the standard window subrole or a report that it is minimised,
//! whatever its subrole then, from an application with a bundle identifier
//! and a name, every value within the schema's bounds.
//!
//! The minimised case is the author's decision of 13 December 2026 (T7a):
//! experiment 16 found a minimised Firefox window reporting the subrole
//! `AXDialog`, so the standard subrole alone dropped it from search while
//! minimised, and the window experiment 2 restores could not be found. A
//! dialog, sheet or panel that is not minimised is still withheld; one that
//! reports itself minimised, which is rare, is published like any other
//! titled minimised window.
//!
//! A value past its bound is refused, never truncated (datum 0.10): a
//! shortened title would be a title the window never had.

use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{
    Anchors, Application, Bounds, BundleIdentifier, Continuity, DisplayName, Focusability, Icon,
    Kind, KindDeclaration, LocalId, MetadataEntry, MetadataList, ProvidedThing, ThingDetails,
    Title,
};

use crate::provider_values::{
    MINIMISED_METADATA_NAME, MINIMISED_VALUE, NOT_MINIMISED_VALUE, STANDARD_WINDOW_SUBROLE,
    WINDOW_KIND, WINDOW_KIND_DISPLAY_NAME,
};
use crate::window_system::{ProcessIdentifier, RunningApplication, WindowFrame, WindowReading};

/// Why a window or an application's windows are not published. Each is a
/// counter category (datum 0.15), never a log of the window itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unpublishable {
    /// Neither a standard window nor minimised (T7a): a window of another
    /// subrole that reports itself minimised is not this. Its counter,
    /// `not_a_standard_window`, means the same.
    NotAStandardWindow,
    Untitled,
    TitlePastBound,
    NoBundleIdentifier,
    BundleIdentifierPastBound,
    NoApplicationName,
    ApplicationNamePastBound,
}

impl Unpublishable {
    /// The counter category.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::NotAStandardWindow => "not_a_standard_window",
            Self::Untitled => "untitled",
            Self::TitlePastBound => "title_past_bound",
            Self::NoBundleIdentifier => "no_bundle_identifier",
            Self::BundleIdentifierPastBound => "bundle_identifier_past_bound",
            Self::NoApplicationName => "no_application_name",
            Self::ApplicationNamePastBound => "application_name_past_bound",
        }
    }
}

/// An application whose windows may be published.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedApplication {
    pub process_id: ProcessIdentifier,
    pub bundle_identifier: BundleIdentifier,
    pub display_name: DisplayName,
}

/// A window's frame in whole points, each within the schema's bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WholeFrame {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

/// Everything published about one window. Compared as a whole, so a change
/// to any part of it is a change to publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowFacts {
    pub application: PublishedApplication,
    pub title: Title,
    pub minimised: bool,
    /// Absent when the frame could not be read or lies past the schema's
    /// coordinate bounds; the frame is an optional anchor, so the window is
    /// still published without it.
    pub frame: Option<WholeFrame>,
}

/// The application's identity, if its windows may be published.
///
/// # Errors
///
/// When it has no bundle identifier or name, or either is past its bound.
pub fn publishable_application(
    application: &RunningApplication,
) -> Result<PublishedApplication, Unpublishable> {
    let bundle_identifier = application
        .bundle_identifier
        .as_deref()
        .filter(|identifier| !identifier.is_empty())
        .ok_or(Unpublishable::NoBundleIdentifier)?;
    let bundle_identifier = BundleIdentifier::try_from(bundle_identifier)
        .map_err(|_| Unpublishable::BundleIdentifierPastBound)?;
    let display_name = application
        .display_name
        .as_deref()
        .filter(|name| shows_anything(name))
        .ok_or(Unpublishable::NoApplicationName)?;
    let display_name =
        DisplayName::try_from(display_name).map_err(|_| Unpublishable::ApplicationNamePastBound)?;
    Ok(PublishedApplication {
        process_id: application.process_id,
        bundle_identifier,
        display_name,
    })
}

/// Whether `text` shows anything at all. Text of only white space, control
/// characters and characters that draw nothing (zero width spaces and joiners,
/// direction marks and isolates, the byte order mark, the soft hyphen, and
/// the Hangul fillers) reads as blank, so a window titled only with them is
/// untitled. Section 12's terminal stripping in the command line
/// (`products/tfii-cli/src/terminal_text.rs`) removes C0, DEL and C1 and its
/// `DISGUISING_CHARACTERS`: the Arabic letter mark, zero width characters
/// and direction marks, the line and paragraph separators, the bidirectional
/// embeddings, overrides and isolates, the invisible operators and the byte
/// order mark. Every one of those reads as blank here too; this set is wider,
/// adding the soft hyphen, the variation selectors, the Hangul fillers and
/// the other characters below that draw nothing. It is kept here because no
/// shared crate holds such a set and products may not depend on each other,
/// so the two overlap until a shared crate holds one.
#[must_use]
pub fn shows_anything(text: &str) -> bool {
    text.chars().any(|character| {
        !(character.is_whitespace() || character.is_control() || draws_nothing(character))
    })
}

/// Unicode's default ignorable characters that a title may carry, plus the
/// Hangul fillers, which are letters by category but draw nothing.
fn draws_nothing(character: char) -> bool {
    matches!(
        character,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fff8}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

/// The facts to publish about one window, if it may be published.
///
/// # Errors
///
/// When it is neither a standard window nor minimised, has no title, or its
/// title is past the bound.
pub fn window_facts<Window>(
    application: &PublishedApplication,
    reading: &WindowReading<Window>,
) -> Result<WindowFacts, Unpublishable> {
    if !reading.minimised && reading.subrole.as_deref() != Some(STANDARD_WINDOW_SUBROLE) {
        return Err(Unpublishable::NotAStandardWindow);
    }
    let title = reading
        .title
        .as_deref()
        .filter(|title| shows_anything(title))
        .ok_or(Unpublishable::Untitled)?;
    let title = Title::try_from(title).map_err(|_| Unpublishable::TitlePastBound)?;
    Ok(WindowFacts {
        application: application.clone(),
        title,
        minimised: reading.minimised,
        frame: reading.frame.and_then(whole_frame),
    })
}

/// A frame in whole points, if every part lies within the schema's bounds.
/// Rounded to the nearest point, since the Accessibility API reports
/// fractional points on scaled displays.
#[must_use]
pub fn whole_frame(frame: WindowFrame) -> Option<WholeFrame> {
    let whole = WholeFrame {
        left: whole_points(frame.left)?,
        top: whole_points(frame.top)?,
        width: whole_points(frame.width)?,
        height: whole_points(frame.height)?,
    };
    schema_bounds(whole).map(|_| whole)
}

/// A value rounded to whole points, if it is a finite number within the
/// range an `i64` holds exactly.
fn whole_points(value: f64) -> Option<i64> {
    // Past two to the 53rd an f64 no longer holds every integer, and the
    // schema's bounds are a million, so anything that large is refused here.
    const LARGEST_EXACT: f64 = 9_007_199_254_740_991.0;
    let rounded = value.round();
    if rounded.is_finite() && rounded.abs() <= LARGEST_EXACT {
        // The check above keeps the value inside the range `i64` holds.
        #[allow(clippy::cast_possible_truncation)]
        Some(rounded as i64)
    } else {
        None
    }
}

/// The frame as the schema's bounds type, if each part fits it.
fn schema_bounds(frame: WholeFrame) -> Option<Bounds> {
    Some(Bounds {
        x: BoundedInteger::new(frame.left)?,
        y: BoundedInteger::new(frame.top)?,
        width: BoundedInteger::new(frame.width)?,
        height: BoundedInteger::new(frame.height)?,
    })
}

/// The Thing for one window.
#[must_use]
pub fn provided_thing(local_id: &LocalId, facts: &WindowFacts) -> ProvidedThing {
    let minimised = if facts.minimised {
        MINIMISED_VALUE
    } else {
        NOT_MINIMISED_VALUE
    };
    let metadata = MetadataList::new(vec![MetadataEntry {
        name: constant_text(MINIMISED_METADATA_NAME),
        value: constant_text(minimised),
        searchable: false,
    }]);
    let details = ThingDetails {
        anchors: Some(Anchors {
            bounds: facts.frame.and_then(schema_bounds),
            process_id: BoundedInteger::new(i64::from(facts.application.process_id)),
            window_number: None,
            window_title: Some(facts.title.clone()),
        }),
        application: Application {
            bundle_identifier: facts.application.bundle_identifier.clone(),
            display_name: facts.application.display_name.clone(),
        },
        focusable: Focusability::Focusable,
        icon: Some(Icon::Bundle {
            bundle_identifier: facts.application.bundle_identifier.clone(),
        }),
        kind: constant_text(WINDOW_KIND),
        metadata,
        title: facts.title.clone(),
    };
    ProvidedThing {
        details,
        local_id: local_id.clone(),
        // A window is the top of its own tree: its application is not a
        // Thing this provider reports.
        parent_local_id: None,
    }
}

/// The kind this provider declares in its hello.
#[must_use]
pub fn window_kind_declaration() -> KindDeclaration {
    KindDeclaration {
        continuity: Continuity::Session,
        display_name: Some(constant_text(WINDOW_KIND_DISPLAY_NAME)),
        kind: constant_text::<Kind>(WINDOW_KIND),
    }
}

/// A generated string value from one of this product's constants, each well
/// within its bound.
pub(crate) fn constant_text<Value: TryFrom<String>>(text: &str) -> Value {
    Value::try_from(text.to_owned())
        .unwrap_or_else(|_| unreachable!("the constant {text} is within its schema bound"))
}

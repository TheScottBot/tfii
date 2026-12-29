//! Which windows are published, and what is said about each (sections 4 and
//! 9, specification revision 27). The rule is close to Alt+Tab's: a window
//! is published when it is a visible top level window with a title, unless
//! it is a tool window, is owned by another window, or never activates, each
//! of those overridden by `WS_EX_APPWINDOW`; it has a size unless it is
//! minimised; it is not cloaked, unless the shell cloaks it only because it
//! is on another virtual desktop; and it is not one of tfii's own windows.
//!
//! Each exclusion is a named predicate, so each is tested alone. Those over
//! a [`WindowReading`] are [`EXCLUSIONS`], which [`exclusion`] applies in one
//! fixed order, so a window withheld for several reasons is counted under
//! the first. The last condition, tfii's own windows, is a predicate over
//! the window's process, [`is_tfii_executable`], applied when the process is
//! described, after every reading predicate: the executable is read only for
//! a window that passes the rest, and is known once per process.
//!
//! A browser's window is published without its title, which names the page in
//! front ([`BROWSER_EXECUTABLES`]).
//!
//! A value past its bound is refused, never truncated (datum 0.10): a
//! shortened title would be a title the window never had.

use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{
    Anchors, Application, Bounds, BundleIdentifier, Continuity, Coordinate, DisplayName, Extent,
    Focusability, Icon, KindDeclaration, LocalId, MetadataEntry, MetadataList, ProvidedThing,
    ThingDetails,
};

use tfii_provider_support::window_title::PublishedTitle;

use crate::provider_values::{
    BROWSER_EXECUTABLES, MINIMISED_ENTRY, MINIMISED_NO, MINIMISED_YES, TFII_EXECUTABLES,
    WINDOW_KIND, WINDOW_KIND_DISPLAY_NAME,
};
use crate::window_system::{
    Cloaking, ProcessDescription, ProcessIdentifier, WindowHandle, WindowReading,
};

/// Why a window is not published. Each is a counter category (datum 0.15),
/// never a log of the window itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unpublishable {
    Child,
    Hidden,
    Cloaked,
    ToolWindow,
    Owned,
    NonActivating,
    ZeroSized,
    Untitled,
    TitlePastBound,
    /// Its process could not be opened or named.
    ProcessUnreadable,
    ExecutableNamePastBound,
    ApplicationNamePastBound,
    /// One of tfii's own windows, as the Windows panel's.
    TfiiWindow,
}

impl Unpublishable {
    /// The counter category.
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::Child => "child_window",
            Self::Hidden => "hidden",
            Self::Cloaked => "cloaked",
            Self::ToolWindow => "tool_window",
            Self::Owned => "owned",
            Self::NonActivating => "non_activating",
            Self::ZeroSized => "zero_sized",
            Self::Untitled => "untitled",
            Self::TitlePastBound => "title_past_bound",
            Self::ProcessUnreadable => "process_unreadable",
            Self::ExecutableNamePastBound => "executable_name_past_bound",
            Self::ApplicationNamePastBound => "application_name_past_bound",
            Self::TfiiWindow => "tfii_window",
        }
    }
}

/// `WS_CHILD`: a control inside another window.
#[must_use]
pub fn is_child(reading: &WindowReading) -> bool {
    reading.styles.child()
}

/// Not visible (`IsWindowVisible`).
#[must_use]
pub fn is_hidden(reading: &WindowReading) -> bool {
    !reading.visible
}

/// Cloaked, unless the shell cloaks it and the virtual desktop manager says
/// it is on another desktop: such a window stays findable, as Alt+Tab can
/// list it when set to show every desktop. A cloak that cannot be read hides
/// nothing, since most windows are never cloaked; one the shell holds where
/// the desktop cannot be asked is withheld, as the suspended Store frame it
/// may be would only fail to focus.
#[must_use]
pub fn is_cloaked(reading: &WindowReading) -> bool {
    matches!(
        reading.cloaking,
        Cloaking::ByOther
            | Cloaking::ByShell {
                on_current_desktop: None | Some(true)
            }
    )
}

/// `WS_EX_TOOLWINDOW` without `WS_EX_APPWINDOW`.
#[must_use]
pub fn is_tool_window(reading: &WindowReading) -> bool {
    reading.styles.tool_window() && !reading.styles.app_window()
}

/// Owned by another window, without `WS_EX_APPWINDOW`: a dialog or a
/// floating panel, reached through its owner.
#[must_use]
pub fn is_owned(reading: &WindowReading) -> bool {
    reading.owned && !reading.styles.app_window()
}

/// `WS_EX_NOACTIVATE` without `WS_EX_APPWINDOW`: it never takes the
/// foreground, so focusing it could only fail.
#[must_use]
pub fn is_non_activating(reading: &WindowReading) -> bool {
    reading.styles.no_activate() && !reading.styles.app_window()
}

/// No width or no height while not minimised. A minimised window's
/// rectangle is the small one Windows parks it in, so its size says
/// nothing; a rectangle that could not be read hides nothing.
#[must_use]
pub fn is_zero_sized(reading: &WindowReading) -> bool {
    !reading.minimised
        && reading.rectangle.is_some_and(|rectangle| {
            rectangle.right <= rectangle.left || rectangle.bottom <= rectangle.top
        })
}

/// No title that shows anything, by the shared rule for provider text
/// (`shared/rust/tfii-displayable-text`), which the command line and the
/// panels show titles by too.
#[must_use]
pub fn is_untitled(reading: &WindowReading) -> bool {
    !reading
        .title
        .as_deref()
        .is_some_and(tfii_displayable_text::shows_anything)
}

/// One exclusion's test.
pub type Predicate = fn(&WindowReading) -> bool;

/// The predicates over a reading, in the order [`exclusion`] applies them.
pub const EXCLUSIONS: [(Predicate, Unpublishable); 8] = [
    (is_child, Unpublishable::Child),
    (is_hidden, Unpublishable::Hidden),
    (is_cloaked, Unpublishable::Cloaked),
    (is_tool_window, Unpublishable::ToolWindow),
    (is_owned, Unpublishable::Owned),
    (is_non_activating, Unpublishable::NonActivating),
    (is_zero_sized, Unpublishable::ZeroSized),
    (is_untitled, Unpublishable::Untitled),
];

/// The first exclusion that holds for the window, if any.
#[must_use]
pub fn exclusion(reading: &WindowReading) -> Option<Unpublishable> {
    EXCLUSIONS
        .iter()
        .find(|(holds, _)| holds(reading))
        .map(|(_, reason)| *reason)
}

/// Whether an executable is one of tfii's own ([`TFII_EXECUTABLES`]), whose
/// windows are never published.
#[must_use]
pub fn is_tfii_executable(executable_name: &str) -> bool {
    TFII_EXECUTABLES
        .iter()
        .any(|own| own.eq_ignore_ascii_case(executable_name))
}

/// The application a window is credited to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedApplication {
    /// The process credited: the window's own, or for a Store application's
    /// frame the process it hosts.
    pub process_id: ProcessIdentifier,
    /// The executable's file name, sent where macOS sends a bundle
    /// identifier (the schema: "or on Windows its executable name").
    pub executable_name: BundleIdentifier,
    pub display_name: DisplayName,
}

/// The application to credit for a process: named by its executable's
/// `FileDescription`, or by the executable's file name when it has none, or
/// none that shows anything or fits the bound.
///
/// # Errors
///
/// When the executable is one of tfii's own, has no name, or its name is
/// past a bound.
pub fn published_application(
    process_id: ProcessIdentifier,
    description: &ProcessDescription,
) -> Result<PublishedApplication, Unpublishable> {
    if description.executable_name.is_empty() {
        return Err(Unpublishable::ProcessUnreadable);
    }
    if is_tfii_executable(&description.executable_name) {
        return Err(Unpublishable::TfiiWindow);
    }
    let executable_name = BundleIdentifier::try_from(description.executable_name.as_str())
        .map_err(|_| Unpublishable::ExecutableNamePastBound)?;
    let described = description
        .file_description
        .as_deref()
        .filter(|text| tfii_displayable_text::shows_anything(text))
        .and_then(|text| DisplayName::try_from(text).ok());
    let display_name = match described {
        Some(name) => name,
        None => DisplayName::try_from(description.executable_name.as_str())
            .map_err(|_| Unpublishable::ApplicationNamePastBound)?,
    };
    Ok(PublishedApplication {
        process_id,
        executable_name,
        display_name,
    })
}

/// A window's place on screen, each part within the schema's bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenBounds {
    pub left: Coordinate,
    pub top: Coordinate,
    pub width: Extent,
    pub height: Extent,
}

/// Everything published about one window. Compared as a whole, so a change
/// to any part is a change to publish.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowFacts {
    pub application: PublishedApplication,
    pub window: WindowHandle,
    pub title: PublishedTitle,
    pub minimised: bool,
    /// Absent while minimised, since the rectangle Windows parks a
    /// minimised window in is not where it shows, or when unreadable or past
    /// the schema's bounds.
    pub bounds: Option<ScreenBounds>,
}

/// The facts to publish about a window credited to `application`.
///
/// # Errors
///
/// The first exclusion that holds, or a title past its bound.
pub fn window_facts(
    application: &PublishedApplication,
    reading: &WindowReading,
) -> Result<WindowFacts, Unpublishable> {
    if let Some(reason) = exclusion(reading) {
        return Err(reason);
    }
    let title = PublishedTitle::of_window(
        reading.title.as_deref().unwrap_or_default(),
        &application.executable_name,
        &application.display_name,
        BROWSER_EXECUTABLES,
    )
    .ok_or(Unpublishable::TitlePastBound)?;
    let bounds = if reading.minimised {
        None
    } else {
        reading.rectangle.and_then(|rectangle| {
            let width = i64::from(rectangle.right) - i64::from(rectangle.left);
            let height = i64::from(rectangle.bottom) - i64::from(rectangle.top);
            Some(ScreenBounds {
                left: BoundedInteger::new(i64::from(rectangle.left))?,
                top: BoundedInteger::new(i64::from(rectangle.top))?,
                width: BoundedInteger::new(width)?,
                height: BoundedInteger::new(height)?,
            })
        })
    };
    Ok(WindowFacts {
        application: application.clone(),
        window: reading.window,
        title,
        minimised: reading.minimised,
        bounds,
    })
}

/// The Thing for one window: its anchors are the credited process, the
/// window handle as the platform window number, the title and the bounds,
/// as the macOS provider sends them (section 9).
#[must_use]
pub fn provided_thing(local_id: &LocalId, facts: &WindowFacts) -> ProvidedThing {
    let executable_name = facts.application.executable_name.clone();
    let anchors = Anchors {
        bounds: facts.bounds.map(|bounds| Bounds {
            x: bounds.left,
            y: bounds.top,
            width: bounds.width,
            height: bounds.height,
        }),
        process_id: BoundedInteger::new(i64::from(facts.application.process_id)),
        window_number: i64::try_from(facts.window)
            .ok()
            .and_then(BoundedInteger::new),
        window_title: facts.title.anchor(),
    };
    let minimised_value = fixed_text(if facts.minimised {
        MINIMISED_YES
    } else {
        MINIMISED_NO
    });
    ProvidedThing {
        local_id: local_id.clone(),
        parent_local_id: None,
        details: ThingDetails {
            kind: fixed_text(WINDOW_KIND),
            title: facts.title.shown().clone(),
            application: Application {
                display_name: facts.application.display_name.clone(),
                bundle_identifier: executable_name.clone(),
            },
            // The executable's name, which the Windows panel resolves to the
            // executable's icon.
            icon: Some(Icon::Bundle {
                bundle_identifier: executable_name,
            }),
            focusable: Focusability::Focusable,
            anchors: Some(anchors),
            metadata: MetadataList::new(vec![MetadataEntry {
                searchable: false,
                name: fixed_text(MINIMISED_ENTRY),
                value: minimised_value,
            }]),
            position: None,
        },
    }
}

/// The kind this provider declares in its hello.
#[must_use]
pub fn window_kind_declaration() -> KindDeclaration {
    KindDeclaration {
        kind: fixed_text(WINDOW_KIND),
        display_name: Some(fixed_text(WINDOW_KIND_DISPLAY_NAME)),
        continuity: Continuity::Session,
    }
}

/// A generated string value from one of this product's fixed texts, each far
/// inside its bound.
pub(crate) fn fixed_text<Value: TryFrom<String>>(text: &str) -> Value {
    match Value::try_from(text.to_owned()) {
        Ok(value) => value,
        Err(_) => unreachable!("the fixed text {text} is inside its schema bound"),
    }
}

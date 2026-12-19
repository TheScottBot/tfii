//! Context lines (section 7): the application, the nearest parents' titles
//! and a label for the kind, enough to tell similar Things apart. A Thing
//! with a position among its siblings, such as a browser tab, is told apart
//! by its neighbours instead: the application, the kind's label, and the
//! titles of the siblings either side of it.

use std::collections::BTreeMap;

use tfii_protocol::generated::{DisplayName, Kind};

/// Shown between the parts of a context line, as in section 7's table.
pub const CONTEXT_SEPARATOR: &str = " · ";

/// The most parents named in one context line, nearest first. Deeper parents
/// still match a search; they are left out of the line so it stays short
/// enough to read and always fits the protocol's `ContextLine` bound.
pub const MAX_CONTEXT_PARENTS: usize = 3;

/// The longest a parent's title may be in a context line, counted in
/// characters including the ellipsis that marks a shortened title.
pub const MAX_CONTEXT_PARENT_CHARACTERS: usize = 64;

/// Marks a parent title shortened to fit [`MAX_CONTEXT_PARENT_CHARACTERS`].
pub const SHORTENED_TITLE_MARK: char = '\u{2026}';

/// Names the neighbour with the nearest lower position in a context line.
pub const LEFT_NEIGHBOUR_LABEL: &str = "left: ";

/// Names the neighbour with the nearest higher position in a context line.
pub const RIGHT_NEIGHBOUR_LABEL: &str = "right: ";

/// The shown titles of a positioned Thing's nearest siblings: `left` has the
/// nearest lower position and `right` the nearest higher. A side with no
/// sibling is `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Neighbours<'titles> {
    pub left: Option<&'titles str>,
    pub right: Option<&'titles str>,
}

/// Labels for kinds, supplied by the caller, that replace the label
/// [`label_for_kind`] would otherwise derive. Kinds are never interpreted by
/// the core, so a provider's own label is the proper source; until the
/// protocol carries one, the daemon may supply labels from configuration.
pub type KindLabels = BTreeMap<Kind, DisplayName>;

/// The label for a kind: the caller's label when one is given, otherwise one
/// derived from the kind's last dot separated segment, with underscores and
/// hyphens read as spaces and the first letter made upper case. So
/// `jetbrains.editor_tab` reads `Editor tab` and `terminal.session` reads
/// `Session`.
#[must_use]
pub fn label_for_kind(kind: &Kind, kind_labels: &KindLabels) -> String {
    if let Some(label) = kind_labels.get(kind) {
        return label.to_string();
    }
    // A kind with no named segment, such as one made only of dots, is shown
    // as written rather than as nothing.
    let Some(last_segment) = kind
        .split(KIND_NAMESPACE_SEPARATOR)
        .rfind(|segment| !segment.is_empty())
    else {
        return kind.to_string();
    };
    let spaced = last_segment.replace(['_', '-'], " ");
    let mut characters = spaced.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

/// Separates the segments of a namespaced kind (section 4).
const KIND_NAMESPACE_SEPARATOR: char = '.';

/// Builds a context line from the application's display name, the parents'
/// titles nearest first, and the kind's label. Blank parent titles are left
/// out; at most [`MAX_CONTEXT_PARENTS`] parents are named, outermost first.
#[must_use]
pub fn context_text(
    application_display_name: &str,
    parent_titles_nearest_first: &[&str],
    kind_label: &str,
) -> String {
    let mut named_parents: Vec<String> = parent_titles_nearest_first
        .iter()
        .filter(|title| !title.trim().is_empty())
        .take(MAX_CONTEXT_PARENTS)
        .map(|title| shortened_title(title))
        .collect();
    named_parents.reverse();
    std::iter::once(application_display_name.to_owned())
        .chain(named_parents)
        .chain(std::iter::once(kind_label.to_owned()))
        .collect::<Vec<_>>()
        .join(CONTEXT_SEPARATOR)
}

/// Builds the context line of a Thing with a position among its siblings:
/// the application's display name, the kind's label, then `left: ` and the
/// left neighbour's title and `right: ` and the right neighbour's. A side
/// with no neighbour, or whose neighbour's title is blank, is left out; each
/// title is shortened as a parent's is. The parents' titles are left out:
/// the neighbours tell such Things apart where the parent, such as a window
/// titled by its active tab, does not.
#[must_use]
pub fn positioned_context_text(
    application_display_name: &str,
    kind_label: &str,
    neighbours: Neighbours<'_>,
) -> String {
    let named = |label: &str, title: Option<&str>| {
        title
            .filter(|title| !title.trim().is_empty())
            .map(|title| format!("{label}{}", shortened_title(title)))
    };
    [
        Some(application_display_name.to_owned()),
        Some(kind_label.to_owned()),
        named(LEFT_NEIGHBOUR_LABEL, neighbours.left),
        named(RIGHT_NEIGHBOUR_LABEL, neighbours.right),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(CONTEXT_SEPARATOR)
}

/// A title cut to [`MAX_CONTEXT_PARENT_CHARACTERS`], ending in
/// [`SHORTENED_TITLE_MARK`] when cut. Cutting is right here, unlike for input:
/// the line is the daemon's own output and must fit its bound, and the full
/// title is still in the Thing the result carries.
fn shortened_title(title: &str) -> String {
    let title = title.trim();
    if title.chars().count() <= MAX_CONTEXT_PARENT_CHARACTERS {
        return title.to_owned();
    }
    title
        .chars()
        .take(MAX_CONTEXT_PARENT_CHARACTERS - 1)
        .chain(std::iter::once(SHORTENED_TITLE_MARK))
        .collect()
}

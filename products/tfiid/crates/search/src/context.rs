//! Context lines (section 7): the application, the nearest parents' titles
//! and a label for the kind, enough to tell similar Things apart. A Thing
//! with a position among its siblings, such as a browser tab, is told apart
//! by its place and neighbours instead: the application, the kind's label, its
//! place among its siblings, and the titles of those either side of it.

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

/// Marks the neighbour with the nearest lower position in a context line.
/// The panels' spoken labels read it as `left: `.
pub const LEFT_NEIGHBOUR_LABEL: &str = "← ";

/// Marks the neighbour with the nearest higher position in a context line.
/// The panels' spoken labels read it as `right: `.
pub const RIGHT_NEIGHBOUR_LABEL: &str = "→ ";

/// Joins a Thing's rank and the size of its group in a context line.
pub const PLACE_OF_TOTAL: &str = " of ";

/// The most characters the neighbours' part of a context line takes, from
/// its first arrow to the end: about what the panels show of the line they
/// give it. The two titles share what the arrows and the separator between
/// them leave of it, so each is always shorter than
/// [`MAX_CONTEXT_PARENT_CHARACTERS`].
pub const NEIGHBOURS_CHARACTERS: usize = 64;

/// The least a neighbour's title is given, in characters including the
/// ellipsis. Nothing but the arrows and one separator takes from
/// [`NEIGHBOURS_CHARACTERS`], so half of the rest is always more than this,
/// which the build checks.
pub const MIN_NEIGHBOUR_TITLE_CHARACTERS: usize = 8;

/// What the two arrows and the separator between them take, in characters:
/// two for each arrow and its space, three for the separator.
const BOTH_NEIGHBOURS_MARKS_CHARACTERS: usize = 7;
const _: () = assert!(
    (NEIGHBOURS_CHARACTERS - BOTH_NEIGHBOURS_MARKS_CHARACTERS) / 2
        >= MIN_NEIGHBOUR_TITLE_CHARACTERS
);

/// A positioned Thing's place among the siblings the index holds: `rank`
/// counts from 1 in their order and `total` is how many there are. It is
/// never the position the provider sent. Those have gaps where a private or
/// excluded sibling was withheld, so showing one, or a total that counted
/// the withheld, would reveal that a hidden sibling exists. The numbers may
/// therefore be lower than the ones the application itself would show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiblingPlace {
    pub rank: usize,
    pub total: usize,
}

/// A positioned Thing's place among its siblings and the shown titles of the
/// nearest: `left` has the nearest lower position and `right` the nearest
/// higher. A side with no sibling is `None`, and so is the place of a Thing
/// with no siblings at all.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Neighbours<'titles> {
    pub place: Option<SiblingPlace>,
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
/// the application's display name, the kind's label followed by its place,
/// such as `25 of 63`, then `← ` and the left neighbour's title and `→ ` and
/// the right neighbour's. The neighbours come last, so a panel can give them
/// a line of their own by splitting this one at its first arrow. A side with
/// no neighbour, or whose neighbour's title is blank, is left out. The
/// parents' titles are left out: the neighbours tell such Things apart where
/// the parent, such as a window titled by its active tab, does not.
///
/// The titles share what the arrows leave of [`NEIGHBOURS_CHARACTERS`]:
/// half each, the odd character to the left, and what one does not need to
/// the other. The application, label and place take nothing from it and are
/// never cut.
#[must_use]
pub fn positioned_context_text(
    application_display_name: &str,
    kind_label: &str,
    neighbours: Neighbours<'_>,
) -> String {
    let placed_label = neighbours.place.map_or_else(
        || kind_label.to_owned(),
        |SiblingPlace { rank, total }| format!("{kind_label} {rank}{PLACE_OF_TOTAL}{total}"),
    );
    let characters = |text: &str| text.chars().count();
    let left = neighbours.left.map_or("", str::trim);
    let right = neighbours.right.map_or("", str::trim);
    let marks_length = match (left.is_empty(), right.is_empty()) {
        (false, false) => BOTH_NEIGHBOURS_MARKS_CHARACTERS,
        (false, true) => characters(LEFT_NEIGHBOUR_LABEL),
        (true, _) => characters(RIGHT_NEIGHBOUR_LABEL),
    };
    let room = NEIGHBOURS_CHARACTERS - marks_length;
    let left_share = room.div_ceil(2).max(room.saturating_sub(characters(right)));
    let right_share = (room / 2).max(room.saturating_sub(characters(left)));

    let mut line = [application_display_name, &placed_label].join(CONTEXT_SEPARATOR);
    for (mark, title, share) in [
        (LEFT_NEIGHBOUR_LABEL, left, left_share),
        (RIGHT_NEIGHBOUR_LABEL, right, right_share),
    ] {
        if !title.is_empty() {
            line.push_str(CONTEXT_SEPARATOR);
            line.push_str(mark);
            line.push_str(&neighbour_title(title, share));
        }
    }
    line
}

/// A trimmed neighbour's title cut to its share of the line, ending in
/// [`SHORTENED_TITLE_MARK`] when cut, with no space left before the mark.
fn neighbour_title(title: &str, share: usize) -> String {
    if title.chars().count() <= share {
        return title.to_owned();
    }
    let kept: String = title.chars().take(share - 1).collect();
    format!("{}{SHORTENED_TITLE_MARK}", kept.trim_end())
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

//! Context lines for deep chains, missing parents and long titles, against
//! section 4, section 7 and the crate root's context rule.

use crate::common::{GOLAND, search, thing};
use tfiid_search::{IndexInput, RecencyMode, SearchIndex};

fn context_of(index: &SearchIndex, query: &str) -> String {
    search(index, query, 1, RecencyMode::Off)
        .first()
        .map_or_else(
            || panic!("{query:?} found nothing"),
            |result| result.context.to_string(),
        )
}

/// An index of a chain of folders with the given titles, outermost first,
/// and a leaf titled `leaf_title` under the innermost.
fn chain_with_leaf(titles: &[&str], leaf_title: &str) -> SearchIndex {
    let mut things = Vec::new();
    for (position, title) in titles.iter().enumerate() {
        let mut builder = thing(
            &format!("level:{position}"),
            title,
            "jetbrains.folder",
            GOLAND,
        );
        if position > 0 {
            builder = builder.parent(&format!("level:{}", position - 1));
        }
        things.push(builder.build());
    }
    things.push(
        thing("leaf", leaf_title, "jetbrains.editor_tab", GOLAND)
            .parent(&format!("level:{}", titles.len() - 1))
            .build(),
    );
    SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed")
}

#[test]
fn a_deep_chain_names_the_three_nearest_parents_outermost_first() {
    let index = chain_with_leaf(&["Root", "Alpha", "Beta", "Gamma", "Delta"], "target.go");
    assert_eq!(
        context_of(&index, "target"),
        "GoLand · Beta · Gamma · Delta · Editor tab"
    );
}

#[test]
fn blank_parents_do_not_use_up_one_of_the_three_places() {
    let index = chain_with_leaf(
        &["Root", "Alpha", "  ", "Beta", "\u{3000}", "Gamma"],
        "target.go",
    );
    assert_eq!(
        context_of(&index, "target"),
        "GoLand · Alpha · Beta · Gamma · Editor tab"
    );
}

#[test]
fn a_missing_parent_leaves_the_thing_shown_without_one() {
    let things = vec![
        thing("orphan", "orphan.go", "jetbrains.editor_tab", GOLAND)
            .parent("gone")
            .build(),
    ];
    let index = SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("a missing parent is not a fault");
    assert_eq!(context_of(&index, "orphan"), "GoLand · Editor tab");
}

#[test]
fn a_missing_grandparent_keeps_the_parent_that_is_present() {
    let things = vec![
        thing("middle", "Project", "jetbrains.project", GOLAND)
            .parent("gone")
            .build(),
        thing("leaf", "leaf.go", "jetbrains.editor_tab", GOLAND)
            .parent("middle")
            .build(),
    ];
    let index = SearchIndex::build(IndexInput {
        things,
        ..IndexInput::default()
    })
    .expect("well formed");
    assert_eq!(context_of(&index, "leaf"), "GoLand · Project · Editor tab");
}

#[test]
fn parent_titles_are_cut_at_sixty_four_characters_counted_in_characters() {
    let exactly = "é".repeat(64);
    let longer = format!("  {}  ", "東".repeat(65));
    let index = chain_with_leaf(&[&exactly, &longer], "leaf.go");
    let expected_cut = format!("{}\u{2026}", "東".repeat(63));
    assert_eq!(
        context_of(&index, "leaf"),
        format!("GoLand · {exactly} · {expected_cut} · Editor tab")
    );
}

#[test]
fn deep_parents_beyond_the_context_still_match_a_search() {
    let index = chain_with_leaf(&["Kestrel", "Alpha", "Beta", "Gamma", "Delta"], "target.go");
    let ids: Vec<String> = search(&index, "kestrel", 200, RecencyMode::Off)
        .into_iter()
        .map(|result| result.thing.id.to_string())
        .collect();
    assert_eq!(ids.first().map(String::as_str), Some("level:0"));
    assert!(ids.contains(&"leaf".to_owned()), "{ids:?}");
}

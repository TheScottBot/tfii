//! WE4 tests first: context lines for nested Things, the kind label rule, and
//! the bound every context line keeps.

mod common;

use common::{FIREFOX, GOLAND, fixture_kind_labels, search, thing};
use tfii_protocol::generated::{DisplayName, Kind, ThingId};
use tfiid_search::context::{
    MAX_CONTEXT_PARENT_CHARACTERS, MAX_CONTEXT_PARENTS, NEIGHBOURS_CHARACTERS, Neighbours,
    SHORTENED_TITLE_MARK, SiblingPlace, positioned_context_text,
};
use tfiid_search::{
    CollapsedAssociation, IndexInput, KindLabels, RecencyMode, SearchIndex, context_text,
    label_for_kind,
};

fn kind(text: &str) -> Kind {
    Kind::try_from(text).expect("fits")
}

#[test]
fn a_kind_without_a_supplied_label_reads_as_its_last_segment_in_sentence_case() {
    let no_labels = KindLabels::new();
    assert_eq!(
        label_for_kind(&kind("jetbrains.project"), &no_labels),
        "Project"
    );
    assert_eq!(
        label_for_kind(&kind("jetbrains.editor_tab"), &no_labels),
        "Editor tab"
    );
    assert_eq!(
        label_for_kind(&kind("terminal.session"), &no_labels),
        "Session"
    );
    assert_eq!(label_for_kind(&kind("macos.window"), &no_labels), "Window");
    assert_eq!(
        label_for_kind(&kind("example.ai-chat"), &no_labels),
        "Ai chat"
    );
    assert_eq!(label_for_kind(&kind("plain"), &no_labels), "Plain");
    assert_eq!(label_for_kind(&kind("browser."), &no_labels), "Browser");
    assert_eq!(label_for_kind(&kind(".."), &no_labels), "..");
    assert_eq!(
        label_for_kind(&kind("\u{e9}diteur.\u{e9}tat"), &no_labels),
        "\u{c9}tat"
    );
}

#[test]
fn a_supplied_label_replaces_the_derived_one() {
    assert_eq!(
        label_for_kind(&kind("browser.tab"), &fixture_kind_labels()),
        "Browser tab"
    );
}

#[test]
fn context_text_joins_application_parents_outermost_first_and_label() {
    assert_eq!(context_text("GoLand", &[], "Project"), "GoLand · Project");
    assert_eq!(
        context_text("GoLand", &["StopBath"], "Editor tab"),
        "GoLand · StopBath · Editor tab"
    );
    assert_eq!(
        context_text("GoLand", &["src", "StopBath"], "Editor tab"),
        "GoLand · StopBath · src · Editor tab"
    );
}

#[test]
fn context_text_leaves_out_blank_parent_titles() {
    assert_eq!(
        context_text("Firefox", &["", "  "], "Browser tab"),
        "Firefox · Browser tab"
    );
}

#[test]
fn context_text_names_only_the_nearest_parents_and_shortens_long_titles() {
    let parents = ["first", "second", "third", "fourth", "fifth"];
    assert_eq!(MAX_CONTEXT_PARENTS, 3);
    assert_eq!(
        context_text("App", &parents, "Kind"),
        "App · third · second · first · Kind"
    );
    let long_title = "x".repeat(200);
    let line = context_text("App", &[&long_title], "Kind");
    let shortened: String =
        "x".repeat(MAX_CONTEXT_PARENT_CHARACTERS - 1) + &SHORTENED_TITLE_MARK.to_string();
    assert_eq!(line, format!("App · {shortened} · Kind"));
}

#[test]
fn nested_things_carry_their_parents_in_context() {
    let input = IndexInput {
        things: vec![
            thing("jb:workspace", "Workspace", "jetbrains.workspace", GOLAND).build(),
            thing("jb:project", "StopBath", "jetbrains.project", GOLAND)
                .parent("jb:workspace")
                .build(),
            thing("jb:folder", "internal", "jetbrains.folder", GOLAND)
                .parent("jb:project")
                .build(),
            thing("jb:package", "focus", "jetbrains.package", GOLAND)
                .parent("jb:folder")
                .build(),
            thing("jb:tab", "router.go", "jetbrains.editor_tab", GOLAND)
                .parent("jb:package")
                .build(),
            thing("bb:window", "", "browser.window", FIREFOX).build(),
            thing("bb:tab", "Actions", "browser.tab", FIREFOX)
                .parent("bb:window")
                .build(),
            thing("bb:orphan", "Lost", "browser.tab", FIREFOX)
                .parent("bb:gone")
                .build(),
        ],
        kind_labels: fixture_kind_labels(),
        ..IndexInput::default()
    };
    let index = SearchIndex::build(input).expect("well formed");
    let context_of = |query: &str| {
        search(&index, query, 1, RecencyMode::Off)
            .first()
            .map(|result| result.context.to_string())
            .expect("found")
    };
    assert_eq!(context_of("StopBath"), "GoLand · Workspace · Project");
    assert_eq!(
        context_of("router.go"),
        "GoLand · StopBath · internal · focus · Editor tab"
    );
    assert_eq!(context_of("Actions"), "Firefox · Browser tab");
    assert_eq!(
        context_of("Lost"),
        "Firefox · Browser tab",
        "an unknown parent is left out, the Thing kept"
    );
}

fn assert_fits_the_protocol_bound(line: String) {
    assert!(
        line.chars().count() <= 512,
        "{} characters",
        line.chars().count()
    );
    assert!(tfii_protocol::generated::ContextLine::try_from(line).is_ok());
}

#[test]
fn a_context_line_built_from_parts_at_their_bounds_fits_the_protocol_bound() {
    let longest_display_name = "D".repeat(128);
    let longest_title = "T".repeat(1024);
    let mut kind_labels = KindLabels::new();
    kind_labels.insert(
        kind("example.longest"),
        DisplayName::try_from("L".repeat(128)).expect("fits"),
    );
    let label = label_for_kind(&kind("example.longest"), &kind_labels);
    let parents = vec![longest_title.as_str(); MAX_CONTEXT_PARENTS + 2];
    let line = context_text(&longest_display_name, &parents, &label);
    assert_fits_the_protocol_bound(line);
}

/// Three Firefox tabs in one window, at browser indexes 0 to 2, as the
/// browser bridge reports them from protocol 0.3.
fn three_tabs_in_a_window() -> Vec<tfiid_search::IndexedThing> {
    vec![
        thing("bb:window-1", "Add-ons Manager", "browser.window", FIREFOX).build(),
        thing(
            "bb:tab-10",
            "TheScottBot/the-front-buttons",
            "browser.tab",
            FIREFOX,
        )
        .parent("bb:window-1")
        .position(0)
        .build(),
        thing("bb:tab-11", "Add-ons Manager", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(1)
            .build(),
        thing("bb:tab-12", "app.roll20.net", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(2)
            .build(),
    ]
}

fn context_by_id(things: Vec<tfiid_search::IndexedThing>) -> Vec<(String, String)> {
    let index = SearchIndex::build(IndexInput {
        things,
        kind_labels: fixture_kind_labels(),
        ..IndexInput::default()
    })
    .expect("well formed");
    every_context_line(&index)
}

/// Every result's id and context line, sorted by id.
fn every_context_line(index: &SearchIndex) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = search(index, "", 200, RecencyMode::Off)
        .into_iter()
        .map(|result| (result.thing.id.to_string(), result.context.to_string()))
        .collect();
    lines.sort();
    lines
}

fn context_of_id(lines: &[(String, String)], id: &str) -> String {
    lines
        .iter()
        .find(|(line_id, _)| line_id == id)
        .map(|(_, line)| line.clone())
        .expect("a result for the id")
}

#[test]
fn a_positioned_thing_names_its_place_and_neighbours_instead_of_its_parent() {
    let lines = context_by_id(three_tabs_in_a_window());
    assert_eq!(
        context_of_id(&lines, "bb:tab-11"),
        "Firefox · Browser tab 2 of 3 · ← TheScottBot/the-front-buttons · → app.roll20.net"
    );
    assert_eq!(
        context_of_id(&lines, "bb:tab-10"),
        "Firefox · Browser tab 1 of 3 · → Add-ons Manager",
        "the first has no left neighbour, so that side is left out"
    );
    assert_eq!(
        context_of_id(&lines, "bb:tab-12"),
        "Firefox · Browser tab 3 of 3 · ← Add-ons Manager",
        "the last has no right neighbour"
    );
    assert_eq!(
        context_of_id(&lines, "bb:window-1"),
        "Firefox · Browser window",
        "a Thing without a position keeps the line it had"
    );
}

#[test]
fn tabs_with_one_title_are_told_apart_by_their_neighbours() {
    let mut things = three_tabs_in_a_window();
    for (id, place) in [("bb:tab-20", 5), ("bb:tab-21", 9)] {
        things.push(
            thing(id, "Add-ons Manager", "browser.tab", FIREFOX)
                .parent("bb:window-1")
                .position(place)
                .build(),
        );
    }
    let lines = context_by_id(things);
    let same_titled = ["bb:tab-11", "bb:tab-20", "bb:tab-21"]
        .map(|id| context_of_id(&lines, id))
        .to_vec();
    let mut distinct = same_titled.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 3, "{same_titled:?}");
}

#[test]
fn a_collapsed_generic_thing_is_never_named_as_a_neighbour_nor_counted() {
    // A generic Thing of the same provider and parent, placed after the last
    // tab, collapsed into a richer Thing: it is never a result, so it is
    // never a neighbour either, and the tabs are 3, not 4.
    let mut things = three_tabs_in_a_window();
    things.push(
        thing("bb:tab-13", "Collapsed twin", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(3)
            .build(),
    );
    things.push(thing("jb:richer", "Richer", "jetbrains.project", GOLAND).build());
    let index = SearchIndex::build(IndexInput {
        things,
        collapsed: vec![CollapsedAssociation {
            generic: ThingId::try_from("bb:tab-13").expect("fits"),
            richer: ThingId::try_from("jb:richer").expect("fits"),
        }],
        kind_labels: fixture_kind_labels(),
    })
    .expect("well formed");
    let lines = every_context_line(&index);
    assert_eq!(
        context_of_id(&lines, "bb:tab-12"),
        "Firefox · Browser tab 3 of 3 · ← Add-ons Manager",
        "the collapsed Thing after it is passed over"
    );
    assert!(
        lines
            .iter()
            .all(|(_, line)| !line.contains("Collapsed twin")),
        "{lines:?}"
    );
}

#[test]
fn a_tab_the_daemon_never_holds_is_passed_over_for_the_nearest_shown_one() {
    // Index 1 is a private or excluded tab: the bridge never sends it, so the
    // daemon cannot name it, and the tab at index 2 names the one at 0.
    let things = vec![
        thing("bb:window-1", "", "browser.window", FIREFOX).build(),
        thing("bb:tab-1", "Shown first", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(0)
            .build(),
        thing("bb:tab-3", "Shown second", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(2)
            .build(),
    ];
    let lines = context_by_id(things);
    assert_eq!(
        context_of_id(&lines, "bb:tab-3"),
        "Firefox · Browser tab 2 of 2 · ← Shown first"
    );
    assert_eq!(
        context_of_id(&lines, "bb:tab-1"),
        "Firefox · Browser tab 1 of 2 · → Shown second"
    );
}

#[test]
fn only_positioned_siblings_of_one_parent_and_provider_are_neighbours() {
    let mut things = three_tabs_in_a_window();
    things.extend([
        // Another window's tab, between them by position.
        thing("bb:window-2", "", "browser.window", FIREFOX).build(),
        thing("bb:tab-30", "Other window", "browser.tab", FIREFOX)
            .parent("bb:window-2")
            .position(1)
            .build(),
        // The same parent id from another provider.
        thing("bb:tab-31", "Other provider", "browser.tab", FIREFOX)
            .provider("other-provider")
            .parent("bb:window-1")
            .position(1)
            .build(),
        // A sibling with no position.
        thing("bb:tab-32", "Unplaced", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .build(),
        // A position but no parent.
        thing("bb:tab-33", "Parentless", "browser.tab", FIREFOX)
            .position(1)
            .build(),
    ]);
    let lines = context_by_id(things);
    assert_eq!(
        context_of_id(&lines, "bb:tab-11"),
        "Firefox · Browser tab 2 of 3 · ← TheScottBot/the-front-buttons · → app.roll20.net"
    );
    assert_eq!(context_of_id(&lines, "bb:tab-30"), "Firefox · Browser tab");
    assert_eq!(context_of_id(&lines, "bb:tab-31"), "Firefox · Browser tab");
    assert_eq!(
        context_of_id(&lines, "bb:tab-32"),
        "Firefox · Add-ons Manager · Browser tab",
        "without a position, the parent is named as before"
    );
    assert_eq!(context_of_id(&lines, "bb:tab-33"), "Firefox · Browser tab");
}

#[test]
fn equal_positions_are_ordered_by_id_and_gaps_are_allowed() {
    let things = vec![
        thing("bb:window-1", "", "browser.window", FIREFOX).build(),
        thing("bb:tab-b", "Bee", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(4)
            .build(),
        thing("bb:tab-a", "Ant", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(4)
            .build(),
        thing("bb:tab-c", "Cat", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(40)
            .build(),
    ];
    let lines = context_by_id(things);
    assert_eq!(
        context_of_id(&lines, "bb:tab-a"),
        "Firefox · Browser tab 1 of 3 · → Bee"
    );
    assert_eq!(
        context_of_id(&lines, "bb:tab-b"),
        "Firefox · Browser tab 2 of 3 · ← Ant · → Cat"
    );
}

#[test]
fn neighbour_titles_are_shortened_and_a_blank_one_is_left_out() {
    let long_title = "y".repeat(200);
    let things = vec![
        thing("bb:window-1", "", "browser.window", FIREFOX).build(),
        thing("bb:tab-1", &long_title, "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(0)
            .build(),
        thing("bb:tab-2", "Middle", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(1)
            .build(),
        thing("bb:tab-3", "  ", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(2)
            .build(),
    ];
    let lines = context_by_id(things);
    let shortened: String = "y".repeat(61) + &SHORTENED_TITLE_MARK.to_string();
    assert_eq!(
        context_of_id(&lines, "bb:tab-2"),
        format!("Firefox · Browser tab 2 of 3 · ← {shortened}"),
        "the one neighbour named has all the room"
    );
}

#[test]
fn a_neighbours_rename_move_or_removal_shows_in_the_next_index() {
    // The daemon rebuilds the index from the registry after every change, so
    // the line is always built from the Things as they are now.
    let before = context_by_id(three_tabs_in_a_window());
    assert_eq!(
        context_of_id(&before, "bb:tab-11"),
        "Firefox · Browser tab 2 of 3 · ← TheScottBot/the-front-buttons · → app.roll20.net"
    );
    let mut renamed = three_tabs_in_a_window();
    renamed[3].thing.details.title =
        tfii_protocol::generated::Title::try_from("Renamed").expect("fits");
    assert_eq!(
        context_of_id(&context_by_id(renamed), "bb:tab-11"),
        "Firefox · Browser tab 2 of 3 · ← TheScottBot/the-front-buttons · → Renamed"
    );
    let mut moved = three_tabs_in_a_window();
    moved[1].thing.details.position =
        Some(tfii_protocol::bounded::BoundedInteger::new(3).expect("fits"));
    assert_eq!(
        context_of_id(&context_by_id(moved), "bb:tab-11"),
        "Firefox · Browser tab 1 of 3 · → app.roll20.net"
    );
    let mut removed = three_tabs_in_a_window();
    removed.remove(1);
    assert_eq!(
        context_of_id(&context_by_id(removed), "bb:tab-11"),
        "Firefox · Browser tab 1 of 2 · → app.roll20.net"
    );
    let mut added = three_tabs_in_a_window();
    added.push(
        thing("bb:tab-13", "Newcomer", "browser.tab", FIREFOX)
            .parent("bb:window-1")
            .position(1)
            .build(),
    );
    added[2].thing.details.position =
        Some(tfii_protocol::bounded::BoundedInteger::new(2).expect("fits"));
    added[3].thing.details.position =
        Some(tfii_protocol::bounded::BoundedInteger::new(3).expect("fits"));
    assert_eq!(
        context_of_id(&context_by_id(added), "bb:tab-11"),
        "Firefox · Browser tab 3 of 4 · ← Newcomer · → app.roll20.net"
    );
}

/// Tabs of one window, each a title and a raw position, with ids
/// `bb:tab-0`, `bb:tab-1` and so on in the order given.
fn tabs_in_a_window(tabs: &[(&str, i64)]) -> Vec<tfiid_search::IndexedThing> {
    let window = thing("bb:window-1", "", "browser.window", FIREFOX).build();
    std::iter::once(window)
        .chain(tabs.iter().enumerate().map(|(number, (title, place))| {
            thing(&format!("bb:tab-{number}"), title, "browser.tab", FIREFOX)
                .parent("bb:window-1")
                .position(*place)
                .build()
        }))
        .collect()
}

#[test]
fn a_place_is_the_rank_among_held_siblings_so_a_withheld_tab_does_not_show() {
    // The raw positions 0 to 2, 4 to 6 and 8 to 61 were withheld. Neither
    // the places nor the total may differ from those of a window without
    // them.
    let titles = ["One", "Two", "Three"];
    let with_gaps = context_by_id(tabs_in_a_window(&[
        (titles[0], 3),
        (titles[1], 7),
        (titles[2], 62),
    ]));
    assert_eq!(
        context_of_id(&with_gaps, "bb:tab-0"),
        "Firefox · Browser tab 1 of 3 · → Two"
    );
    assert_eq!(
        context_of_id(&with_gaps, "bb:tab-1"),
        "Firefox · Browser tab 2 of 3 · ← One · → Three"
    );
    assert_eq!(
        context_of_id(&with_gaps, "bb:tab-2"),
        "Firefox · Browser tab 3 of 3 · ← Two"
    );
    let without_gaps = context_by_id(tabs_in_a_window(&[
        (titles[0], 0),
        (titles[1], 1),
        (titles[2], 2),
    ]));
    assert_eq!(with_gaps, without_gaps);
}

#[test]
fn a_thing_alone_in_its_group_shows_no_place() {
    let lines = context_by_id(tabs_in_a_window(&[("Only", 4)]));
    assert_eq!(context_of_id(&lines, "bb:tab-0"), "Firefox · Browser tab");
}

#[test]
fn a_sibling_with_a_blank_title_is_counted_though_not_named() {
    let lines = context_by_id(tabs_in_a_window(&[("", 0), ("Shown", 1), ("  ", 2)]));
    assert_eq!(
        context_of_id(&lines, "bb:tab-1"),
        "Firefox · Browser tab 2 of 3"
    );
}

#[test]
fn tabs_with_one_title_and_the_same_neighbours_are_told_apart_by_their_place() {
    let lines = context_by_id(tabs_in_a_window(&[
        ("Inbox", 0),
        ("Same", 1),
        ("Docs", 2),
        ("Inbox", 3),
        ("Same", 4),
        ("Docs", 5),
    ]));
    assert_eq!(
        context_of_id(&lines, "bb:tab-1"),
        "Firefox · Browser tab 2 of 6 · ← Inbox · → Docs"
    );
    assert_eq!(
        context_of_id(&lines, "bb:tab-4"),
        "Firefox · Browser tab 5 of 6 · ← Inbox · → Docs"
    );
}

#[test]
fn a_positioned_context_line_built_from_parts_at_their_bounds_fits_the_protocol_bound() {
    let longest_display_name = "D".repeat(128);
    let longest_title = "T".repeat(1024);
    let longest_label = "L".repeat(128);
    // An index refuses more Things than a `u32` counts, so no rank or total
    // has more digits than its greatest value.
    let greatest_count = usize::try_from(u32::MAX).expect("a 64 bit platform");
    let line = positioned_context_text(
        &longest_display_name,
        &longest_label,
        Neighbours {
            place: Some(SiblingPlace {
                rank: greatest_count,
                total: greatest_count,
            }),
            left: Some(&longest_title),
            right: Some(&longest_title),
        },
    );
    // Name 128, label 128 and a space, place 24, two separators of 3 before
    // the neighbours, and their part at its 64.
    assert_eq!(line.chars().count(), 351);
    assert_fits_the_protocol_bound(line);
}

/// The line of a browser tab at 24 of 52 between two titles.
fn tab_line(application: &str, left: Option<&str>, right: Option<&str>) -> String {
    positioned_context_text(
        application,
        "Browser tab",
        Neighbours {
            place: Some(SiblingPlace {
                rank: 24,
                total: 52,
            }),
            left,
            right,
        },
    )
}

/// The part of a line a panel shows on a line of its own: from its first
/// arrow to the end.
fn neighbours_part(line: &str) -> &str {
    line.find(['←', '→'])
        .map_or("", |first_arrow| &line[first_arrow..])
}

#[test]
fn a_tabs_neighbours_are_whole_when_they_fit_the_line_they_have() {
    let line = tab_line(
        "Firefox",
        Some("Icons: The Front Buttons"),
        Some("Your Repositories"),
    );
    assert_eq!(
        line,
        "Firefox · Browser tab 24 of 52 · ← Icons: The Front Buttons · → Your Repositories"
    );
}

#[test]
fn two_long_neighbours_share_64_characters_the_odd_one_to_the_left() {
    let long_title = "z".repeat(100);
    let line = tab_line("Firefox", Some(&long_title), Some(&long_title));
    assert_eq!(
        line,
        format!(
            "Firefox · Browser tab 24 of 52 · ← {}… · → {}…",
            "z".repeat(28),
            "z".repeat(27)
        )
    );
    assert_eq!(
        neighbours_part(&line).chars().count(),
        NEIGHBOURS_CHARACTERS
    );
}

#[test]
fn a_short_neighbour_gives_the_room_it_does_not_need_to_the_other() {
    let long_title = "z".repeat(100);
    let given_right = tab_line("Firefox", Some("Inbox"), Some(&long_title));
    assert_eq!(
        neighbours_part(&given_right),
        format!("← Inbox · → {}…", "z".repeat(51))
    );
    let given_left = tab_line("Firefox", Some(&long_title), Some("Inbox"));
    assert_eq!(
        neighbours_part(&given_left),
        format!("← {}… · → Inbox", "z".repeat(51))
    );
    for line in [given_right, given_left] {
        assert_eq!(
            neighbours_part(&line).chars().count(),
            NEIGHBOURS_CHARACTERS
        );
    }
}

#[test]
fn a_neighbour_alone_has_all_the_room_and_is_whole_when_it_just_fits() {
    let fits = "z".repeat(62);
    assert_eq!(
        tab_line("Firefox", Some(&fits), None),
        format!("Firefox · Browser tab 24 of 52 · ← {fits}")
    );
    let one_too_long = "z".repeat(63);
    let line = tab_line("Firefox", None, Some(&one_too_long));
    assert_eq!(
        line,
        format!("Firefox · Browser tab 24 of 52 · → {}…", "z".repeat(61))
    );
    assert_eq!(
        neighbours_part(&line).chars().count(),
        NEIGHBOURS_CHARACTERS
    );
}

#[test]
fn a_long_application_name_takes_no_room_from_the_neighbours() {
    let application = "A".repeat(128);
    let long_title = "z".repeat(100);
    let long = tab_line(&application, Some(&long_title), Some(&long_title));
    let short = tab_line("Firefox", Some(&long_title), Some(&long_title));
    assert!(long.starts_with(&format!("{application} · Browser tab 24 of 52 · ← ")));
    assert_eq!(neighbours_part(&long), neighbours_part(&short));
}

#[test]
fn no_space_is_left_before_a_neighbours_ellipsis() {
    // The left title's share of 29 ends after the space that follows
    // `characters`.
    assert_eq!(
        tab_line(
            "Firefox",
            Some("Twenty seven and characters and more"),
            Some(&"z".repeat(28))
        ),
        format!(
            "Firefox · Browser tab 24 of 52 · ← Twenty seven and characters… · → {}",
            "z".repeat(28)
        )
    );
}

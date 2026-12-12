//! WE4 tests first: context lines for nested Things, the kind label rule, and
//! the bound every context line keeps.

mod common;

use common::{FIREFOX, GOLAND, fixture_kind_labels, search, thing};
use tfii_protocol::generated::{DisplayName, Kind};
use tfiid_search::context::{
    MAX_CONTEXT_PARENT_CHARACTERS, MAX_CONTEXT_PARENTS, SHORTENED_TITLE_MARK,
};
use tfiid_search::{
    IndexInput, KindLabels, RecencyMode, SearchIndex, context_text, label_for_kind,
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
    assert!(
        line.chars().count() <= 512,
        "{} characters",
        line.chars().count()
    );
    assert!(tfii_protocol::generated::ContextLine::try_from(line).is_ok());
}

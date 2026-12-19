//! Any text given to the grammar either is refused or parses to a query whose
//! canonical text is no longer than the original and parses back to the same
//! query. Accepted text is also searched, which must not panic and must
//! respect the limit.

#![no_main]

use std::sync::OnceLock;

use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{
    AliasName, AliasNameList, Application, BundleIdentifier, DisplayName, Focusability, Kind,
    ProviderId, Query, Thing, ThingDetails, ThingId, ThingsSearchParams, Title,
};
use tfiid_search::{IndexInput, IndexedThing, RecencyMode, SearchIndex, parse_query};

const RESULT_LIMIT: i64 = 5;

/// A small index with a parent chain, so searches reach every scoring path.
fn fuzz_index() -> &'static SearchIndex {
    static INDEX: OnceLock<SearchIndex> = OnceLock::new();
    INDEX.get_or_init(|| {
        let rows = [
            ("fuzz:1", "StopBath", "jetbrains.project", None),
            ("fuzz:2", "SPEC.md", "jetbrains.editor_tab", Some("fuzz:1")),
            ("fuzz:3", "stop bath: notes", "browser.tab", None),
        ];
        let things = rows
            .into_iter()
            .map(|(id, title, kind, parent)| IndexedThing {
                thing: Thing {
                    details: ThingDetails {
                        anchors: None,
                        application: Application {
                            bundle_identifier: BundleIdentifier::try_from("org.fuzz.app")
                                .expect("fits"),
                            display_name: DisplayName::try_from("Fuzz").expect("fits"),
                        },
                        focusable: Focusability::Focusable,
                        icon: None,
                        kind: Kind::try_from(kind).expect("fits"),
                        metadata: None,
                        position: None,
                        title: Title::try_from(title).expect("fits"),
                    },
                    id: ThingId::try_from(id).expect("fits"),
                    parent: parent.map(|parent_id| ThingId::try_from(parent_id).expect("fits")),
                    provider: ProviderId::try_from("fuzz").expect("fits"),
                },
                alias_names: AliasNameList::new(vec![AliasName::try_from("alias").expect("fits")])
                    .expect("fits"),
                recency: None,
            })
            .collect();
        SearchIndex::build(IndexInput {
            things,
            ..IndexInput::default()
        })
        .expect("the fuzz index is well formed")
    })
}

libfuzzer_sys::fuzz_target!(|raw_text: &str| {
    let Ok(parsed) = parse_query(raw_text) else {
        return;
    };
    let canonical = parsed.canonical_text();
    assert!(canonical.chars().count() <= raw_text.chars().count());
    let reparsed = parse_query(&canonical).expect("canonical text is accepted");
    assert_eq!(reparsed, parsed);
    assert_eq!(reparsed.canonical_text(), canonical);

    let params = ThingsSearchParams {
        limit: BoundedInteger::new(RESULT_LIMIT).expect("within 1 to 200"),
        query: Query::try_from(raw_text).expect("accepted text is within the bound"),
    };
    for recency in [RecencyMode::Off, RecencyMode::On] {
        let results = fuzz_index()
            .search(&params, recency)
            .expect("accepted text is accepted by search");
        assert!(results.len() <= usize::try_from(RESULT_LIMIT).expect("small"));
    }
});

//! Fixtures shared by every test file (datum 0.7): a builder for Things, the
//! fixture registry holding section 7's `StopBath` table, and a seeded synthetic
//! registry for the latency benchmark and property tests. No real data
//! (datum 0.17 item 17).

// Each test file uses a different part of this module.
#![allow(dead_code)]

use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{
    AliasName, AliasNameList, Application, BundleIdentifier, DisplayName, Focusability, Kind,
    MetadataEntry, MetadataName, MetadataValue, ProviderId, Query, SearchResult, Thing,
    ThingDetails, ThingId, ThingsSearchParams, Title,
};
use tfiid_search::{
    CollapsedAssociation, IndexInput, IndexedThing, KindLabels, RecencyMode, RecencyRank,
    SearchIndex,
};

/// An application as the fixtures use it, with the provider that reports its
/// Things.
#[derive(Debug, Clone, Copy)]
pub struct FixtureApplication {
    pub display_name: &'static str,
    pub bundle_identifier: &'static str,
    pub provider: &'static str,
}

pub const GOLAND: FixtureApplication = FixtureApplication {
    display_name: "GoLand",
    bundle_identifier: "com.jetbrains.goland",
    provider: "jetbrains",
};
pub const FIREFOX: FixtureApplication = FixtureApplication {
    display_name: "Firefox",
    bundle_identifier: "org.mozilla.firefox",
    provider: "browser-bridge",
};
pub const EDGE: FixtureApplication = FixtureApplication {
    display_name: "Edge",
    bundle_identifier: "com.microsoft.edgemac",
    provider: "browser-bridge",
};
pub const TERMINAL: FixtureApplication = FixtureApplication {
    display_name: "Terminal",
    bundle_identifier: "com.apple.Terminal",
    provider: "terminal",
};
pub const NOTES: FixtureApplication = FixtureApplication {
    display_name: "Notes",
    bundle_identifier: "com.apple.Notes",
    provider: "macos-windows",
};
pub const FINDER: FixtureApplication = FixtureApplication {
    display_name: "Finder",
    bundle_identifier: "com.apple.finder",
    provider: "macos-windows",
};

/// The window provider's id, for generic windows.
pub const WINDOW_PROVIDER: &str = "macos-windows";

/// Builds one [`IndexedThing`].
pub struct ThingBuilder {
    indexed: IndexedThing,
}

/// Starts a Thing with the fields every Thing has.
pub fn thing(id: &str, title: &str, kind: &str, application: FixtureApplication) -> ThingBuilder {
    ThingBuilder {
        indexed: IndexedThing {
            thing: Thing {
                details: ThingDetails {
                    anchors: None,
                    application: Application {
                        bundle_identifier: BundleIdentifier::try_from(
                            application.bundle_identifier,
                        )
                        .expect("fixture bundle identifiers fit"),
                        display_name: DisplayName::try_from(application.display_name)
                            .expect("fixture display names fit"),
                    },
                    focusable: Focusability::Focusable,
                    icon: None,
                    kind: Kind::try_from(kind).expect("fixture kinds fit"),
                    metadata: None,
                    position: None,
                    title: Title::try_from(title).expect("fixture titles fit"),
                },
                id: ThingId::try_from(id).expect("fixture ids fit"),
                parent: None,
                provider: ProviderId::try_from(application.provider)
                    .expect("fixture provider ids fit"),
            },
            alias_names: AliasNameList::default(),
            recency: None,
        },
    }
}

impl ThingBuilder {
    pub fn provider(mut self, provider: &str) -> Self {
        self.indexed.thing.provider =
            ProviderId::try_from(provider).expect("fixture provider ids fit");
        self
    }

    pub fn parent(mut self, parent_id: &str) -> Self {
        self.indexed.thing.parent = Some(ThingId::try_from(parent_id).expect("fixture ids fit"));
        self
    }

    pub fn position(mut self, position: i64) -> Self {
        self.indexed.thing.details.position =
            Some(BoundedInteger::new(position).expect("fixture positions fit"));
        self
    }

    pub fn metadata(mut self, name: &str, value: &str, searchable: bool) -> Self {
        let entry = MetadataEntry {
            name: MetadataName::try_from(name).expect("fixture metadata names fit"),
            searchable,
            value: MetadataValue::try_from(value).expect("fixture metadata values fit"),
        };
        let mut entries = self
            .indexed
            .thing
            .details
            .metadata
            .take()
            .map_or_else(Vec::new, tfii_protocol::bounded::BoundedVec::into_vec);
        entries.push(entry);
        self.indexed.thing.details.metadata =
            Some(tfii_protocol::bounded::BoundedVec::new(entries).expect("fixture metadata fits"));
        self
    }

    pub fn alias(mut self, alias_name: &str) -> Self {
        let mut alias_names = std::mem::take(&mut self.indexed.alias_names).into_vec();
        alias_names.push(AliasName::try_from(alias_name).expect("fixture aliases fit"));
        self.indexed.alias_names =
            AliasNameList::new(alias_names).expect("fixture alias lists fit the schema bound");
        self
    }

    pub fn recency(mut self, rank: u32) -> Self {
        self.indexed.recency = Some(RecencyRank(rank));
        self
    }

    pub fn build(self) -> IndexedThing {
        self.indexed
    }
}

/// The label section 7's table uses for browser tabs, supplied as the daemon
/// would supply a provider's label.
pub fn fixture_kind_labels() -> KindLabels {
    let mut kind_labels = KindLabels::new();
    kind_labels.insert(
        Kind::try_from("browser.tab").expect("fits"),
        DisplayName::try_from("Browser tab").expect("fits"),
    );
    kind_labels.insert(
        Kind::try_from("browser.window").expect("fits"),
        DisplayName::try_from("Browser window").expect("fits"),
    );
    kind_labels
}

/// Ids of the fixture registry's Things that tests name.
pub mod fixture_ids {
    pub const STOPBATH_PROJECT: &str = "jetbrains:1:stopbath";
    pub const SPEC_TAB: &str = "jetbrains:1:stopbath/SPEC.md";
    pub const MAIN_TAB: &str = "jetbrains:1:stopbath/main.go";
    pub const ACTIONS_TAB: &str = "browser-bridge:2:tab-1";
    pub const STOPBATH_SESSION: &str = "terminal:3:session-1";
    pub const DOCUMENTATION_TAB: &str = "browser-bridge:4:tab-1";
    pub const CHEMISTRY_TAB: &str = "browser-bridge:2:tab-2";
    pub const FIREFOX_WINDOW: &str = "browser-bridge:2:window-1";
    pub const PULL_REQUESTS_TAB: &str = "browser-bridge:2:tab-3";
    pub const INBOX_TAB: &str = "browser-bridge:2:tab-4";
    pub const GENERIC_FIREFOX_WINDOW: &str = "macos-windows:5:window-77";
    pub const PIPELINE_TAB: &str = "browser-bridge:2:tab-5";
    pub const PHOTON_PROJECT: &str = "jetbrains:1:photon";
    pub const SERVER_TAB: &str = "jetbrains:1:photon/server.go";
    pub const ZSH_SESSION: &str = "terminal:3:session-2";
    pub const NOTES_WINDOW: &str = "macos-windows:5:window-12";
    pub const DOWNLOADS_WINDOW: &str = "macos-windows:5:window-13";
    pub const SECOND_FIREFOX_WINDOW: &str = "browser-bridge:2:window-2";
    pub const RELEASES_TAB: &str = "browser-bridge:2:tab-6";
    pub const ISSUES_TAB: &str = "browser-bridge:2:tab-7";
    pub const CHANGELOG_TAB: &str = "browser-bridge:2:tab-8";
}

/// The fixture registry: section 7's six `StopBath` rows, things near them in
/// spelling, a browser window collapsed with its window provider twin (WD7),
/// a window whose tabs carry positions with a gap where a tab is never
/// reported (revision 29), and Things that match only by alias, metadata or
/// application.
pub fn fixture_registry() -> IndexInput {
    use fixture_ids as ids;
    let things = vec![
        thing(
            ids::STOPBATH_PROJECT,
            "StopBath",
            "jetbrains.project",
            GOLAND,
        )
        .metadata("path", "/Users/fixture/src/stopbath", true)
        .build(),
        thing(ids::SPEC_TAB, "SPEC.md", "jetbrains.editor_tab", GOLAND)
            .parent(ids::STOPBATH_PROJECT)
            .metadata("path", "/Users/fixture/src/stopbath/SPEC.md", false)
            .build(),
        thing(ids::MAIN_TAB, "main.go", "jetbrains.editor_tab", GOLAND)
            .parent(ids::STOPBATH_PROJECT)
            .build(),
        thing(
            ids::ACTIONS_TAB,
            "StopBath / Actions",
            "browser.tab",
            FIREFOX,
        )
        .metadata("url", "https://github.com/fixture/stopbath/actions", true)
        .build(),
        thing(
            ids::STOPBATH_SESSION,
            "stopbath",
            "terminal.session",
            TERMINAL,
        )
        .build(),
        thing(
            ids::DOCUMENTATION_TAB,
            "StopBath documentation",
            "browser.tab",
            EDGE,
        )
        .metadata("url", "https://docs.example.org/stopbath", true)
        .build(),
        thing(
            ids::CHEMISTRY_TAB,
            "Photographic stop bath chemistry",
            "browser.tab",
            FIREFOX,
        )
        .metadata("url", "https://chemistry.example.org/darkroom", true)
        .build(),
        thing(ids::FIREFOX_WINDOW, "", "browser.window", FIREFOX).build(),
        thing(
            ids::PULL_REQUESTS_TAB,
            "Pull requests",
            "browser.tab",
            FIREFOX,
        )
        .parent(ids::FIREFOX_WINDOW)
        .metadata("url", "https://github.com/fixture/stopbath/pulls", true)
        .build(),
        thing(ids::INBOX_TAB, "Inbox", "browser.tab", FIREFOX)
            .parent(ids::FIREFOX_WINDOW)
            .metadata("url", "https://mail.example.org/inbox", true)
            .build(),
        thing(
            ids::GENERIC_FIREFOX_WINDOW,
            "Inbox, Mozilla Firefox",
            "macos.window",
            FIREFOX,
        )
        .provider(WINDOW_PROVIDER)
        .build(),
        thing(ids::PIPELINE_TAB, "Pipeline 4521", "browser.tab", FIREFOX)
            .parent(ids::FIREFOX_WINDOW)
            .metadata("url", "https://builds.example.org/pipelines/4521", true)
            .alias("deploys")
            .build(),
        thing(ids::PHOTON_PROJECT, "Photon", "jetbrains.project", GOLAND).build(),
        thing(ids::SERVER_TAB, "server.go", "jetbrains.editor_tab", GOLAND)
            .parent(ids::PHOTON_PROJECT)
            .build(),
        thing(ids::ZSH_SESSION, "zsh", "terminal.session", TERMINAL).build(),
        thing(ids::NOTES_WINDOW, "Shopping list", "macos.window", NOTES).build(),
        thing(ids::DOWNLOADS_WINDOW, "Downloads", "macos.window", FINDER).build(),
    ];
    let mut things = things;
    things.extend(positioned_tabs());
    IndexInput {
        things,
        collapsed: vec![CollapsedAssociation {
            generic: ThingId::try_from(ids::GENERIC_FIREFOX_WINDOW).expect("fits"),
            richer: ThingId::try_from(ids::FIREFOX_WINDOW).expect("fits"),
        }],
        kind_labels: fixture_kind_labels(),
    }
}

/// A Firefox window whose tabs carry positions (revision 29), with a gap at
/// 2 where a tab is never reported, so section 7's positioned row names its
/// nearest shown neighbours.
fn positioned_tabs() -> Vec<IndexedThing> {
    use fixture_ids as ids;
    vec![
        thing(ids::SECOND_FIREFOX_WINDOW, "", "browser.window", FIREFOX).build(),
        thing(ids::RELEASES_TAB, "Releases", "browser.tab", FIREFOX)
            .parent(ids::SECOND_FIREFOX_WINDOW)
            .position(0)
            .build(),
        thing(
            ids::ISSUES_TAB,
            "StopBath / Milestones",
            "browser.tab",
            FIREFOX,
        )
        .parent(ids::SECOND_FIREFOX_WINDOW)
        .position(1)
        .build(),
        thing(ids::CHANGELOG_TAB, "Changelog", "browser.tab", FIREFOX)
            .parent(ids::SECOND_FIREFOX_WINDOW)
            .position(3)
            .build(),
    ]
}

pub fn fixture_index() -> SearchIndex {
    SearchIndex::build(fixture_registry()).expect("the fixture registry is well formed")
}

pub fn search_params(query: &str, limit: i64) -> ThingsSearchParams {
    ThingsSearchParams {
        limit: BoundedInteger::new(limit).expect("a limit within 1 to 200"),
        query: Query::try_from(query).expect("a query within the bound"),
    }
}

pub fn search(
    index: &SearchIndex,
    query: &str,
    limit: i64,
    recency: RecencyMode,
) -> Vec<SearchResult> {
    index
        .search(&search_params(query, limit), recency)
        .expect("the query is accepted")
}

/// The ids of the results, best first.
pub fn result_ids(results: &[SearchResult]) -> Vec<String> {
    results
        .iter()
        .map(|result| result.thing.id.to_string())
        .collect()
}

pub fn search_ids(index: &SearchIndex, query: &str, limit: i64) -> Vec<String> {
    result_ids(&search(index, query, limit, RecencyMode::Off))
}

/// A deterministic pseudo random sequence, so synthetic registries are the
/// same on every machine without a random number crate.
pub struct SeededSequence {
    state: u64,
}

impl SeededSequence {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next value below `bound`, from a 64 bit linear congruential
    /// generator (Knuth's constants), using the high bits.
    pub fn next_below(&mut self, bound: usize) -> usize {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let high_bits = self.state >> 33;
        usize::try_from(high_bits).expect("31 bits fit a usize") % bound
    }

    pub fn pick<'list, T>(&mut self, choices: &'list [T]) -> &'list T {
        &choices[self.next_below(choices.len())]
    }
}

const SYNTHETIC_WORDS: &[&str] = &[
    "alpha", "budget", "camera", "delta", "editor", "filter", "garden", "harbour", "index",
    "journal", "kernel", "ledger", "metric", "network", "orbit", "parcel", "quartz", "render",
    "signal", "travel", "update", "vector", "window", "yellow", "zenith", "review", "release",
    "invoice", "meeting", "draft", "photo", "recipe", "server", "client", "report", "summary",
];

const SYNTHETIC_APPLICATIONS: &[FixtureApplication] =
    &[GOLAND, FIREFOX, EDGE, TERMINAL, NOTES, FINDER];

/// A registry of `count` synthetic Things from a fixed seed, built as
/// experiment 6 built its registry: titles of two to five words from a fixed
/// list, browser tabs with a URL under browser windows, editor tabs under
/// projects, an alias on one Thing in fifty, plus the fixture registry.
pub fn synthetic_registry(count: usize, seed: u64) -> IndexInput {
    let mut sequence = SeededSequence::new(seed);
    let mut input = fixture_registry();
    let mut container_ids: Vec<(String, FixtureApplication)> = Vec::new();
    let mut position = 0;
    while input.things.len() < count {
        position += 1;
        let application = *sequence.pick(SYNTHETIC_APPLICATIONS);
        let word_count = 2 + sequence.next_below(4);
        let title = (0..word_count)
            .map(|_| *sequence.pick(SYNTHETIC_WORDS))
            .collect::<Vec<_>>()
            .join(" ");
        let id = format!("{}:9:synthetic-{position}", application.provider);
        let is_container = sequence.next_below(10) == 0;
        let kind = match (application.provider, is_container) {
            ("browser-bridge", true) => "browser.window",
            ("browser-bridge", false) => "browser.tab",
            ("jetbrains", true) => "jetbrains.project",
            ("jetbrains", false) => "jetbrains.editor_tab",
            ("terminal", _) => "terminal.session",
            _ => "macos.window",
        };
        let mut builder = thing(&id, &title, kind, application);
        if kind == "browser.tab" {
            let host = sequence.pick(SYNTHETIC_WORDS);
            let path = sequence.pick(SYNTHETIC_WORDS);
            builder = builder.metadata(
                "url",
                &format!("https://{host}.example.org/{path}/{position}"),
                true,
            );
        }
        if !is_container {
            let matching_container =
                container_ids
                    .iter()
                    .rev()
                    .find(|(_, container_application)| {
                        container_application.provider == application.provider
                    });
            if let Some((container_id, _)) = matching_container {
                builder = builder.parent(container_id);
            }
        }
        if position % 50 == 0 {
            builder = builder.alias(sequence.pick(SYNTHETIC_WORDS));
        }
        if is_container {
            container_ids.push((id.clone(), application));
        }
        input.things.push(builder.build());
    }
    input
}

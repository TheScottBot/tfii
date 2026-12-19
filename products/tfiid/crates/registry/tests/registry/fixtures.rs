//! Shared fixtures. Every value is synthetic (datum 0.17 item 17).

use tfii_protocol::bounded::{BoundedInteger, BoundedVec};
use tfii_protocol::generated::{
    Anchors, Application, Bounds, Continuity, FeedChange, Focusability, HelloParams,
    KindDeclaration, LocalId, MetadataEntry, PROTOCOL_VERSION, ProvidedThing, ProviderChange,
    ProviderChangesParams, ProviderSnapshotParams, ThingDetails, ThingId,
};
use tfiid_registry::{
    AliasRuleSet, IdentityScope, MutationOutcome, ProviderSessionHello, Registry, RegistryLimits,
    SessionEpoch, ThingIdentity,
};

pub const BROWSER_PROVIDER: &str = "browser";
pub const WINDOW_PROVIDER: &str = "macos.windows";
pub const IDE_PROVIDER: &str = "jetbrains";

pub const TAB_KIND: &str = "browser.tab";
pub const BROWSER_WINDOW_KIND: &str = "browser.window";
pub const MACOS_WINDOW_KIND: &str = "macos.window";
pub const PROJECT_KIND: &str = "jetbrains.project";

pub const FIXTURE_LIMITS: RegistryLimits = RegistryLimits {
    maximum_sessions_per_provider: 4,
    maximum_things_per_session: 64,
};

pub fn new_registry() -> Registry {
    Registry::new(FIXTURE_LIMITS, AliasRuleSet::default())
}

/// The kinds the browser bridge declares: tabs and windows, both session
/// continuity.
pub const BROWSER_KINDS: &[(&str, Continuity)] = &[
    (TAB_KIND, Continuity::Session),
    (BROWSER_WINDOW_KIND, Continuity::Session),
];
pub const WINDOW_KINDS: &[(&str, Continuity)] = &[(MACOS_WINDOW_KIND, Continuity::Session)];
pub const IDE_KINDS: &[(&str, Continuity)] = &[(PROJECT_KIND, Continuity::Durable)];

pub fn provider_hello(
    provider_id: &str,
    instance_label: &str,
    kinds: &[(&str, Continuity)],
) -> HelloParams {
    let declarations = kinds
        .iter()
        .map(|(kind, continuity)| KindDeclaration {
            continuity: *continuity,
            display_name: None,
            kind: (*kind).try_into().expect("fixture kind fits"),
        })
        .collect();
    HelloParams::Provider {
        can_focus: true,
        display_name: provider_id.try_into().expect("fixture display name fits"),
        instance_label: instance_label
            .try_into()
            .expect("fixture instance label fits"),
        kinds: BoundedVec::new(declarations).expect("fixture kinds fit"),
        protocol: PROTOCOL_VERSION,
        provider_id: provider_id.try_into().expect("fixture provider id fits"),
    }
}

pub fn open(
    registry: &mut Registry,
    provider_id: &str,
    instance_label: &str,
    kinds: &[(&str, Continuity)],
) -> SessionEpoch {
    let hello = ProviderSessionHello::try_from(provider_hello(provider_id, instance_label, kinds))
        .expect("a provider hello");
    registry.open_session(hello).expect("the session opens")
}

pub fn local(local_id: &str) -> LocalId {
    local_id.try_into().expect("fixture local id fits")
}

pub fn provided(local_id: &str, kind: &str, title: &str) -> ProvidedThing {
    ProvidedThing {
        details: ThingDetails {
            anchors: None,
            application: Application {
                bundle_identifier: "org.example.fixture"
                    .try_into()
                    .expect("fixture bundle identifier fits"),
                display_name: "Fixture".try_into().expect("fixture display name fits"),
            },
            focusable: Focusability::Focusable,
            icon: None,
            kind: kind.try_into().expect("fixture kind fits"),
            metadata: None,
            position: None,
            title: title.try_into().expect("fixture title fits"),
        },
        local_id: local(local_id),
        parent_local_id: None,
    }
}

pub fn with_parent(mut thing: ProvidedThing, parent_local_id: &str) -> ProvidedThing {
    thing.parent_local_id = Some(local(parent_local_id));
    thing
}

pub fn with_metadata(mut thing: ProvidedThing, name: &str, value: &str) -> ProvidedThing {
    let mut entries = thing
        .details
        .metadata
        .take()
        .map_or_default(BoundedVec::into_vec);
    entries.push(MetadataEntry {
        name: name.try_into().expect("fixture metadata name fits"),
        searchable: true,
        value: value.try_into().expect("fixture metadata value fits"),
    });
    thing.details.metadata = Some(BoundedVec::new(entries).expect("fixture metadata fits"));
    thing
}

/// Window anchors: a title and a frame, the facts both the window provider and
/// the browser bridge can see.
pub fn with_window_anchors(
    mut thing: ProvidedThing,
    window_title: &str,
    frame_x: i64,
    frame_width: i64,
) -> ProvidedThing {
    thing.details.anchors = Some(Anchors {
        bounds: Some(Bounds {
            height: BoundedInteger::new(600).expect("fixture height fits"),
            width: BoundedInteger::new(frame_width).expect("fixture width fits"),
            x: BoundedInteger::new(frame_x).expect("fixture x fits"),
            y: BoundedInteger::new(40).expect("fixture y fits"),
        }),
        process_id: None,
        window_number: None,
        window_title: Some(window_title.try_into().expect("fixture window title fits")),
    });
    thing
}

pub fn with_process_anchor(mut thing: ProvidedThing, process_id: i64) -> ProvidedThing {
    thing.details.anchors = Some(Anchors {
        process_id: Some(BoundedInteger::new(process_id).expect("fixture process id fits")),
        ..Anchors::default()
    });
    thing
}

pub fn snapshot_part(part: i64, last: bool, things: Vec<ProvidedThing>) -> ProviderSnapshotParams {
    ProviderSnapshotParams {
        last,
        part: BoundedInteger::new(part).expect("fixture part fits"),
        things: BoundedVec::new(things).expect("fixture snapshot part fits"),
    }
}

pub fn whole_snapshot(things: Vec<ProvidedThing>) -> ProviderSnapshotParams {
    snapshot_part(0, true, things)
}

pub fn changes(changes: Vec<ProviderChange>) -> ProviderChangesParams {
    ProviderChangesParams {
        changes: BoundedVec::new(changes).expect("fixture changes fit"),
    }
}

pub fn added(thing: ProvidedThing) -> ProviderChange {
    ProviderChange::Added { thing }
}

pub fn changed(thing: ProvidedThing) -> ProviderChange {
    ProviderChange::Changed { thing }
}

pub fn removed(local_id: &str) -> ProviderChange {
    ProviderChange::Removed {
        local_id: local(local_id),
    }
}

pub fn snapshot(registry: &mut Registry, epoch: SessionEpoch, things: Vec<ProvidedThing>) {
    let outcome = registry
        .apply_snapshot_part(epoch, whole_snapshot(things))
        .expect("the session is live");
    assert!(outcome.refusals.is_empty(), "{:?}", outcome.refusals);
}

pub fn session_id(provider_id: &str, epoch: SessionEpoch, local_id: &str) -> ThingId {
    ThingIdentity {
        provider_id: provider_id.try_into().expect("fixture provider id fits"),
        scope: IdentityScope::Session(epoch),
        local_id: local(local_id),
    }
    .encode()
    .expect("fixture id fits")
}

pub fn durable_id(provider_id: &str, local_id: &str) -> ThingId {
    ThingIdentity {
        provider_id: provider_id.try_into().expect("fixture provider id fits"),
        scope: IdentityScope::Durable,
        local_id: local(local_id),
    }
    .encode()
    .expect("fixture id fits")
}

pub fn live_ids(registry: &Registry) -> Vec<ThingId> {
    registry.things().map(|thing| thing.id.clone()).collect()
}

pub fn title_of(registry: &Registry, id: &ThingId) -> Option<String> {
    registry
        .thing(id)
        .map(|thing| thing.details.title.to_string())
}

/// One feed change, reduced to what a test compares: which change, and which
/// Thing.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum FeedEntry {
    Added(ThingId),
    Changed(ThingId),
    Removed(ThingId),
    Snapshot,
}

pub fn feed_entry(change: &FeedChange) -> FeedEntry {
    match change {
        FeedChange::Added { thing } => FeedEntry::Added(thing.id.clone()),
        FeedChange::Changed { thing } => FeedEntry::Changed(thing.id.clone()),
        FeedChange::Removed { id } => FeedEntry::Removed(id.clone()),
        FeedChange::Snapshot { .. } => FeedEntry::Snapshot,
    }
}

/// The outcome's feed entries, sorted, for tests that do not care about order.
pub fn sorted_feed(outcome: &MutationOutcome) -> Vec<FeedEntry> {
    let mut entries: Vec<FeedEntry> = outcome
        .feed_changes
        .iter()
        .map(|event| feed_entry(&event.change))
        .collect();
    entries.sort();
    entries
}

/// A registry with a browser session and a window provider session open, the
/// browser already reporting a window holding one tab, `t1`, plus `extra`.
pub struct BrowserAndWindows {
    pub registry: Registry,
    pub browser_epoch: SessionEpoch,
    pub window_epoch: SessionEpoch,
}

pub fn browser_and_windows(extra: Vec<ProvidedThing>) -> BrowserAndWindows {
    let mut registry = new_registry();
    let browser_epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let window_epoch = open(&mut registry, WINDOW_PROVIDER, "macOS", WINDOW_KINDS);
    let mut things = vec![
        provided("w1", BROWSER_WINDOW_KIND, "Firefox"),
        with_parent(provided("t1", TAB_KIND, "StopBath"), "w1"),
    ];
    things.extend(extra);
    snapshot(&mut registry, browser_epoch, things);
    BrowserAndWindows {
        registry,
        browser_epoch,
        window_epoch,
    }
}

//! Fixtures for these probes only, beside the shared ones they build on.

use tfii_protocol::generated::{Continuity, ProvidedThing, ProviderChange, ThingId};
use tfiid_registry::{AliasRuleSet, MutationOutcome, Registry, RegistryLimits, SessionEpoch};

use crate::fixtures::{
    BROWSER_PROVIDER, BROWSER_WINDOW_KIND, TAB_KIND, changes, provided, session_id, snapshot_part,
};

/// Browser kinds where windows are durable, so a local id moving from a tab
/// to a window changes continuity and so changes id.
pub const MIXED_CONTINUITY_KINDS: [(&str, Continuity); 2] = [
    (TAB_KIND, Continuity::Session),
    (BROWSER_WINDOW_KIND, Continuity::Durable),
];

pub fn bounded_registry(
    maximum_sessions_per_provider: usize,
    maximum_things_per_session: usize,
) -> Registry {
    Registry::new(
        RegistryLimits {
            maximum_sessions_per_provider,
            maximum_things_per_session,
        },
        AliasRuleSet::default(),
    )
}

/// Applies changes to a session that must be live.
pub fn report(
    registry: &mut Registry,
    epoch: SessionEpoch,
    provider_changes: Vec<ProviderChange>,
) -> MutationOutcome {
    registry
        .apply_changes(epoch, changes(provider_changes))
        .expect("the probe's session is live")
}

/// Applies one snapshot part to a session that must be live.
pub fn report_part(
    registry: &mut Registry,
    epoch: SessionEpoch,
    part: i64,
    last: bool,
    things: Vec<ProvidedThing>,
) -> MutationOutcome {
    registry
        .apply_snapshot_part(epoch, snapshot_part(part, last, things))
        .expect("the probe's session is live")
}

pub fn tab_things(local_ids: &[&str]) -> Vec<ProvidedThing> {
    local_ids
        .iter()
        .map(|local_id| provided(local_id, TAB_KIND, "Probe tab"))
        .collect()
}

pub fn browser_ids(epoch: SessionEpoch, local_ids: &[&str]) -> Vec<ThingId> {
    local_ids
        .iter()
        .map(|local_id| session_id(BROWSER_PROVIDER, epoch, local_id))
        .collect()
}

pub fn parent_of(registry: &Registry, id: &ThingId) -> Option<ThingId> {
    registry.thing(id).and_then(|thing| thing.parent.clone())
}

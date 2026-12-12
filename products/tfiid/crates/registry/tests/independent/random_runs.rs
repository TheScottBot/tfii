//! Larger random runs across several providers and sessions, checking after
//! every step the properties the specification states: the parent tree never
//! forms a cycle and links only within a session, a subscriber's copy built
//! from a feed snapshot plus later changes equals the live state field by
//! field, sequence numbers rise by one with no gap, every live Thing belongs
//! to a live session, and associations join live Things of different
//! providers, each Thing in at most one.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError};
use tfii_protocol::generated::{Continuity, ProvidedThing, ProviderChange, ThingId};
use tfiid_registry::{
    AliasRuleSet, MutationOutcome, RefusalCategory, Registry, RegistryLimits, SessionEpoch,
};

use crate::fixtures::{
    added, changes, provided, removed, snapshot_part, with_parent, with_window_anchors,
};
use crate::subscriber::{Subscriber, registry_view};

const PROVIDERS: [&str; 2] = ["browser", "macos.windows"];
const KINDS: [(&str, Continuity); 3] = [
    ("browser.tab", Continuity::Session),
    ("browser.window", Continuity::Durable),
    ("macos.window", Continuity::Session),
];
const LOCAL_ID_POOL: u8 = 8;
/// Every refusal category. `refusal_category_position` matches exhaustively,
/// so a category added to the crate fails to compile here until it is listed.
const ALL_REFUSAL_CATEGORIES: [RefusalCategory; 10] = [
    RefusalCategory::UndeclaredKind,
    RefusalCategory::DurableIdHeldByAnotherSession,
    RefusalCategory::ThingIdTooLong,
    RefusalCategory::TooManyThingsInSession,
    RefusalCategory::UnknownLocalIdRemoved,
    RefusalCategory::SnapshotPartOutOfOrder,
    RefusalCategory::ParentWouldFormCycle,
    RefusalCategory::AliasNamesPastBound,
    RefusalCategory::EvictedAtBound,
    RefusalCategory::FeedSequenceExhausted,
];

/// Each category's place in `ALL_REFUSAL_CATEGORIES`. No wildcard arm, on
/// purpose: see that list.
const fn refusal_category_position(category: RefusalCategory) -> usize {
    match category {
        RefusalCategory::UndeclaredKind => 0,
        RefusalCategory::DurableIdHeldByAnotherSession => 1,
        RefusalCategory::ThingIdTooLong => 2,
        RefusalCategory::TooManyThingsInSession => 3,
        RefusalCategory::UnknownLocalIdRemoved => 4,
        RefusalCategory::SnapshotPartOutOfOrder => 5,
        RefusalCategory::ParentWouldFormCycle => 6,
        RefusalCategory::AliasNamesPastBound => 7,
        RefusalCategory::EvictedAtBound => 8,
        RefusalCategory::FeedSequenceExhausted => 9,
    }
}

#[test]
fn the_category_list_holds_every_category_once() {
    for (position, category) in ALL_REFUSAL_CATEGORIES.iter().enumerate() {
        assert_eq!(
            refusal_category_position(*category),
            position,
            "{category:?}"
        );
    }
}

#[derive(Debug, Clone)]
struct Report {
    local: u8,
    kind: usize,
    parent: Option<u8>,
    frame: Option<i64>,
    title: u8,
}

#[derive(Debug, Clone)]
enum Step {
    Open {
        provider: usize,
    },
    End {
        slot: usize,
    },
    Changes {
        slot: usize,
        reports: Vec<Option<Report>>,
        removals: Vec<u8>,
    },
    Part {
        slot: usize,
        part: i64,
        last: bool,
        reports: Vec<Report>,
    },
    Subscribe,
}

fn any_report() -> impl Strategy<Value = Report> {
    (
        0..LOCAL_ID_POOL,
        0..KINDS.len(),
        prop::option::of(0..LOCAL_ID_POOL),
        prop::option::weighted(0.4, 0_i64..2),
        0_u8..3,
    )
        .prop_map(|(local, kind, parent, frame, title)| Report {
            local,
            kind,
            parent,
            frame,
            title,
        })
}

fn any_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        2 => (0..PROVIDERS.len()).prop_map(|provider| Step::Open { provider }),
        1 => (0_usize..6).prop_map(|slot| Step::End { slot }),
        6 => (
            0_usize..6,
            prop::collection::vec(prop::option::of(any_report()), 0..6),
            prop::collection::vec(0..LOCAL_ID_POOL, 0..3),
        )
            .prop_map(|(slot, reports, removals)| Step::Changes { slot, reports, removals }),
        3 => (0_usize..6, 0_i64..3, any::<bool>(), prop::collection::vec(any_report(), 0..8))
            .prop_map(|(slot, part, last, reports)| Step::Part { slot, part, last, reports }),
        1 => Just(Step::Subscribe),
    ]
}

fn provided_from(report: &Report) -> ProvidedThing {
    let (kind, _) = KINDS[report.kind];
    let mut thing = provided(
        &report.local.to_string(),
        kind,
        &format!("Title {}", report.title),
    );
    if let Some(frame) = report.frame {
        thing = with_window_anchors(
            thing,
            &format!("Window {}", report.title % 2),
            frame * 100,
            800,
        );
    }
    match report.parent {
        Some(parent) => with_parent(thing, &parent.to_string()),
        None => thing,
    }
}

struct RandomRun {
    registry: Registry,
    /// Every epoch ever opened, live or not, so a step may name an ended one.
    epochs: Vec<SessionEpoch>,
    subscribers: Vec<Subscriber>,
    refusals_reported: u64,
}

impl RandomRun {
    fn epoch_at(&self, slot: usize) -> Option<SessionEpoch> {
        if self.epochs.is_empty() {
            None
        } else {
            Some(self.epochs[slot % self.epochs.len()])
        }
    }

    fn publish(&mut self, outcome: &MutationOutcome) {
        for subscriber in &mut self.subscribers {
            subscriber.take(outcome);
        }
    }

    fn take(&mut self, step: Step) {
        let live: BTreeSet<SessionEpoch> = self
            .registry
            .sessions()
            .iter()
            .map(|session| session.epoch)
            .collect();
        let outcome = match step {
            Step::Open { provider } => {
                let kinds: Vec<(&str, Continuity)> = KINDS.to_vec();
                let hello = tfiid_registry::ProviderSessionHello::try_from(
                    crate::fixtures::provider_hello(PROVIDERS[provider], "Label", &kinds),
                )
                .expect("a provider hello");
                if let Ok(epoch) = self.registry.open_session(hello) {
                    self.epochs.push(epoch);
                }
                None
            }
            Step::End { slot } => self.epoch_at(slot).map(|epoch| {
                let result = self.registry.end_session(epoch);
                assert_eq!(result.is_ok(), live.contains(&epoch));
                result
            }),
            Step::Changes {
                slot,
                reports,
                removals,
            } => self.epoch_at(slot).map(|epoch| {
                let mut provider_changes: Vec<ProviderChange> = reports
                    .iter()
                    .flatten()
                    .map(|report| added(provided_from(report)))
                    .collect();
                provider_changes.extend(removals.iter().map(|local| removed(&local.to_string())));
                self.registry
                    .apply_changes(epoch, changes(provider_changes))
            }),
            Step::Part {
                slot,
                part,
                last,
                reports,
            } => self.epoch_at(slot).map(|epoch| {
                let things = reports.iter().map(provided_from).collect();
                self.registry
                    .apply_snapshot_part(epoch, snapshot_part(part, last, things))
            }),
            Step::Subscribe => {
                self.subscribers
                    .push(Subscriber::starting_from(&self.registry));
                None
            }
        };
        if let Some(Ok(outcome)) = outcome {
            self.refusals_reported += outcome.refusals.len() as u64;
            self.publish(&outcome);
        }
    }
}

fn check(random_run: &RandomRun) -> Result<(), TestCaseError> {
    let registry = &random_run.registry;
    let live_sessions: BTreeMap<SessionEpoch, usize> = registry
        .sessions()
        .iter()
        .map(|session| (session.epoch, session.thing_count))
        .collect();
    let total: usize = live_sessions.values().sum();
    prop_assert_eq!(total, registry.things().count(), "session counts add up");
    let maximum_things = registry.limits().maximum_things_per_session;
    for (epoch, thing_count) in &live_sessions {
        prop_assert!(
            *thing_count <= maximum_things * 2,
            "session {} holds {} Things, past twice its bound of {}",
            epoch.get(),
            thing_count,
            maximum_things
        );
    }

    let live: BTreeSet<ThingId> = registry.things().map(|thing| thing.id.clone()).collect();
    for thing in registry.things() {
        let route = registry.route_focus(&thing.id);
        let tfiid_registry::FocusRoute::Session { epoch, .. } = route else {
            return Err(TestCaseError::fail("a live Thing routes nowhere"));
        };
        prop_assert!(
            live_sessions.contains_key(&epoch),
            "owned by a live session"
        );

        let ancestors: Vec<ThingId> = std::iter::successors(thing.parent.clone(), |ancestor| {
            registry
                .thing(ancestor)
                .and_then(|parent| parent.parent.clone())
        })
        .take(live.len() + 1)
        .collect();
        let distinct_ancestors: BTreeSet<&ThingId> = ancestors.iter().collect();
        prop_assert!(
            distinct_ancestors.len() == ancestors.len() && !distinct_ancestors.contains(&thing.id),
            "the tree never forms a cycle"
        );
        for ancestor in &ancestors {
            prop_assert!(live.contains(ancestor), "a link names a live Thing");
            let same_session = matches!(
                registry.route_focus(ancestor),
                tfiid_registry::FocusRoute::Session { epoch: ancestor_epoch, .. } if ancestor_epoch == epoch
            );
            prop_assert!(same_session, "links stay within a session");
        }
        if let Some(parent) = &thing.parent {
            prop_assert!(registry.children_of(parent).contains(&&thing.id));
        }
        for child in registry.children_of(&thing.id) {
            let linked_parent = registry
                .thing(child)
                .and_then(|child_thing| child_thing.parent.as_ref());
            prop_assert_eq!(linked_parent, Some(&thing.id), "children agree with links");
        }
    }

    check_associations(registry)?;
    check_counts_and_feed(random_run)
}

fn check_associations(registry: &Registry) -> Result<(), TestCaseError> {
    let mut associated = BTreeSet::new();
    for association in registry.associations() {
        let kept = registry.thing(&association.kept);
        let collapsed = registry.thing(&association.collapsed);
        prop_assert!(
            kept.is_some() && collapsed.is_some(),
            "associations join live Things"
        );
        if let (Some(kept_thing), Some(collapsed_thing)) = (kept, collapsed) {
            prop_assert_ne!(&kept_thing.provider, &collapsed_thing.provider);
            prop_assert!(
                registry.children_of(&kept_thing.id).len()
                    > registry.children_of(&collapsed_thing.id).len(),
                "the kept side is the richer"
            );
        }
        prop_assert!(
            associated.insert(association.kept.clone()),
            "one association per Thing"
        );
        prop_assert!(
            associated.insert(association.collapsed.clone()),
            "one association per Thing"
        );
    }

    Ok(())
}

fn check_counts_and_feed(random_run: &RandomRun) -> Result<(), TestCaseError> {
    let registry = &random_run.registry;
    let counted: u64 = ALL_REFUSAL_CATEGORIES
        .iter()
        .map(|category| registry.counters().refusals(*category))
        .sum();
    prop_assert_eq!(
        counted,
        random_run.refusals_reported,
        "every refusal reported is counted"
    );

    let mut expected = expected_associations(registry);
    expected.sort();
    let mut actual: Vec<(ThingId, ThingId)> = registry
        .associations()
        .iter()
        .map(|association| (association.kept.clone(), association.collapsed.clone()))
        .collect();
    actual.sort();
    prop_assert_eq!(actual, expected, "associations are current");

    let view = registry_view(registry);
    for subscriber in &random_run.subscribers {
        prop_assert!(
            subscriber.inconsistencies.is_empty(),
            "{:?}",
            subscriber.inconsistencies
        );
        prop_assert_eq!(subscriber.view(), &view);
    }
    Ok(())
}

proptest! {
    #![proptest_config(Config { cases: 512, ..Config::default() })]

    #[test]
    fn random_runs_across_sessions_keep_every_stated_property(
        steps in prop::collection::vec(any_step(), 1..120)
    ) {
        let mut random_run = RandomRun {
            registry: Registry::new(
                RegistryLimits { maximum_sessions_per_provider: 3, maximum_things_per_session: 3 },
                AliasRuleSet::default(),
            ),
            epochs: Vec::new(),
            subscribers: vec![Subscriber::default()],
            refusals_reported: 0,
        };
        for step in steps {
            random_run.take(step);
            check(&random_run)?;
        }
    }
}

/// An oracle for section 4's rule, written from the specification: two Things
/// of different providers match when every anchor both carry agrees and at
/// least one window identifying anchor (number or bounds) does; they are
/// associated only when each is the other's one match, and WD7 keeps the side
/// with more children, declining a tie.
fn expected_associations(registry: &Registry) -> Vec<(ThingId, ThingId)> {
    use tfii_protocol::generated::Anchors;
    fn bounds_of(anchors: &Anchors) -> Option<[i64; 4]> {
        anchors.bounds.as_ref().map(|bounds| {
            [
                bounds.x.get(),
                bounds.y.get(),
                bounds.width.get(),
                bounds.height.get(),
            ]
        })
    }
    fn agree<Value: PartialEq>(first: Option<Value>, second: Option<Value>) -> Option<bool> {
        first
            .zip(second)
            .map(|(first_value, second_value)| first_value == second_value)
    }
    fn matching(first: &Anchors, second: &Anchors) -> bool {
        // Section 4 as now ruled: a window number or bounds must agree; a
        // title or a process id can only rule a match out.
        let identifying = [
            agree(
                first
                    .window_number
                    .map(tfii_protocol::bounded::BoundedInteger::get),
                second
                    .window_number
                    .map(tfii_protocol::bounded::BoundedInteger::get),
            ),
            agree(bounds_of(first), bounds_of(second)),
        ];
        let ruling_out = [
            agree(first.window_title.as_ref(), second.window_title.as_ref()),
            agree(
                first
                    .process_id
                    .map(tfii_protocol::bounded::BoundedInteger::get),
                second
                    .process_id
                    .map(tfii_protocol::bounded::BoundedInteger::get),
            ),
        ];
        !ruling_out.contains(&Some(false))
            && !identifying.contains(&Some(false))
            && identifying.contains(&Some(true))
    }
    let anchored: Vec<_> = registry
        .things()
        .filter_map(|thing| {
            thing
                .details
                .anchors
                .as_ref()
                .map(|anchors| (thing, anchors))
        })
        .collect();
    let matches_of = |position: usize| -> Vec<usize> {
        let (thing, anchors) = anchored[position];
        anchored
            .iter()
            .enumerate()
            .filter(|(other_position, (other, other_anchors))| {
                *other_position != position
                    && other.provider != thing.provider
                    && matching(anchors, other_anchors)
            })
            .map(|(other_position, _)| other_position)
            .collect()
    };
    let mut expected = Vec::new();
    for position in 0..anchored.len() {
        let found = matches_of(position);
        if let [other_position] = found[..]
            && position < other_position
            && matches_of(other_position) == [position]
        {
            let first = anchored[position].0;
            let second = anchored[other_position].0;
            let first_children = registry.children_of(&first.id).len();
            let second_children = registry.children_of(&second.id).len();
            if first_children > second_children {
                expected.push((first.id.clone(), second.id.clone()));
            } else if second_children > first_children {
                expected.push((second.id.clone(), first.id.clone()));
            }
        }
    }
    expected
}

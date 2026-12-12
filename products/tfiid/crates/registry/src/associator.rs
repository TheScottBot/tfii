//! The associator (section 4, relationships and association): the one place
//! that decides when two providers' Things are the same real world object.
//! Providers only supply anchors.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

use tfii_protocol::generated::{Anchors, Bounds, ProviderId, ThingId};

/// Two Things from different providers that the associator holds to be one
/// real world object. WD7 collapses `collapsed` into `kept`: `kept` is the
/// richer Thing, the one that contains more Things, such as the browser
/// bridge's window holding its tabs, and `collapsed` is shown only as its
/// context.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Association {
    pub kept: ThingId,
    pub collapsed: ThingId,
}

/// What the associator needs to know of one anchored Thing.
pub(crate) struct AnchoredThing<'registry> {
    pub(crate) id: &'registry ThingId,
    pub(crate) provider_id: &'registry ProviderId,
    pub(crate) anchors: &'registry Anchors,
    pub(crate) child_count: usize,
}

/// Every decision from one pass over the anchored Things.
#[derive(Debug, Default)]
pub(crate) struct AssociationDecisions {
    pub(crate) associations: Vec<Association>,
    /// Things that matched more than one Thing, or whose one match also
    /// matched another.
    pub(crate) ambiguous: BTreeSet<ThingId>,
    /// Unambiguous pairs declined because neither Thing is richer, each with
    /// the smaller id first.
    pub(crate) without_richer_side: BTreeSet<(ThingId, ThingId)>,
}

/// An anchor value that can tell one window from another: a window number or
/// a frame. A process id is not one, because a process owns many windows, and
/// a window title is not one, because titles such as Untitled repeat across
/// applications and a wrong association focuses the wrong window. Both are
/// only ever compared to rule a match out.
#[derive(Debug, PartialEq, Eq, Hash)]
enum IdentifyingAnchor {
    WindowNumber(i64),
    Bounds([i64; 4]),
}

fn bounds_key(bounds: &Bounds) -> [i64; 4] {
    [
        bounds.x.get(),
        bounds.y.get(),
        bounds.width.get(),
        bounds.height.get(),
    ]
}

fn identifying_anchors(anchors: &Anchors) -> Vec<IdentifyingAnchor> {
    let mut identifying = Vec::new();
    if let Some(window_number) = anchors.window_number {
        identifying.push(IdentifyingAnchor::WindowNumber(window_number.get()));
    }
    if let Some(bounds) = &anchors.bounds {
        identifying.push(IdentifyingAnchor::Bounds(bounds_key(bounds)));
    }
    identifying
}

/// Whether two values agree, when both are present.
fn agreement<Value: PartialEq>(first: Option<Value>, second: Option<Value>) -> Option<bool> {
    match (first, second) {
        (Some(first_value), Some(second_value)) => Some(first_value == second_value),
        _ => None,
    }
}

/// Two Things match when every anchor both carry agrees, and at least one of
/// those is identifying (a window number or a frame). A title or a process id
/// that agrees adds nothing on its own; one that disagrees rules the match
/// out. An anchor only one side carries neither helps nor hinders, because
/// providers see different facts: the browser bridge cannot see a native
/// window number.
fn anchors_match(first: &Anchors, second: &Anchors) -> bool {
    let supporting_agreements = [
        agreement(first.process_id, second.process_id),
        agreement(first.window_title.as_ref(), second.window_title.as_ref()),
    ];
    let identifying_agreements = [
        agreement(first.window_number, second.window_number),
        agreement(
            first.bounds.as_ref().map(bounds_key),
            second.bounds.as_ref().map(bounds_key),
        ),
    ];
    !supporting_agreements.contains(&Some(false))
        && !identifying_agreements.contains(&Some(false))
        && identifying_agreements.contains(&Some(true))
}

/// Associates Things only on an unambiguous match: each is the other's one
/// and only match. Anything else stays as separate Things, because a wrong
/// association would focus the wrong window (section 4).
pub(crate) fn associate(anchored: &[AnchoredThing<'_>]) -> AssociationDecisions {
    let mut positions_by_anchor: HashMap<IdentifyingAnchor, Vec<usize>> = HashMap::new();
    for (position, candidate) in anchored.iter().enumerate() {
        for anchor in identifying_anchors(candidate.anchors) {
            positions_by_anchor
                .entry(anchor)
                .or_default()
                .push(position);
        }
    }

    let matches: Vec<BTreeSet<usize>> = anchored
        .iter()
        .enumerate()
        .map(|(position, candidate)| {
            identifying_anchors(candidate.anchors)
                .iter()
                .filter_map(|anchor| positions_by_anchor.get(anchor))
                .flatten()
                .copied()
                .filter(|other_position| {
                    let other = &anchored[*other_position];
                    *other_position != position
                        && other.provider_id != candidate.provider_id
                        && anchors_match(candidate.anchors, other.anchors)
                })
                .collect()
        })
        .collect();

    let mut decisions = AssociationDecisions::default();
    for (position, found) in matches.iter().enumerate() {
        let candidate = &anchored[position];
        let mut found_positions = found.iter();
        match (found_positions.next(), found_positions.next()) {
            (None, _) => {}
            (Some(&other_position), None) if matches[other_position].len() == 1 => {
                // Matching is symmetric, so the pair is seen from both sides;
                // it is decided once, from the side with the lower position.
                if position < other_position {
                    decide_pair(candidate, &anchored[other_position], &mut decisions);
                }
            }
            _ => {
                decisions.ambiguous.insert(candidate.id.clone());
            }
        }
    }
    decisions.associations.sort();
    decisions
}

/// WD7 collapses the generic Thing into the richer one, the one containing
/// more Things. With no richer side there is no direction to collapse in, so
/// both stay, as an ambiguous match would.
fn decide_pair(
    first: &AnchoredThing<'_>,
    second: &AnchoredThing<'_>,
    decisions: &mut AssociationDecisions,
) {
    let (kept, collapsed) = match first.child_count.cmp(&second.child_count) {
        Ordering::Greater => (first, second),
        Ordering::Less => (second, first),
        Ordering::Equal => {
            let pair = if first.id < second.id {
                (first.id.clone(), second.id.clone())
            } else {
                (second.id.clone(), first.id.clone())
            };
            decisions.without_richer_side.insert(pair);
            return;
        }
    };
    decisions.associations.push(Association {
        kept: kept.id.clone(),
        collapsed: collapsed.id.clone(),
    });
}

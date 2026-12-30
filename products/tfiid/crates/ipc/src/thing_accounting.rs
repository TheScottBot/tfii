//! The Things counted against the daemon's bounds: per session and across
//! all sessions, by count and by bytes, kept up to date from what each report
//! touches rather than by walking the registry.
//!
//! The accounts follow the registry's own rules for a session's Things
//! (`tfiid_registry`'s reconciliation module). While a snapshot is in
//! progress, what counts is the set the snapshot will leave, so the Things
//! it replaces are measured as already released, by count and by bytes;
//! they leave the registry when its last part arrives. Otherwise what counts
//! is what the session holds. What is truly held is bounded too, at twice
//! each bound: the replaced set and its replacement, so a snapshot started
//! again and again, never finished, cannot pile up Things. Providers tfii
//! does not own share the totals less what is reserved for the owned ones,
//! and an owned one within the reserve is never refused for what the others
//! hold: a snapshot broken off makes all its session holds count again, so
//! theirs can come to more than their share.
//!
//! Beyond that, more than a bound is only ever held by way of a session that is replacing
//! its Things: from the start of a snapshot over Things it holds until a
//! snapshot completes. Starting again, or breaking off, does not end that, and
//! its session is ended when it lasts too long (`replacement_window`).
//!
//! After each report, the Things the registry refused or evicted are given
//! back; only at a snapshot's completion is the session's set checked
//! against the registry, one lookup per Thing of that session. A Thing the
//! registry will refuse counts until then, in place of any version already
//! held, so one report can take a byte bound past itself by no more than the
//! report's own size and that of one largest Thing.

use std::collections::BTreeMap;

use std::hash::{DefaultHasher, Hash, Hasher};

use tfii_protocol::generated::{LocalId, ThingDetails};
use tfiid_registry::SessionEpoch;

use crate::configuration::DaemonBounds;
use crate::events::RefusalCategory;

/// What admitting a reported Thing decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admission {
    /// Counted; the registry is offered it.
    Counted,
    /// Past the session's count bound: the registry refuses and counts it,
    /// so it takes no place here.
    LeftToRegistry,
    /// Refused by one of the daemon's bounds; the registry never sees it.
    Refused(RefusalCategory),
}

/// One version of a Thing offered to the registry: its counted bytes, and
/// a fingerprint of its details to recognise the version the registry kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Offering {
    pub(crate) bytes: usize,
    pub(crate) fingerprint: u64,
}

/// A fingerprint of a Thing's details, the same for equal details, to tell
/// which offered version the registry kept.
pub(crate) fn details_fingerprint(details: &ThingDetails) -> u64 {
    let mut hasher = DefaultHasher::new();
    serde_json::to_vec(details)
        .unwrap_or_default()
        .hash(&mut hasher);
    hasher.finish()
}

/// Whether a snapshot part follows the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PartOrder {
    InOrder,
    /// The registry refuses the part and abandons the snapshot.
    OutOfOrder,
}

/// Things with the bytes counted for each, and their sum.
#[derive(Debug, Default)]
struct CountedThings {
    bytes_by_local_id: BTreeMap<LocalId, usize>,
    bytes_total: usize,
}

impl CountedThings {
    fn bytes_of(&self, local_id: &LocalId) -> Option<usize> {
        self.bytes_by_local_id.get(local_id).copied()
    }

    fn len(&self) -> usize {
        self.bytes_by_local_id.len()
    }

    fn insert(&mut self, local_id: LocalId, bytes: usize) {
        let earlier = self.bytes_by_local_id.insert(local_id, bytes);
        self.bytes_total = self.bytes_total - earlier.unwrap_or(0) + bytes;
    }

    fn remove(&mut self, local_id: &LocalId) {
        if let Some(bytes) = self.bytes_by_local_id.remove(local_id) {
            self.bytes_total -= bytes;
        }
    }
}

/// A snapshot whose last part has not arrived.
#[derive(Debug)]
struct SnapshotAccount {
    next_part: i64,
    /// The set the snapshot will leave: what its parts and the changes
    /// alongside it have reported, less what those changes removed.
    reported: CountedThings,
}

/// A Thing the current report touched: how it stood before, and each
/// version the report offered the registry, in order.
#[derive(Debug, Default)]
struct TouchedThing {
    held_before: Option<usize>,
    reported_before: bool,
    offerings: Vec<Offering>,
}

/// Things by count and by bytes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Size {
    things: usize,
    bytes: usize,
}

impl Size {
    fn of(things: &CountedThings) -> Self {
        Self {
            things: things.len(),
            bytes: things.bytes_total,
        }
    }

    fn exchange(&mut self, before: Self, after: Self) {
        self.things = self.things - before.things + after.things;
        self.bytes = self.bytes - before.bytes + after.bytes;
    }

    /// The size once a Thing of `earlier` bytes, if any, has become one of
    /// `bytes`.
    fn with(self, earlier: Option<usize>, bytes: usize) -> Self {
        Self {
            things: self.things + usize::from(earlier.is_none()),
            bytes: (self.bytes - earlier.unwrap_or(0)).saturating_add(bytes),
        }
    }
}

/// The sums the bounds across all sessions are checked against.
#[derive(Debug, Default, Clone, Copy)]
struct Totals {
    /// What counts toward the bounds.
    counted: Size,
    /// The part of it from providers tfii does not own.
    counted_not_owned: Size,
    /// What the registry holds, the Things a snapshot is replacing included.
    held: Size,
}

impl Totals {
    /// The part of what counts from providers tfii owns.
    const fn counted_owned(&self) -> Size {
        Size {
            things: self.counted.things - self.counted_not_owned.things,
            bytes: self.counted.bytes - self.counted_not_owned.bytes,
        }
    }

    fn exchange(&mut self, before: Self, after: Self) {
        self.counted.exchange(before.counted, after.counted);
        self.counted_not_owned
            .exchange(before.counted_not_owned, after.counted_not_owned);
        self.held.exchange(before.held, after.held);
    }
}

/// How many times a bound the Things truly held may reach: a set and the one
/// replacing it.
const HELD_WHILE_REPLACING: usize = 2;

/// One session's Things.
#[derive(Debug, Default)]
struct SessionAccount {
    held: CountedThings,
    snapshot: Option<SnapshotAccount>,
    /// Whether a snapshot was begun over Things already held and none has
    /// completed since.
    replacing: bool,
    /// Whether the session's provider is one tfii owns.
    owned: bool,
    /// What the current report touched, settled from what the registry
    /// kept. Bounded by the Things one report carries.
    touched: BTreeMap<LocalId, TouchedThing>,
}

impl SessionAccount {
    /// What counts toward the bounds.
    fn counted(&self) -> &CountedThings {
        self.snapshot
            .as_ref()
            .map_or(&self.held, |snapshot| &snapshot.reported)
    }

    /// What this session adds to the totals.
    fn totals(&self) -> Totals {
        let counted = Size::of(self.counted());
        Totals {
            counted,
            counted_not_owned: if self.owned { Size::default() } else { counted },
            held: Size::of(&self.held),
        }
    }

    fn is_reported(&self, local_id: &LocalId) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.reported.bytes_of(local_id).is_some())
    }

    /// Notes that the report touched a Thing, and the version it offered.
    fn note_touched(&mut self, local_id: &LocalId, offering: Option<Offering>) {
        if !self.touched.contains_key(local_id) {
            let before = TouchedThing {
                held_before: self.held.bytes_of(local_id),
                reported_before: self.is_reported(local_id),
                offerings: Vec::new(),
            };
            self.touched.insert(local_id.clone(), before);
        }
        if let (Some(offering), Some(touched)) = (offering, self.touched.get_mut(local_id)) {
            touched.offerings.push(offering);
        }
    }

    /// Sets a touched Thing's account from what the registry kept: the
    /// version whose fingerprint is `kept`, or nothing.
    fn settle_thing(&mut self, local_id: LocalId, touched: &TouchedThing, kept: Option<u64>) {
        let Some(fingerprint) = kept else {
            self.held.remove(&local_id);
            if let Some(snapshot) = self.snapshot.as_mut() {
                snapshot.reported.remove(&local_id);
            }
            return;
        };
        // The last version offered with the kept details is the one stored;
        // with none, the registry kept the version from before the report.
        let stored = touched
            .offerings
            .iter()
            .rev()
            .find(|offering| offering.fingerprint == fingerprint);
        let bytes = stored
            .map(|offering| offering.bytes)
            .or(touched.held_before)
            .or_else(|| touched.offerings.last().map(|offering| offering.bytes))
            .unwrap_or(0);
        let reported = stored.is_some() || touched.reported_before;
        self.held.insert(local_id.clone(), bytes);
        if let Some(snapshot) = self.snapshot.as_mut() {
            if reported {
                snapshot.reported.insert(local_id, bytes);
            } else {
                snapshot.reported.remove(&local_id);
            }
        }
    }
}

const fn twice(bound: usize) -> usize {
    bound.saturating_mul(HELD_WHILE_REPLACING)
}

/// Every session's account, and the totals across them.
#[derive(Debug, Default)]
pub(crate) struct ThingAccounts {
    sessions: BTreeMap<SessionEpoch, SessionAccount>,
    totals: Totals,
}

impl ThingAccounts {
    pub(crate) fn open(&mut self, session: SessionEpoch, owned: bool) {
        self.sessions.entry(session).or_insert(SessionAccount {
            owned,
            ..SessionAccount::default()
        });
    }

    /// Releases every Thing of a session that ended.
    pub(crate) fn close(&mut self, session: SessionEpoch) {
        if let Some(account) = self.sessions.remove(&session) {
            self.totals.exchange(account.totals(), Totals::default());
        }
    }

    #[cfg(test)]
    pub(crate) const fn things_total(&self) -> usize {
        self.totals.counted.things
    }

    #[cfg(test)]
    pub(crate) const fn bytes_total(&self) -> usize {
        self.totals.counted.bytes
    }

    /// Whether the session holds, or this report has already counted, a
    /// Thing with this local id.
    pub(crate) fn holds(&self, session: SessionEpoch, local_id: &LocalId) -> bool {
        self.sessions
            .get(&session)
            .is_some_and(|account| account.held.bytes_of(local_id).is_some())
    }

    /// Whether the session is replacing its Things, and so may be the reason
    /// more than a bound is held.
    pub(crate) fn is_replacing(&self, session: SessionEpoch) -> bool {
        self.sessions
            .get(&session)
            .is_some_and(|account| account.replacing)
    }

    /// Changes a session's account, keeping the totals in step.
    fn change<Outcome>(
        &mut self,
        session: SessionEpoch,
        change: impl FnOnce(&mut SessionAccount) -> Outcome,
    ) -> Option<Outcome> {
        let account = self.sessions.get_mut(&session)?;
        let before = account.totals();
        let outcome = change(account);
        self.totals.exchange(before, account.totals());
        Some(outcome)
    }

    /// Starts following one report: a snapshot part or a batch of changes.
    pub(crate) fn begin_report(&mut self, session: SessionEpoch) {
        if let Some(account) = self.sessions.get_mut(&session) {
            account.touched.clear();
        }
    }

    /// Follows the registry's rules on parts: part 0 starts a snapshot,
    /// abandoning one in progress, and any other part must be the next.
    pub(crate) fn begin_snapshot_part(&mut self, session: SessionEpoch, part: i64) -> PartOrder {
        self.change(session, |account| {
            if part == 0 {
                account.replacing |= account.held.len() > 0;
                account.snapshot = Some(SnapshotAccount {
                    next_part: 1,
                    reported: CountedThings::default(),
                });
                return PartOrder::InOrder;
            }
            match account.snapshot.as_mut() {
                Some(snapshot) if snapshot.next_part == part => {
                    snapshot.next_part += 1;
                    PartOrder::InOrder
                }
                _ => {
                    account.snapshot = None;
                    PartOrder::OutOfOrder
                }
            }
        })
        .unwrap_or(PartOrder::OutOfOrder)
    }

    /// Admits a reported Thing of `bytes` under the session's bounds and
    /// those across all sessions, counting it if it fits.
    pub(crate) fn admit(
        &mut self,
        session: SessionEpoch,
        local_id: &LocalId,
        offering: Offering,
        bounds: &DaemonBounds,
    ) -> Admission {
        let bytes = offering.bytes;
        let totals = self.totals;
        let Some(account) = self.sessions.get_mut(&session) else {
            return Admission::LeftToRegistry;
        };
        let counted = account.counted();
        let earlier = counted.bytes_of(local_id);
        if earlier.is_none() && counted.len() >= bounds.maximum_things_per_session {
            // Offered all the same: a removal later in the report can make
            // room, and settling finds whether the registry kept it.
            account.note_touched(local_id, Some(offering));
            return Admission::LeftToRegistry;
        }
        let held_earlier = account.held.bytes_of(local_id);
        let session_counted = Size::of(counted).with(earlier, bytes);
        let session_held = Size::of(&account.held).with(held_earlier, bytes);
        if session_counted.bytes > bounds.session_thing_bytes
            || session_held.bytes > twice(bounds.session_thing_bytes)
        {
            return Admission::Refused(RefusalCategory::SessionByteBudgetReached);
        }
        // What is reserved for owned providers is theirs whatever the others
        // hold.
        let within_reserve = account.owned && {
            let owned_counted = totals.counted_owned().with(earlier, bytes);
            owned_counted.things <= bounds.reserved_owned_things
                && owned_counted.bytes <= bounds.reserved_owned_thing_bytes
                && session_held.things <= twice(bounds.reserved_owned_things)
                && session_held.bytes <= twice(bounds.reserved_owned_thing_bytes)
        };
        // An owned provider's Things answer to the whole of each total, any
        // other's to what is not held for the owned ones.
        let (shared, things_open, bytes_open) = if account.owned {
            (
                totals.counted,
                bounds.maximum_things_total,
                bounds.maximum_thing_bytes_total,
            )
        } else {
            (
                totals.counted_not_owned,
                bounds.maximum_things_total - bounds.reserved_owned_things,
                bounds.maximum_thing_bytes_total - bounds.reserved_owned_thing_bytes,
            )
        };
        let all_counted = totals.counted.with(earlier, bytes);
        let shared_counted = shared.with(earlier, bytes);
        let all_held = totals.held.with(held_earlier, bytes);
        let past_things = earlier.is_none()
            && (shared_counted.things > things_open
                || all_counted.things > bounds.maximum_things_total)
            || held_earlier.is_none() && all_held.things > twice(bounds.maximum_things_total);
        if past_things && !within_reserve {
            return Admission::Refused(RefusalCategory::TotalThingBoundReached);
        }
        let past_bytes = shared_counted.bytes > bytes_open
            || all_counted.bytes > bounds.maximum_thing_bytes_total
            || all_held.bytes > twice(bounds.maximum_thing_bytes_total);
        if past_bytes && !within_reserve {
            return Admission::Refused(RefusalCategory::TotalThingBytesReached);
        }
        self.change(session, |account| {
            account.note_touched(local_id, Some(offering));
            account.held.insert(local_id.clone(), bytes);
            if let Some(snapshot) = account.snapshot.as_mut() {
                snapshot.reported.insert(local_id.clone(), bytes);
            }
        });
        Admission::Counted
    }

    /// Follows a removal the session reported.
    pub(crate) fn remove(&mut self, session: SessionEpoch, local_id: &LocalId) {
        self.change(session, |account| {
            account.note_touched(local_id, None);
            account.held.remove(local_id);
            if let Some(snapshot) = account.snapshot.as_mut() {
                snapshot.reported.remove(local_id);
            }
        });
    }

    /// Settles a report once the registry has applied it. Each Thing the
    /// report touched, and each the registry named in a refusal or an
    /// eviction, is counted from what `kept` says the registry now holds
    /// for it: the fingerprint of the version kept, or nothing. When the
    /// report completed a snapshot, the session holds exactly the
    /// snapshot's set, each checked with `kept`.
    pub(crate) fn settle_report(
        &mut self,
        session: SessionEpoch,
        named: impl Iterator<Item = LocalId>,
        kept: impl Fn(&LocalId) -> Option<u64>,
        completed_snapshot: bool,
    ) {
        self.change(session, |account| {
            for local_id in named {
                account.note_touched(&local_id, None);
            }
            for (local_id, touched) in std::mem::take(&mut account.touched) {
                let kept_version = kept(&local_id);
                account.settle_thing(local_id, &touched, kept_version);
            }
            if completed_snapshot && let Some(snapshot) = account.snapshot.take() {
                let mut held = snapshot.reported;
                let gone: Vec<LocalId> = held
                    .bytes_by_local_id
                    .keys()
                    .filter(|local_id| kept(local_id).is_none())
                    .cloned()
                    .collect();
                for local_id in &gone {
                    held.remove(local_id);
                }
                account.held = held;
                account.replacing = false;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use tfii_protocol::generated::LocalId;
    use tfiid_registry::SessionEpoch;

    use super::{Admission, Offering, PartOrder, ThingAccounts};
    use crate::configuration::DaemonBounds;
    use crate::events::RefusalCategory;

    fn local(text: &str) -> LocalId {
        LocalId::try_from(text).expect("short")
    }

    fn epoch(value: i64) -> SessionEpoch {
        SessionEpoch::new(value).expect("positive")
    }

    fn bounds(per_session: usize, total: usize, session_bytes: usize) -> DaemonBounds {
        DaemonBounds {
            maximum_things_per_session: per_session,
            maximum_things_total: total,
            session_thing_bytes: session_bytes,
            reserved_owned_things: 0,
            reserved_owned_thing_bytes: 0,
            ..DaemonBounds::PROPOSED
        }
    }

    const fn offer(bytes: usize, fingerprint: u64) -> Offering {
        Offering { bytes, fingerprint }
    }

    /// What a registry keeps: the fingerprint of each kept Thing's version.
    fn kept(versions: &[(&str, u64)]) -> impl Fn(&LocalId) -> Option<u64> {
        let versions: BTreeMap<String, u64> = versions
            .iter()
            .map(|(name, fingerprint)| ((*name).to_owned(), *fingerprint))
            .collect();
        move |local_id| versions.get(local_id.as_str()).copied()
    }

    /// A session holding `names`, each of 10 bytes and fingerprint 0.
    fn holding(
        accounts: &mut ThingAccounts,
        session: SessionEpoch,
        names: &[&str],
        limits: &DaemonBounds,
    ) {
        accounts.open(session, false);
        accounts.begin_report(session);
        for name in names {
            assert_eq!(
                accounts.admit(session, &local(name), offer(10, 0), limits),
                Admission::Counted
            );
        }
        accounts.settle_report(session, std::iter::empty(), |_| Some(0), false);
    }

    /// A session holding `names`, whose fresh snapshot has begun.
    fn snapshot_begun_over(names: &[&str], limits: &DaemonBounds) -> (ThingAccounts, SessionEpoch) {
        let mut accounts = ThingAccounts::default();
        let firefox = epoch(1);
        holding(&mut accounts, firefox, names, limits);
        accounts.begin_report(firefox);
        assert_eq!(accounts.begin_snapshot_part(firefox, 0), PartOrder::InOrder);
        (accounts, firefox)
    }

    #[test]
    fn a_snapshot_is_measured_as_if_the_things_it_replaces_were_released() {
        let limits = bounds(10, 4, 1_000);
        let (mut accounts, firefox) = snapshot_begun_over(&["a", "b", "c"], &limits);
        for name in ["d", "e", "f"] {
            assert_eq!(
                accounts.admit(firefox, &local(name), offer(10, 0), &limits),
                Admission::Counted
            );
        }
        accounts.settle_report(
            firefox,
            std::iter::empty(),
            kept(&[("d", 0), ("e", 0), ("f", 0)]),
            true,
        );
        assert_eq!(accounts.things_total(), 3);
        assert_eq!(accounts.bytes_total(), 30);
        assert!(!accounts.holds(firefox, &local("a")));
        assert!(accounts.holds(firefox, &local("f")));
    }

    #[test]
    fn a_snapshot_at_the_session_count_bound_still_answers_to_the_byte_budget() {
        let limits = bounds(2, 100, 25);
        let (mut accounts, firefox) = snapshot_begun_over(&["a", "b"], &limits);
        assert_eq!(
            accounts.admit(firefox, &local("d"), offer(20, 0), &limits),
            Admission::Counted
        );
        assert_eq!(
            accounts.admit(firefox, &local("e"), offer(20, 0), &limits),
            Admission::Refused(RefusalCategory::SessionByteBudgetReached)
        );
    }

    /// Starts a snapshot of `count` new Things of 10 bytes, never finished,
    /// and returns how many were counted.
    fn unfinished_snapshot(
        accounts: &mut ThingAccounts,
        round: usize,
        count: usize,
        limits: &DaemonBounds,
    ) -> usize {
        let firefox = epoch(1);
        accounts.begin_report(firefox);
        assert_eq!(accounts.begin_snapshot_part(firefox, 0), PartOrder::InOrder);
        let counted = (0..count)
            .filter(|index| {
                let name = local(&format!("{round}-{index}"));
                accounts.admit(firefox, &name, offer(10, 0), limits) == Admission::Counted
            })
            .count();
        // The registry keeps what it was offered.
        accounts.settle_report(
            firefox,
            std::iter::empty(),
            |name| name.as_str().contains('-').then_some(0),
            false,
        );
        counted
    }

    #[test]
    fn snapshots_never_finished_hold_at_most_twice_each_bound() {
        for limits in [
            // By the session's bytes, the bytes of all, and the count of all.
            bounds(100, 100, 30),
            DaemonBounds {
                maximum_thing_bytes_total: 30,
                ..bounds(100, 100, 1_000)
            },
            bounds(100, 3, 1_000),
        ] {
            let mut accounts = ThingAccounts::default();
            accounts.open(epoch(1), false);
            let counted: Vec<usize> = (0..4)
                .map(|round| unfinished_snapshot(&mut accounts, round, 3, &limits))
                .collect();
            assert_eq!(counted, [3, 3, 0, 0], "{limits:?}");
        }
    }

    #[test]
    fn what_is_held_for_owned_providers_is_refused_to_others_and_open_to_them() {
        for limits in [
            DaemonBounds {
                reserved_owned_things: 1,
                ..bounds(10, 3, 1_000)
            },
            DaemonBounds {
                maximum_thing_bytes_total: 30,
                reserved_owned_thing_bytes: 10,
                ..bounds(10, 100, 1_000)
            },
        ] {
            let mut accounts = ThingAccounts::default();
            let (browser, windows) = (epoch(1), epoch(2));
            holding(&mut accounts, browser, &["a", "b"], &limits);
            accounts.open(windows, true);
            let mut admitted = |session, name: &str| {
                accounts.admit(session, &local(name), offer(10, 0), &limits) == Admission::Counted
            };
            assert!(!admitted(browser, "c"), "{limits:?}");
            assert!(admitted(browser, "a"), "one already held is kept");
            assert!(admitted(windows, "w1"), "{limits:?}");
            assert!(!admitted(windows, "w2"), "past the whole total");
        }
    }

    /// Browsers past their share: one whose broken off snapshot makes all it
    /// holds count again, or, with `restarted`, one that holds as much while
    /// counting nothing, beside another that fills what may be held.
    fn browsers_past_their_share(restarted: bool, limits: &DaemonBounds) -> ThingAccounts {
        let (mut accounts, firefox) = snapshot_begun_over(&["a", "b", "c"], limits);
        for name in ["d", "e", "f"] {
            assert_eq!(
                accounts.admit(firefox, &local(name), offer(10, 0), limits),
                Admission::Counted
            );
        }
        accounts.settle_report(firefox, std::iter::empty(), |_| Some(0), false);
        accounts.begin_report(firefox);
        accounts.begin_snapshot_part(firefox, if restarted { 0 } else { 9 });
        if restarted {
            holding(&mut accounts, epoch(2), &["g", "h"], limits);
        }
        accounts
    }

    #[test]
    fn what_is_reserved_is_open_to_owned_providers_whatever_the_others_hold() {
        for restarted in [false, true] {
            for limits in [
                DaemonBounds {
                    reserved_owned_things: 1,
                    reserved_owned_thing_bytes: 1_000,
                    ..bounds(10, 4, 1_000)
                },
                DaemonBounds {
                    maximum_thing_bytes_total: 40,
                    reserved_owned_thing_bytes: 10,
                    reserved_owned_things: 5,
                    ..bounds(10, 100, 1_000)
                },
            ] {
                let mut accounts = browsers_past_their_share(restarted, &limits);
                let windows = epoch(3);
                accounts.open(windows, true);
                let mut admitted = |name: &str| {
                    accounts.admit(windows, &local(name), offer(10, 0), &limits)
                        == Admission::Counted
                };
                assert!(admitted("w1"), "restarted {restarted}, {limits:?}");
                assert!(!admitted("w2"), "past what is reserved: {limits:?}");
            }
        }
    }

    #[test]
    fn a_thing_past_the_sessions_count_bound_is_left_to_the_registry_and_takes_no_place() {
        let limits = bounds(2, 3, 1_000);
        let mut accounts = ThingAccounts::default();
        holding(&mut accounts, epoch(1), &["a", "b"], &limits);
        accounts.begin_report(epoch(1));
        assert_eq!(
            accounts.admit(epoch(1), &local("c"), offer(10, 0), &limits),
            Admission::LeftToRegistry
        );
        assert_eq!(accounts.things_total(), 2);
    }

    /// A session holding `a`, with a report begun, under roomy bounds.
    fn report_begun_holding_a() -> (ThingAccounts, SessionEpoch, DaemonBounds) {
        let limits = bounds(10, 10, 1_000);
        let mut accounts = ThingAccounts::default();
        let firefox = epoch(1);
        holding(&mut accounts, firefox, &["a"], &limits);
        accounts.begin_report(firefox);
        (accounts, firefox, limits)
    }

    #[test]
    fn a_thing_the_registry_refused_gives_its_place_back_and_a_held_one_its_old_bytes() {
        let (mut accounts, firefox, limits) = report_begun_holding_a();
        accounts.admit(firefox, &local("a"), offer(50, 9), &limits);
        accounts.admit(firefox, &local("x"), offer(10, 9), &limits);
        accounts.settle_report(firefox, std::iter::empty(), kept(&[("a", 0)]), false);
        assert_eq!(accounts.things_total(), 1);
        assert_eq!(accounts.bytes_total(), 10);
    }

    #[test]
    fn a_thing_kept_and_then_refused_in_one_report_is_counted_as_the_version_kept() {
        let (mut accounts, firefox, limits) = report_begun_holding_a();
        accounts.admit(firefox, &local("e"), offer(10, 1), &limits);
        accounts.admit(firefox, &local("e"), offer(30, 2), &limits);
        accounts.settle_report(
            firefox,
            std::iter::empty(),
            kept(&[("a", 0), ("e", 1)]),
            false,
        );
        assert_eq!(accounts.things_total(), 2);
        assert_eq!(accounts.bytes_total(), 20);
    }

    #[test]
    fn a_thing_refused_at_the_bound_and_then_taken_after_a_removal_is_counted() {
        let limits = bounds(2, 3, 1_000);
        let mut accounts = ThingAccounts::default();
        let firefox = epoch(1);
        holding(&mut accounts, firefox, &["a", "b"], &limits);
        accounts.begin_report(firefox);
        assert_eq!(
            accounts.admit(firefox, &local("c"), offer(10, 5), &limits),
            Admission::LeftToRegistry
        );
        accounts.remove(firefox, &local("a"));
        assert_eq!(
            accounts.admit(firefox, &local("c"), offer(10, 5), &limits),
            Admission::Counted
        );
        accounts.settle_report(
            firefox,
            [local("c")].into_iter(),
            kept(&[("b", 0), ("c", 5)]),
            false,
        );
        assert_eq!(accounts.things_total(), 2);
        assert!(accounts.holds(firefox, &local("c")));
        assert!(!accounts.holds(firefox, &local("a")));
    }

    #[test]
    fn an_evicted_thing_and_a_part_out_of_order_are_followed() {
        let limits = bounds(10, 10, 1_000);
        let (mut accounts, firefox) = snapshot_begun_over(&["a", "b"], &limits);
        accounts.admit(firefox, &local("c"), offer(10, 0), &limits);
        accounts.settle_report(
            firefox,
            [local("a")].into_iter(),
            kept(&[("b", 0), ("c", 0)]),
            false,
        );
        assert_eq!(accounts.things_total(), 1, "the snapshot's set counts");
        accounts.begin_report(firefox);
        assert_eq!(
            accounts.begin_snapshot_part(firefox, 5),
            PartOrder::OutOfOrder
        );
        // Abandoned: what is held counts again, without the evicted Thing.
        assert_eq!(accounts.things_total(), 2);
        assert!(!accounts.holds(firefox, &local("a")));
    }

    #[test]
    fn a_removal_and_a_session_end_give_places_back() {
        let limits = bounds(10, 10, 1_000);
        let mut accounts = ThingAccounts::default();
        holding(&mut accounts, epoch(1), &["a", "b"], &limits);
        holding(&mut accounts, epoch(2), &["c"], &limits);
        accounts.begin_report(epoch(1));
        accounts.remove(epoch(1), &local("a"));
        assert_eq!(accounts.things_total(), 2);
        accounts.close(epoch(1));
        assert_eq!(accounts.things_total(), 1);
        assert_eq!(accounts.bytes_total(), 10);
    }
}

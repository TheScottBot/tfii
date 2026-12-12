//! A property probe of the daemon's incremental Thing accounting (test-T5):
//! random interleavings of snapshots (in order, out of order, abandoned and
//! cut short by a session end), changes, removals, evictions at the session
//! bound, registry refusals and session ends, across three sessions. After
//! every step with no snapshot in progress, the daemon's totals must equal a
//! recount of what the registry holds. The accounts are private, so they are
//! read through their effect: exactly the free places, or the free bytes,
//! are given to probe sessions, and one more Thing is refused.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;

use common::{BROWSER_LIKE, OWNED_MULTIPLE, OWNED_SINGLE, raw_provider_hello, start_daemon_with};
use serde_json::{Value, json};
use tfii_protocol::generated::{ListLimit, ProvidedThing};
use tfii_provider_contract::fixtures::{
    FIXTURE_KIND, UNDECLARED_KIND, provided_thing, provided_thing_of_kind,
};
use tfii_provider_contract::raw_peer::RawPeer;
use tfiid_ipc::configuration::DaemonBounds;
use tfiid_ipc::events::RefusalCategory;

/// Things one session may hold: small, so snapshots evict at the bound.
const PER_SESSION: usize = 4;
/// Random sessions, all of the browser like provider.
const RANDOM_SESSIONS: usize = 3;
/// Local ids the random sessions draw from: three times what a session may
/// hold, so an abandoned snapshot can leave the registry past the bound and
/// the next snapshot evicts.
const LOCAL_IDS: [&str; 12] = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
/// Probe sessions: one per enabled provider id other than the random ones'
/// provider would allow only two, so the multiple instance provider gives
/// two and the single instance one a third.
const PROBE_SESSIONS: [(&str, &str); 3] = [
    (OWNED_SINGLE, "Probe single"),
    (OWNED_MULTIPLE, "Probe one"),
    (OWNED_MULTIPLE, "Probe two"),
];
/// Seeds and steps by default; `TFII_DRIFT_SEEDS` and `TFII_DRIFT_STEPS`
/// widen a run by hand.
const SEEDS: u64 = 8;
const STEPS: usize = 40;

fn from_environment<Number: std::str::FromStr>(name: &str, default: Number) -> Number {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(default)
}

/// A small deterministic generator, so a failing seed can be drift again.
struct Xorshift(u64);

impl Xorshift {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(bound).expect("small")).expect("small")
    }

    fn chance(&mut self, in_hundred: usize) -> bool {
        self.below(100) < in_hundred
    }
}

/// What the property measures: the count of Things, or their bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    Count,
    Bytes,
}

const COUNT_TOTAL: usize = 9;
const BYTES_TOTAL: usize = 2_600;

fn bounds_for(measure: Measure) -> DaemonBounds {
    let wide = 1_000_000;
    DaemonBounds {
        maximum_sessions_per_provider: 3,
        maximum_things_per_session: PER_SESSION,
        maximum_things_total: if measure == Measure::Count {
            COUNT_TOTAL
        } else {
            wide
        },
        maximum_thing_bytes_total: if measure == Measure::Bytes {
            BYTES_TOTAL
        } else {
            wide
        },
        session_thing_bytes: wide,
        ..common::test_bounds()
    }
}

fn encoded_size(thing: &ProvidedThing) -> usize {
    serde_json::to_vec(thing).expect("encodes").len()
}

/// A raw provider session, and the next snapshot part it will send when a
/// snapshot is in progress.
struct RawSession {
    peer: RawPeer,
    next_part: Option<i64>,
}

/// Everything a drift knows: the sessions, the size of every Thing version
/// sent (titles are unique, so the registry's listing maps to sizes), and a
/// request id counter for the barrier.
struct DriftRun {
    test: common::TestDaemon,
    measure: Measure,
    sessions: Vec<Option<RawSession>>,
    size_of_title: BTreeMap<String, usize>,
    versions: usize,
    request_ids: i64,
    generator: Xorshift,
    trail: Vec<String>,
}

fn fixture_kind_hello(provider: &str, label: &str) -> Value {
    let mut hello = raw_provider_hello(provider, label);
    hello["params"]["kinds"] = json!([{"kind": FIXTURE_KIND, "continuity": "session"}]);
    hello
}

impl DriftRun {
    async fn open_raw(&mut self, provider: &str, label: &str) -> RawPeer {
        let mut peer = self.test.raw_peer().await;
        peer.send_json(&fixture_kind_hello(provider, label))
            .await
            .expect("sent");
        let welcome = peer.expect_message().await;
        assert_eq!(welcome["result"]["method"], "hello", "{welcome}");
        peer
    }

    /// Waits until the daemon has applied everything this peer sent: a
    /// request after the reports is answered only once they are handled.
    async fn barrier(&mut self, peer: &mut RawPeer) {
        self.request_ids += 1;
        let request_id = self.request_ids + 1_000;
        peer.send_json(
            &json!({"jsonrpc":"2.0","id":request_id,"method":"things.list",
            "params":{"limit":1}}),
        )
        .await
        .expect("sent");
        let answer = peer.expect_message().await;
        assert_eq!(answer["id"], request_id, "{answer}");
    }

    fn new_thing(&mut self, prefix: &str, local: &str, declared: bool) -> ProvidedThing {
        self.versions += 1;
        let title_length = 1 + self.generator.below(60);
        // A random session's Thing sometimes names a parent, itself
        // included, which the registry links, awaits or refuses as a cycle;
        // the title names the parent, so the listing still maps to bytes.
        let parent = (prefix.starts_with('r') && self.generator.chance(25))
            .then(|| LOCAL_IDS[self.generator.below(LOCAL_IDS.len())]);
        let title = format!(
            "{prefix}-{local}-{}-p{}-{}",
            self.versions,
            parent.unwrap_or("none"),
            "t".repeat(title_length)
        );
        let mut thing = if declared {
            provided_thing(local, &title)
        } else {
            provided_thing_of_kind(local, &title, UNDECLARED_KIND)
        };
        thing.parent_local_id = parent.map(tfii_provider_contract::fixtures::local_id);
        self.size_of_title.insert(title, encoded_size(&thing));
        thing
    }

    fn random_things(&mut self, session: usize, most: usize) -> Vec<ProvidedThing> {
        let count = self.generator.below(most + 1);
        (0..count)
            .map(|_| {
                let local = LOCAL_IDS[self.generator.below(LOCAL_IDS.len())];
                let declared = !self.generator.chance(10);
                self.new_thing(&format!("r{session}"), local, declared)
            })
            .collect()
    }

    async fn session(&mut self, index: usize) -> &mut RawSession {
        if self.sessions[index].is_none() {
            let peer = self
                .open_raw(BROWSER_LIKE, &format!("Random {index}"))
                .await;
            self.sessions[index] = Some(RawSession {
                peer,
                next_part: None,
            });
        }
        self.sessions[index].as_mut().expect("opened")
    }

    async fn send_part(&mut self, index: usize, part: i64, last: bool) {
        let things = self.random_things(index, 4);
        self.trail.push(format!(
            "session {index} part {part} last {last} things {:?}",
            things
                .iter()
                .map(|thing| thing.local_id.as_str().to_owned())
                .collect::<Vec<_>>()
        ));
        let message = json!({"jsonrpc":"2.0","method":"provider.snapshot",
            "params":{"part":part,"last":last,"things":things}});
        let session = self.session(index).await;
        session.peer.send_json(&message).await.expect("sent");
    }

    async fn send_changes(&mut self, index: usize) {
        let mut changes = Vec::new();
        for _ in 0..=self.generator.below(4) {
            let local = LOCAL_IDS[self.generator.below(LOCAL_IDS.len())];
            let change = match self.generator.below(3) {
                0 => json!({"change":"removed","local_id":local}),
                which => {
                    let declared = !self.generator.chance(10);
                    let thing = self.new_thing(&format!("r{index}"), local, declared);
                    let name = if which == 1 { "added" } else { "changed" };
                    json!({"change":name,"thing":thing})
                }
            };
            changes.push(change);
        }
        self.trail
            .push(format!("session {index} changes {changes:?}"));
        let message =
            json!({"jsonrpc":"2.0","method":"provider.changes","params":{"changes":changes}});
        let session = self.session(index).await;
        session.peer.send_json(&message).await.expect("sent");
    }

    /// One random step on one random session.
    async fn step(&mut self) {
        let index = self.generator.below(RANDOM_SESSIONS);
        let next_part = match &self.sessions[index] {
            Some(session) => session.next_part,
            None => None,
        };
        match self.generator.below(10) {
            0..=2 => {
                // A snapshot part: the next one if a snapshot is open, or a
                // fresh part 0, which abandons any open snapshot.
                let fresh = next_part.is_none() || self.generator.chance(20);
                let part = if fresh { 0 } else { next_part.unwrap_or(0) };
                let last = self.generator.chance(60);
                self.send_part(index, part, last).await;
                self.session(index).await.next_part = (!last).then_some(part + 1);
            }
            3 => {
                // A part out of order: the registry abandons the snapshot.
                let part = next_part.map_or(3, |next| next + 2);
                let last = self.generator.chance(50);
                self.send_part(index, part, last).await;
                self.session(index).await.next_part = None;
            }
            4..=7 => self.send_changes(index).await,
            _ => {
                // The session ends, perhaps in the middle of a snapshot.
                self.trail.push(format!("session {index} ends"));
                if let Some(session) = self.sessions[index].take() {
                    drop(session);
                    let expected = self.sessions.iter().filter(|open| open.is_some()).count();
                    self.test
                        .wait_for(|daemon| {
                            daemon
                                .live_sessions()
                                .iter()
                                .filter(|live| live.provider_id.as_str() == BROWSER_LIKE)
                                .count()
                                == expected
                        })
                        .await;
                }
                return;
            }
        }
        let mut peer_session = self.sessions[index].take().expect("open");
        self.barrier(&mut peer_session.peer).await;
        self.sessions[index] = Some(peer_session);
    }

    fn snapshot_open(&self) -> bool {
        self.sessions
            .iter()
            .flatten()
            .any(|session| session.next_part.is_some())
    }

    /// What the registry holds of the random sessions, by count and bytes.
    async fn recount(&self) -> (usize, usize) {
        let mut consumer = self.test.consumer().await;
        let (things, _) = consumer
            .list(ListLimit::new_const(1000), None)
            .await
            .expect("listed");
        let sizes: Vec<usize> = things
            .iter()
            .map(|thing| {
                *self
                    .size_of_title
                    .get(thing.details.title.as_str())
                    .expect("a title this drift sent")
            })
            .collect();
        (sizes.len(), sizes.iter().sum())
    }

    /// The Things to offer the probes: exactly what should fit, then one
    /// that should not.
    fn probe_things(&mut self, free_count: usize, free_bytes: usize) -> Vec<ProvidedThing> {
        let probe_local = |index: usize| format!("p{index}");
        match self.measure {
            Measure::Count => (0..=free_count)
                .map(|index| self.new_thing("probe", &probe_local(index), true))
                .collect(),
            Measure::Bytes => {
                // Sizes grow one byte per title character, from the size of
                // a one character title.
                let smallest = encoded_size(&provided_thing("p0", "probe-x"));
                let largest = smallest + 1_000;
                let mut fill = Vec::new();
                let mut left = free_bytes;
                while left >= smallest {
                    let size = if left - smallest < smallest {
                        left.min(largest)
                    } else {
                        (left - smallest).min(largest)
                    };
                    fill.push(size);
                    left -= size;
                }
                fill.push(smallest);
                fill.iter()
                    .enumerate()
                    .map(|(index, size)| {
                        let title = format!("probe-{}", "x".repeat(size - smallest + 1));
                        let thing = provided_thing(&probe_local(index), &title);
                        assert_eq!(encoded_size(&thing), *size);
                        self.size_of_title.insert(title, *size);
                        thing
                    })
                    .collect()
            }
        }
    }

    /// Checks the accounts against the registry: the probes get exactly
    /// the free places or bytes, and the one Thing more is refused.
    async fn check(&mut self, seed: u64, step: usize) {
        let (count, bytes) = self.recount().await;
        let category = match self.measure {
            Measure::Count => RefusalCategory::TotalThingBoundReached,
            Measure::Bytes => RefusalCategory::TotalThingBytesReached,
        };
        let refused_before = self.test.daemon.counters().refusals(category);
        let things = self.probe_things(
            COUNT_TOTAL.saturating_sub(count),
            BYTES_TOTAL.saturating_sub(bytes),
        );
        let offered = things.len();
        assert!(
            offered <= PER_SESSION * PROBE_SESSIONS.len(),
            "too many probes"
        );
        let mut probes = Vec::new();
        for (chunk, (provider, label)) in things.chunks(PER_SESSION).zip(PROBE_SESSIONS) {
            let mut peer = self.open_raw(provider, label).await;
            peer.send_json(&json!({"jsonrpc":"2.0","method":"provider.snapshot",
                "params":{"part":0,"last":true,"things":chunk}}))
                .await
                .expect("sent");
            self.barrier(&mut peer).await;
            probes.push(peer);
        }
        let (after_count, _) = self.recount().await;
        let refused = self.test.daemon.counters().refusals(category) - refused_before;
        assert!(
            after_count - count == offered - 1 && refused == 1,
            "seed {seed} step {step}: the registry holds {count} Things of {bytes} bytes, \
             yet of {offered} probe Things {} were taken and {refused} refused; steps:\n{}",
            after_count - count,
            self.trail.join("\n")
        );
        let random_open = self.sessions.iter().filter(|open| open.is_some()).count();
        drop(probes);
        self.test
            .wait_for(|daemon| daemon.live_sessions().len() == random_open)
            .await;
    }
}

async fn run_seed(measure: Measure, seed: u64) {
    let mut drift = DriftRun {
        test: start_daemon_with(bounds_for(measure), None),
        measure,
        sessions: (0..RANDOM_SESSIONS).map(|_| None).collect(),
        size_of_title: BTreeMap::new(),
        versions: 0,
        request_ids: 0,
        generator: Xorshift(0x9E37_79B9_7F4A_7C15 ^ (seed + 1).wrapping_mul(0x2545_F491)),
        trail: Vec::new(),
    };
    let steps = from_environment("TFII_DRIFT_STEPS", STEPS);
    for step in 0..steps {
        drift.step().await;
        if !drift.snapshot_open() {
            drift.check(seed, step).await;
        }
    }
    // Close any snapshot still open, so the drift ends with a check.
    for index in 0..RANDOM_SESSIONS {
        if let Some(next) = drift.sessions[index]
            .as_ref()
            .and_then(|session| session.next_part)
        {
            drift.send_part(index, next, true).await;
            let mut session = drift.sessions[index].take().expect("open");
            session.next_part = None;
            drift.barrier(&mut session.peer).await;
            drift.sessions[index] = Some(session);
        }
    }
    drift.check(seed, steps).await;
}

#[tokio::test]
async fn the_thing_count_accounts_never_drift_from_the_registry() {
    for seed in 0..from_environment("TFII_DRIFT_SEEDS", SEEDS) {
        run_seed(Measure::Count, seed).await;
    }
}

#[tokio::test]
async fn the_thing_byte_accounts_never_drift_from_the_registry() {
    for seed in 0..from_environment("TFII_DRIFT_SEEDS", SEEDS) {
        run_seed(Measure::Bytes, seed).await;
    }
}

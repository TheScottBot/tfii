//! The provider contract suite (section 5): correct provider behaviour, as the
//! daemon sees it. A provider under test is started against a daemon double
//! in two scenarios, one where its hello is welcomed and one where it is
//! refused, and each check judges what the double recorded.
//!
//! Every check has been seen to fail on a provider double that plants the
//! breach it describes (datum 0.4); see `tests/suite_catches_planted_breaches.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::Path;
use std::pin::{Pin, pin};
use std::time::Duration;

use tfii_client::DaemonEndpoint;
use tfii_client::contract_values::FOCUS_TIMEOUT;
use tfii_protocol::codec::ProtocolMessage;
use tfii_protocol::generated::{
    FocusOutcome, HelloParams, Kind, LocalId, Notification, PROTOCOL_VERSION, ProvidedThing,
    ProviderChange, RefusalReason, Request, Response, ResultBody,
};
use tokio::sync::Notify;

use crate::daemon_double::{DaemonDouble, DoubleRecord, HelloAnswer, ObservedLine};
use crate::fixtures::local_id;
use crate::waits::{BACKSTOP, HeldTime, within_backstop};

/// How long the suite waits, on tokio's clock, for a snapshot or for a
/// connection to end before it calls that missing. The contract sets no time
/// for either, so this only ends the wait for a provider that breaches it.
pub const MISSING_AFTER: Duration = BACKSTOP;

/// The local id the suite asks to focus, which no provider reported.
pub const UNKNOWN_LOCAL_ID: &str = "contract-suite-never-reported";

/// A provider the suite can start. Implemented by each provider product for
/// its own executable or library, and by the provider double.
pub trait ProviderUnderTest: Send + Sync {
    /// Starts the provider connected to `endpoint`. The returned future runs
    /// it, and ends when its connection does.
    fn start(&self, endpoint: DaemonEndpoint) -> Pin<Box<dyn Future<Output = ()> + Send>>;
}

/// One check's verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckVerdict {
    Passed,
    /// The check cannot apply to this provider, with why.
    NotApplicable(&'static str),
    Breached(String),
}

/// A check and its verdict.
#[derive(Debug, Clone)]
pub struct CheckResult {
    pub check: &'static str,
    pub verdict: CheckVerdict,
}

/// Every check's verdict.
#[derive(Debug, Clone)]
pub struct ContractReport {
    pub results: Vec<CheckResult>,
}

impl ContractReport {
    #[must_use]
    pub fn breaches(&self) -> Vec<&CheckResult> {
        self.results
            .iter()
            .filter(|result| matches!(result.verdict, CheckVerdict::Breached(_)))
            .collect()
    }

    #[must_use]
    pub fn verdict_of(&self, check: &str) -> Option<&CheckVerdict> {
        self.results
            .iter()
            .find(|result| result.check == check)
            .map(|result| &result.verdict)
    }
}

/// What the welcomed scenario observed.
#[derive(Debug, Clone)]
pub struct WelcomedObservation {
    pub record: DoubleRecord,
    pub snapshot: Option<Vec<ProvidedThing>>,
    /// The answer to a focus of a reported Thing, `None` inside when none
    /// came in time; the outer `None` when no such focus was asked.
    pub reported_focus: Option<Option<(FocusOutcome, Duration)>>,
    pub unknown_focus: Option<Option<(FocusOutcome, Duration)>>,
}

/// What the refused scenario observed.
#[derive(Debug, Clone)]
pub struct RefusedObservation {
    pub record: DoubleRecord,
}

type WelcomedJudge = fn(&WelcomedObservation) -> CheckVerdict;

/// The checks judged on the welcomed scenario, by name.
pub const WELCOMED_CHECKS: &[(&str, WelcomedJudge)] = &[
    (HELLO_FIRST, judge_hello_first),
    (KINDS_DECLARED_ONCE, judge_kinds_declared_once),
    (SNAPSHOT_IN_ORDER, judge_snapshot_in_order),
    (THINGS_OF_DECLARED_KINDS, judge_things_of_declared_kinds),
    (
        LOCAL_IDS_UNIQUE_IN_SNAPSHOT,
        judge_local_ids_unique_in_snapshot,
    ),
    (
        REMOVALS_NAME_REPORTED_THINGS,
        judge_removals_name_reported_things,
    ),
    (
        CHANGES_NAME_REPORTED_THINGS,
        judge_changes_name_reported_things,
    ),
    (
        ADDITIONS_NAME_NEW_LOCAL_IDS,
        judge_additions_name_new_local_ids,
    ),
    (PARENTS_ARE_LIVE_THINGS, judge_parents_are_live_things),
    (PROVIDER_MESSAGES_ONLY, judge_provider_messages_only),
    (FOCUS_ANSWERED_IN_TIME, judge_focus_answered_in_time),
    (UNKNOWN_FOCUS_NOT_FOUND, judge_unknown_focus_not_found),
];

pub const HELLO_FIRST: &str = "the first message is a provider hello at this major version";
pub const KINDS_DECLARED_ONCE: &str = "the hello declares each kind once";
pub const SNAPSHOT_IN_ORDER: &str =
    "a snapshot follows the welcome, from part 0 in order, ending with a part marked last";
pub const THINGS_OF_DECLARED_KINDS: &str = "every reported Thing has a kind the hello declared";
pub const LOCAL_IDS_UNIQUE_IN_SNAPSHOT: &str = "no local id is reported twice in one snapshot";
pub const REMOVALS_NAME_REPORTED_THINGS: &str = "a removal names a Thing the provider reported";
pub const CHANGES_NAME_REPORTED_THINGS: &str = "a change names a Thing the provider reported";
pub const ADDITIONS_NAME_NEW_LOCAL_IDS: &str = "an addition names a local id that is not live";
pub const PARENTS_ARE_LIVE_THINGS: &str =
    "a parent named by a Thing is a live Thing of the provider";
pub const PROVIDER_MESSAGES_ONLY: &str =
    "only provider messages are sent, each decodable, and nothing after goodbye";
pub const FOCUS_ANSWERED_IN_TIME: &str =
    "a focus of a reported Thing is answered within the focus timeout";
pub const UNKNOWN_FOCUS_NOT_FOUND: &str = "a focus of a local id never reported is not found";
pub const REFUSED_HELLO_ENDS_SESSION: &str =
    "after a refused hello the provider sends nothing more and closes";

/// Runs every check against one provider. Each scenario binds its own daemon
/// double inside `scratch_directory`.
///
/// # Panics
///
/// When a daemon double cannot bind in `scratch_directory`, which is a fault
/// of the test environment, not of the provider.
pub async fn run_provider_contract_suite(
    provider: &dyn ProviderUnderTest,
    scratch_directory: &Path,
) -> ContractReport {
    let welcomed = observe_welcomed(provider, &scratch_directory.join("welcomed")).await;
    let refused = observe_refused(provider, &scratch_directory.join("refused")).await;
    let mut results: Vec<CheckResult> = WELCOMED_CHECKS
        .iter()
        .map(|(check, judge)| CheckResult {
            check,
            verdict: judge(&welcomed),
        })
        .collect();
    results.push(CheckResult {
        check: REFUSED_HELLO_ENDS_SESSION,
        verdict: judge_refused_hello_ends_session(&refused),
    });
    ContractReport { results }
}

/// Runs every check with tokio's clock held still, so how busy the machine
/// is cannot make a provider late. A provider that misbehaves by saying
/// nothing tells `silent` once it has fallen silent, and the clock then moves
/// past every bound.
///
/// # Panics
///
/// As [`run_provider_contract_suite`], when the clock cannot be held
/// ([`HeldTime::hold`]), and when the suite has not ended by the backstop.
pub async fn run_provider_contract_suite_in_held_time(
    provider: &dyn ProviderUnderTest,
    scratch_directory: &Path,
    silent: &Notify,
) -> ContractReport {
    let time = HeldTime::hold();
    let mut suite = pin!(run_provider_contract_suite(provider, scratch_directory));
    within_backstop("the contract suite to end", async {
        loop {
            tokio::select! {
                report = &mut suite => return report,
                () = silent.notified() => time.advance(MISSING_AFTER).await,
            }
        }
    })
    .await
}

fn bind_double(directory: &Path, hello_answer: HelloAnswer) -> DaemonDouble {
    std::fs::create_dir_all(directory)
        .unwrap_or_else(|error| panic!("cannot make {}: {error}", directory.display()));
    DaemonDouble::listen(directory, hello_answer)
        .unwrap_or_else(|error| panic!("cannot bind a daemon double: {error}"))
}

async fn observe_welcomed(
    provider: &dyn ProviderUnderTest,
    directory: &Path,
) -> WelcomedObservation {
    let double = bind_double(directory, HelloAnswer::Welcome);
    let running = tokio::spawn(provider.start(double.endpoint().clone()));
    double
        .wait_until(MISSING_AFTER, |record| {
            complete_snapshot(record).is_some() || record.connection_ended
        })
        .await;
    let snapshot = complete_snapshot(&double.record());
    let can_focus = provider_hello(&double.record()).is_some_and(|hello| {
        matches!(
            hello,
            HelloParams::Provider {
                can_focus: true,
                ..
            }
        )
    });
    let mut reported_focus = None;
    let mut unknown_focus = None;
    if can_focus {
        if let Some(first) = snapshot.as_ref().and_then(|things| things.first()) {
            reported_focus = Some(double.request_focus(first.local_id.clone()).await);
        }
        if snapshot.is_some() {
            unknown_focus = Some(double.request_focus(local_id(UNKNOWN_LOCAL_ID)).await);
        }
    }
    // Whatever the provider sent unprompted comes before the end of its
    // connection, so the record is whole once that has been read.
    double.stop_writing().await;
    double
        .wait_until(MISSING_AFTER, |record| record.connection_ended)
        .await;
    let record = double.record();
    drop(double);
    running.abort();
    WelcomedObservation {
        record,
        snapshot,
        reported_focus,
        unknown_focus,
    }
}

async fn observe_refused(provider: &dyn ProviderUnderTest, directory: &Path) -> RefusedObservation {
    let double = bind_double(
        directory,
        HelloAnswer::Refuse(RefusalReason::UnsupportedVersion),
    );
    let running = tokio::spawn(provider.start(double.endpoint().clone()));
    double
        .wait_until(MISSING_AFTER, |record| record.connection_ended)
        .await;
    let record = double.record();
    drop(double);
    running.abort();
    RefusedObservation { record }
}

/// The messages that decoded, in order.
fn messages(record: &DoubleRecord) -> impl Iterator<Item = &ProtocolMessage> {
    record.observed.iter().filter_map(|line| match line {
        ObservedLine::Message(message) => Some(message),
        _ => None,
    })
}

fn provider_hello(record: &DoubleRecord) -> Option<&HelloParams> {
    messages(record).find_map(|message| match message {
        ProtocolMessage::Request(Request::Hello { params, .. }) => Some(params),
        _ => None,
    })
}

/// The snapshot parts, in arrival order, as (part, last, things).
fn snapshot_parts(record: &DoubleRecord) -> Vec<(i64, bool, &[ProvidedThing])> {
    messages(record)
        .filter_map(|message| match message {
            ProtocolMessage::Notification(Notification::ProviderSnapshot { params, .. }) => {
                Some((params.part.get(), params.last, params.things.as_slice()))
            }
            _ => None,
        })
        .collect()
}

/// The Things of the latest snapshot that is complete: its parts from 0 to
/// one marked last, in order.
fn complete_snapshot(record: &DoubleRecord) -> Option<Vec<ProvidedThing>> {
    let mut complete = None;
    let mut building: Option<(i64, Vec<ProvidedThing>)> = None;
    for (part, last, things) in snapshot_parts(record) {
        building = match building {
            _ if part == 0 => Some((0, things.to_vec())),
            Some((previous, mut gathered)) if part == previous + 1 => {
                gathered.extend_from_slice(things);
                Some((part, gathered))
            }
            _ => None,
        };
        if last && let Some((_, gathered)) = building.take() {
            complete = Some(gathered);
        }
    }
    complete
}

fn declared_kinds(record: &DoubleRecord) -> BTreeSet<Kind> {
    match provider_hello(record) {
        Some(HelloParams::Provider { kinds, .. }) => kinds
            .iter()
            .map(|declaration| declaration.kind.clone())
            .collect(),
        _ => BTreeSet::new(),
    }
}

fn breach(text: impl Into<String>) -> CheckVerdict {
    CheckVerdict::Breached(text.into())
}

fn judge_hello_first(observation: &WelcomedObservation) -> CheckVerdict {
    match observation.record.observed.first() {
        Some(ObservedLine::Message(ProtocolMessage::Request(Request::Hello {
            params: HelloParams::Provider { protocol, .. },
            ..
        }))) if protocol.major == PROTOCOL_VERSION.major => CheckVerdict::Passed,
        Some(ObservedLine::Message(ProtocolMessage::Request(Request::Hello {
            params: HelloParams::Provider { protocol, .. },
            ..
        }))) => breach(format!(
            "the hello names major version {}",
            protocol.major.get()
        )),
        Some(_) => breach("the first message is not a provider hello"),
        None => breach("the provider sent nothing"),
    }
}

fn judge_kinds_declared_once(observation: &WelcomedObservation) -> CheckVerdict {
    let Some(HelloParams::Provider { kinds, .. }) = provider_hello(&observation.record) else {
        return breach("no provider hello");
    };
    let mut seen = BTreeSet::new();
    match kinds
        .iter()
        .find(|declaration| !seen.insert(declaration.kind.clone()))
    {
        Some(repeated) => breach(format!(
            "the kind {} is declared twice",
            repeated.kind.as_str()
        )),
        None => CheckVerdict::Passed,
    }
}

fn judge_snapshot_in_order(observation: &WelcomedObservation) -> CheckVerdict {
    let mut expected_next = 0;
    for (part, last, _) in snapshot_parts(&observation.record) {
        // Part 0 always starts a snapshot again; any other part must follow
        // the one before it.
        if part != 0 && part != expected_next {
            return breach(format!(
                "part {part} arrived where part {expected_next} was due"
            ));
        }
        expected_next = if last { 0 } else { part + 1 };
    }
    if observation.snapshot.is_some() {
        CheckVerdict::Passed
    } else {
        breach("no complete snapshot came")
    }
}

/// Every Thing reported in a snapshot part or an added or changed change.
fn reported_things(record: &DoubleRecord) -> Vec<&ProvidedThing> {
    let mut things = Vec::new();
    for message in messages(record) {
        match message {
            ProtocolMessage::Notification(Notification::ProviderSnapshot { params, .. }) => {
                things.extend(params.things.iter());
            }
            ProtocolMessage::Notification(Notification::ProviderChanges { params, .. }) => {
                things.extend(params.changes.iter().filter_map(|change| match change {
                    ProviderChange::Added { thing } | ProviderChange::Changed { thing } => {
                        Some(thing)
                    }
                    ProviderChange::Removed { .. } => None,
                }));
            }
            _ => {}
        }
    }
    things
}

fn judge_things_of_declared_kinds(observation: &WelcomedObservation) -> CheckVerdict {
    let declared = declared_kinds(&observation.record);
    match reported_things(&observation.record)
        .into_iter()
        .find(|thing| !declared.contains(&thing.details.kind))
    {
        Some(thing) => breach(format!(
            "{} has the undeclared kind {}",
            thing.local_id.as_str(),
            thing.details.kind.as_str()
        )),
        None => CheckVerdict::Passed,
    }
}

fn judge_local_ids_unique_in_snapshot(observation: &WelcomedObservation) -> CheckVerdict {
    let mut in_this_snapshot: BTreeSet<&LocalId> = BTreeSet::new();
    for (part, _, things) in snapshot_parts(&observation.record) {
        if part == 0 {
            in_this_snapshot.clear();
        }
        if let Some(repeated) = things
            .iter()
            .find(|thing| !in_this_snapshot.insert(&thing.local_id))
        {
            return breach(format!("{} is reported twice", repeated.local_id.as_str()));
        }
    }
    CheckVerdict::Passed
}

/// The first breach of each rule about which Things are live, found by
/// following the snapshot and the changes in order (sections 4 and 5).
#[derive(Debug, Default)]
struct LiveThingBreaches {
    removal: Option<String>,
    change: Option<String>,
    addition: Option<String>,
    parent: Option<String>,
}

fn note_first(slot: &mut Option<String>, description: impl FnOnce() -> String) {
    if slot.is_none() {
        *slot = Some(description());
    }
}

impl LiveThingBreaches {
    fn of(observation: &WelcomedObservation) -> Self {
        let mut breaches = Self::default();
        // Each live local id with the parent it names, if any.
        let mut live: BTreeMap<LocalId, Option<LocalId>> = BTreeMap::new();
        for message in messages(&observation.record) {
            match message {
                ProtocolMessage::Notification(Notification::ProviderSnapshot {
                    params, ..
                }) => {
                    if params.part.get() == 0 {
                        live.clear();
                    }
                    for thing in params.things.iter() {
                        live.insert(thing.local_id.clone(), thing.parent_local_id.clone());
                    }
                    // A parent may come later in the same snapshot, so
                    // parents are judged once it is whole.
                    if params.last {
                        breaches.note_orphans(&live);
                    }
                }
                ProtocolMessage::Notification(Notification::ProviderChanges { params, .. }) => {
                    for change in params.changes.iter() {
                        breaches.follow(&mut live, change);
                    }
                    breaches.note_orphans(&live);
                }
                _ => {}
            }
        }
        breaches
    }

    fn follow(&mut self, live: &mut BTreeMap<LocalId, Option<LocalId>>, change: &ProviderChange) {
        match change {
            ProviderChange::Added { thing } => {
                if live.contains_key(&thing.local_id) {
                    note_first(&mut self.addition, || {
                        format!("{} is added while already live", thing.local_id.as_str())
                    });
                }
                live.insert(thing.local_id.clone(), thing.parent_local_id.clone());
            }
            ProviderChange::Changed { thing } => {
                if !live.contains_key(&thing.local_id) {
                    note_first(&mut self.change, || {
                        format!(
                            "{} is changed but was never reported",
                            thing.local_id.as_str()
                        )
                    });
                }
                live.insert(thing.local_id.clone(), thing.parent_local_id.clone());
            }
            ProviderChange::Removed { local_id } => {
                if live.remove(local_id).is_none() {
                    note_first(&mut self.removal, || {
                        format!("{} is removed but was never reported", local_id.as_str())
                    });
                }
            }
        }
    }

    fn note_orphans(&mut self, live: &BTreeMap<LocalId, Option<LocalId>>) {
        let orphan = live.iter().find_map(|(local_id, parent)| {
            parent
                .as_ref()
                .filter(|parent| !live.contains_key(*parent))
                .map(|parent| (local_id, parent))
        });
        if let Some((local_id, parent)) = orphan {
            note_first(&mut self.parent, || {
                format!(
                    "{} names the parent {}, which is not a live Thing",
                    local_id.as_str(),
                    parent.as_str()
                )
            });
        }
    }
}

fn verdict_of_slot(slot: Option<String>) -> CheckVerdict {
    slot.map_or(CheckVerdict::Passed, CheckVerdict::Breached)
}

fn judge_removals_name_reported_things(observation: &WelcomedObservation) -> CheckVerdict {
    verdict_of_slot(LiveThingBreaches::of(observation).removal)
}

fn judge_changes_name_reported_things(observation: &WelcomedObservation) -> CheckVerdict {
    verdict_of_slot(LiveThingBreaches::of(observation).change)
}

fn judge_additions_name_new_local_ids(observation: &WelcomedObservation) -> CheckVerdict {
    verdict_of_slot(LiveThingBreaches::of(observation).addition)
}

fn judge_parents_are_live_things(observation: &WelcomedObservation) -> CheckVerdict {
    verdict_of_slot(LiveThingBreaches::of(observation).parent)
}

fn judge_provider_messages_only(observation: &WelcomedObservation) -> CheckVerdict {
    let mut hellos = 0;
    let mut said_goodbye = false;
    for line in &observation.record.observed {
        let message = match line {
            ObservedLine::Message(message) => message,
            ObservedLine::Undecodable(failure) => {
                return breach(format!("a line the codec refuses: {failure:?}"));
            }
            ObservedLine::Oversized => return breach("a line over the size limit"),
        };
        if said_goodbye {
            return breach("a message after goodbye");
        }
        let allowed = match message {
            ProtocolMessage::Request(Request::Hello { .. }) => {
                hellos += 1;
                hellos == 1
            }
            ProtocolMessage::Notification(
                Notification::ProviderSnapshot { .. }
                | Notification::ProviderChanges { .. }
                | Notification::ProviderStatus { .. },
            ) => true,
            ProtocolMessage::Notification(Notification::Goodbye { .. }) => {
                said_goodbye = true;
                true
            }
            ProtocolMessage::Response(Response::Success { result, .. }) => {
                matches!(result, ResultBody::ProviderFocus { .. })
            }
            ProtocolMessage::Request(_)
            | ProtocolMessage::Notification(Notification::ChangesEvent { .. })
            | ProtocolMessage::Response(Response::Failure { .. }) => false,
        };
        if !allowed {
            return breach("a message a provider does not send");
        }
    }
    CheckVerdict::Passed
}

fn judge_focus_answered_in_time(observation: &WelcomedObservation) -> CheckVerdict {
    match &observation.reported_focus {
        None => CheckVerdict::NotApplicable("the provider cannot focus, or reported no Thing"),
        Some(Some((_, elapsed))) if *elapsed <= FOCUS_TIMEOUT => CheckVerdict::Passed,
        Some(_) => breach("no focus result within the focus timeout"),
    }
}

fn judge_unknown_focus_not_found(observation: &WelcomedObservation) -> CheckVerdict {
    match &observation.unknown_focus {
        None => CheckVerdict::NotApplicable("the provider cannot focus, or sent no snapshot"),
        Some(Some((FocusOutcome::NotFound, _))) => CheckVerdict::Passed,
        Some(Some((outcome, _))) => breach(format!("answered {outcome:?}, not not found")),
        Some(None) => breach("no focus result within the focus timeout"),
    }
}

fn judge_refused_hello_ends_session(observation: &RefusedObservation) -> CheckVerdict {
    let record = &observation.record;
    let Some(lines_when_answered) = record.lines_when_hello_answered else {
        return breach("the provider never sent a hello to refuse");
    };
    if record.observed.len() > lines_when_answered {
        return breach("the provider sent more after its hello was refused");
    }
    if record.connection_ended {
        CheckVerdict::Passed
    } else {
        breach("the provider kept its connection open after the refusal")
    }
}

/// The provider double, started for the suite: it runs until its connection
/// ends. A script with a breach that needs exact bytes runs raw.
impl ProviderUnderTest for crate::provider_double::ProviderDoubleScript {
    fn start(&self, endpoint: DaemonEndpoint) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        use crate::provider_double::{PlantedBreach, ProviderDouble, run_raw_breach};
        let script = self.clone();
        Box::pin(async move {
            match script.planted_breach {
                Some(
                    PlantedBreach::SnapshotBeforeHello
                    | PlantedBreach::KeepsSendingAfterRefusedHello,
                ) => {
                    run_raw_breach(&endpoint, &script).await;
                }
                _ => {
                    // A refused hello ends the double at once, closing its
                    // connection, which is the correct behaviour.
                    if let Ok(double) = ProviderDouble::start(&endpoint, script).await {
                        double.ended().await;
                    }
                }
            }
        })
    }
}

//! Each check of the suite is seen to fail on a provider double that plants
//! the breach it describes (datum 0.4: a check is proven against a planted
//! violation before it is trusted).
#![cfg(unix)]

use tfii_provider_contract::fixtures::{ScratchDirectory, provided_thing, provider_hello};
use tfii_provider_contract::provider_double::{PlantedBreach, ProviderDoubleScript};
use tfii_provider_contract::suite::{
    CheckVerdict, FOCUS_ANSWERED_IN_TIME, HELLO_FIRST, KINDS_DECLARED_ONCE,
    LOCAL_IDS_UNIQUE_IN_SNAPSHOT, PROVIDER_MESSAGES_ONLY, REFUSED_HELLO_ENDS_SESSION,
    REMOVALS_NAME_REPORTED_THINGS, SNAPSHOT_IN_ORDER, THINGS_OF_DECLARED_KINDS,
    UNKNOWN_FOCUS_NOT_FOUND, run_provider_contract_suite_in_held_time,
};

async fn breached_checks(breach: PlantedBreach) -> Vec<&'static str> {
    let scratch = ScratchDirectory::new();
    let script = ProviderDoubleScript::new(
        provider_hello("breaching-double", "Breach"),
        vec![provided_thing("thing-1", "A Thing")],
    )
    .with_planted_breach(breach);
    let report =
        run_provider_contract_suite_in_held_time(&script, scratch.path(), &script.silent).await;
    report
        .results
        .iter()
        .filter(|result| matches!(result.verdict, CheckVerdict::Breached(_)))
        .map(|result| result.check)
        .collect()
}

async fn assert_breach_caught_by(breach: PlantedBreach, check: &str) {
    let breached = breached_checks(breach).await;
    assert!(
        breached.contains(&check),
        "{breach:?} was not caught: {breached:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_snapshot_before_hello_breaks_hello_first() {
    assert_breach_caught_by(PlantedBreach::SnapshotBeforeHello, HELLO_FIRST).await;
}

#[tokio::test(start_paused = true)]
async fn a_kind_declared_twice_breaks_kinds_declared_once() {
    assert_breach_caught_by(PlantedBreach::KindDeclaredTwice, KINDS_DECLARED_ONCE).await;
}

#[tokio::test(start_paused = true)]
async fn a_snapshot_starting_at_part_one_breaks_snapshot_in_order() {
    assert_breach_caught_by(PlantedBreach::SnapshotStartsAtPartOne, SNAPSHOT_IN_ORDER).await;
}

#[tokio::test(start_paused = true)]
async fn an_undeclared_kind_breaks_things_of_declared_kinds() {
    assert_breach_caught_by(
        PlantedBreach::UndeclaredKindInSnapshot,
        THINGS_OF_DECLARED_KINDS,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_local_id_twice_breaks_local_ids_unique() {
    assert_breach_caught_by(
        PlantedBreach::LocalIdTwiceInSnapshot,
        LOCAL_IDS_UNIQUE_IN_SNAPSHOT,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn removing_an_unreported_local_id_breaks_removals_name_reported_things() {
    assert_breach_caught_by(
        PlantedBreach::RemovesAnUnreportedLocalId,
        REMOVALS_NAME_REPORTED_THINGS,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_consumer_request_breaks_provider_messages_only() {
    assert_breach_caught_by(PlantedBreach::SendsAConsumerRequest, PROVIDER_MESSAGES_ONLY).await;
}

#[tokio::test(start_paused = true)]
async fn never_answering_focus_breaks_focus_answered_in_time() {
    assert_breach_caught_by(PlantedBreach::NeverAnswersFocus, FOCUS_ANSWERED_IN_TIME).await;
}

#[tokio::test(start_paused = true)]
async fn focusing_an_unknown_local_id_breaks_unknown_focus_not_found() {
    assert_breach_caught_by(
        PlantedBreach::UnknownLocalIdReportedFocused,
        UNKNOWN_FOCUS_NOT_FOUND,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn sending_after_a_refused_hello_breaks_refused_hello_ends_session() {
    assert_breach_caught_by(
        PlantedBreach::KeepsSendingAfterRefusedHello,
        REFUSED_HELLO_ENDS_SESSION,
    )
    .await;
}

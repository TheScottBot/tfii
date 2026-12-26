//! Independent probes of the provider contract suite (test-T5). A provider
//! written here from the protocol README and section 5, line by line and
//! without the client library or the provider double, is run through the
//! suite: correct, it must pass every check; with one misbehaviour, the suite
//! must report a breach. This is how the suite is shown to bite on providers
//! its own planted breaches did not anticipate (datum 0.4).
#![cfg(unix)]

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use tfii_client::DaemonEndpoint;
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::transport::connect;
use tfii_protocol::generated::MAX_MESSAGE_BYTES;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::suite::{
    CheckVerdict, ContractReport, FOCUS_ANSWERED_IN_TIME, PROVIDER_MESSAGES_ONLY,
    ProviderUnderTest, REFUSED_HELLO_ENDS_SESSION, SNAPSHOT_IN_ORDER, THINGS_OF_DECLARED_KINDS,
    run_provider_contract_suite_in_held_time,
};
use tokio::io::AsyncWriteExt;
use tokio::sync::Notify;

const PROBE_KIND: &str = "probe.thing";

/// One way the hand written provider can break the contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Misbehaviour {
    None,
    SecondHelloAfterWelcome,
    FocusAnsweredWithAnError,
    FocusAnsweredPastTheTimeout,
    FocusAnsweredWithAnotherRequestId,
    SnapshotNeverMarkedLast,
    OversizedLineAfterSnapshot,
    StatusAfterGoodbye,
    StaysConnectedAfterRefusal,
    UndeclaredKindInAChange,
    ChangeOfAThingNeverReported,
    ParentNeverReported,
    AddedTwiceWithoutRemoval,
}

#[derive(Clone)]
struct HandWrittenProvider {
    misbehaviour: Misbehaviour,
    /// Told whenever the suite is left waiting on purpose.
    silent: Arc<Notify>,
}

fn probe_thing(local_id: &str, kind: &str) -> Value {
    json!({"local_id":local_id,"details":{"title":format!("Probe {local_id}"),"kind":kind,
        "application":{"bundle_identifier":"org.example.probe","display_name":"Probe"},
        "focusable":{"state":"focusable"}}})
}

fn line_of(message: &Value) -> Vec<u8> {
    let mut line = message.to_string().into_bytes();
    line.push(b'\n');
    line
}

fn changes(entries: &[Value]) -> Value {
    json!({"jsonrpc":"2.0","method":"provider.changes","params":{"changes":entries}})
}

impl HandWrittenProvider {
    fn hello(request_id: i64) -> Value {
        json!({"jsonrpc":"2.0","id":request_id,"method":"hello","params":{"role":"provider",
            "protocol":{"major":0,"minor":1},"provider_id":"hand-written",
            "display_name":"Hand written","instance_label":"Probe",
            "kinds":[{"kind":PROBE_KIND,"continuity":"session"}],"can_focus":true}})
    }

    /// What follows the welcome, before any focus request.
    fn after_welcome(&self) -> Vec<Vec<u8>> {
        let mut snapshot_params = json!({"part":0,"last":true,
            "things":[probe_thing("probe-1", PROBE_KIND), probe_thing("probe-2", PROBE_KIND)]});
        if self.misbehaviour == Misbehaviour::SnapshotNeverMarkedLast {
            snapshot_params["last"] = json!(false);
        }
        if self.misbehaviour == Misbehaviour::ParentNeverReported {
            snapshot_params["things"][1]["parent_local_id"] = json!("probe-never");
        }
        let mut lines = vec![line_of(
            &json!({"jsonrpc":"2.0","method":"provider.snapshot","params":snapshot_params}),
        )];
        let extra = match self.misbehaviour {
            Misbehaviour::SecondHelloAfterWelcome => Some(Self::hello(2)),
            Misbehaviour::UndeclaredKindInAChange => Some(changes(&[
                json!({"change":"added","thing":probe_thing("probe-3", "probe.undeclared")}),
            ])),
            Misbehaviour::ChangeOfAThingNeverReported => Some(changes(&[
                json!({"change":"changed","thing":probe_thing("probe-never", PROBE_KIND)}),
            ])),
            Misbehaviour::AddedTwiceWithoutRemoval => Some(changes(&[
                json!({"change":"added","thing":probe_thing("probe-1", PROBE_KIND)}),
            ])),
            _ => None,
        };
        lines.extend(extra.as_ref().map(line_of));
        if self.misbehaviour == Misbehaviour::OversizedLineAfterSnapshot {
            let mut oversized = vec![b' '; MAX_MESSAGE_BYTES + 1];
            oversized.push(b'\n');
            lines.push(oversized);
        }
        lines
    }

    /// The answer to a focus request, by local id: focused for a reported
    /// Thing, not found otherwise.
    fn focus_answer(&self, request: &Value) -> Value {
        let local_id = request["params"]["local_id"].as_str().unwrap_or_default();
        let outcome = if local_id.starts_with("probe-") && local_id != "probe-never" {
            json!({"result":"focused"})
        } else {
            json!({"result":"not_found"})
        };
        let request_id = if self.misbehaviour == Misbehaviour::FocusAnsweredWithAnotherRequestId {
            request["id"].as_i64().unwrap_or_default() + 1000
        } else {
            request["id"].as_i64().unwrap_or_default()
        };
        if self.misbehaviour == Misbehaviour::FocusAnsweredWithAnError {
            return json!({"jsonrpc":"2.0","id":request_id,
                "error":{"code":-32000,"message":"could not focus","data":{"reason":"internal_error"}}});
        }
        json!({"jsonrpc":"2.0","id":request_id,
            "result":{"method":"provider.focus","outcome":outcome}})
    }

    async fn behave(self, endpoint: DaemonEndpoint) {
        let Ok(stream) = connect(&endpoint).await else {
            return;
        };
        let (read_half, mut writer) = tokio::io::split(stream);
        let mut lines = BoundedLineReader::new(read_half);
        if writer.write_all(&line_of(&Self::hello(1))).await.is_err() {
            return;
        }
        let Ok(LineRead::Line(answer)) = lines.read_line().await else {
            return;
        };
        let answer: Value = serde_json::from_slice(&answer).unwrap_or_default();
        if answer.get("error").is_some() {
            if self.misbehaviour == Misbehaviour::StaysConnectedAfterRefusal {
                self.silent.notify_one();
                std::future::pending::<()>().await;
            }
            return;
        }
        for line in self.after_welcome() {
            if writer.write_all(&line).await.is_err() {
                return;
            }
        }
        if self.misbehaviour == Misbehaviour::SnapshotNeverMarkedLast {
            self.silent.notify_one();
        }
        let mut focus_requests = 0;
        while let Ok(LineRead::Line(line)) = lines.read_line().await {
            let request: Value = serde_json::from_slice(&line).unwrap_or_default();
            if request["method"] != "provider.focus" {
                continue;
            }
            focus_requests += 1;
            if self.misbehaviour == Misbehaviour::FocusAnsweredPastTheTimeout {
                self.silent.notify_one();
                tokio::time::sleep(Duration::from_millis(2_300)).await;
            }
            if writer
                .write_all(&line_of(&self.focus_answer(&request)))
                .await
                .is_err()
            {
                return;
            }
            if matches!(
                self.misbehaviour,
                Misbehaviour::FocusAnsweredWithAnError
                    | Misbehaviour::FocusAnsweredWithAnotherRequestId
            ) {
                self.silent.notify_one();
            }
            if focus_requests == 2 {
                let goodbye = json!({"jsonrpc":"2.0","method":"goodbye","params":{}});
                let _ = writer.write_all(&line_of(&goodbye)).await;
                if self.misbehaviour == Misbehaviour::StatusAfterGoodbye {
                    let status = json!({"jsonrpc":"2.0","method":"provider.status",
                        "params":{"status":{"state":"healthy"}}});
                    let _ = writer.write_all(&line_of(&status)).await;
                }
                let _ = writer.shutdown().await;
                return;
            }
        }
    }
}

impl ProviderUnderTest for HandWrittenProvider {
    fn start(&self, endpoint: DaemonEndpoint) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(self.clone().behave(endpoint))
    }
}

async fn report_for(misbehaviour: Misbehaviour) -> ContractReport {
    let scratch = ScratchDirectory::new();
    let provider = HandWrittenProvider {
        misbehaviour,
        silent: Arc::default(),
    };
    run_provider_contract_suite_in_held_time(&provider, scratch.path(), &provider.silent).await
}

fn breached(report: &ContractReport, check: &str) -> bool {
    matches!(report.verdict_of(check), Some(CheckVerdict::Breached(_)))
}

async fn assert_caught(misbehaviour: Misbehaviour, check: &str) {
    let report = report_for(misbehaviour).await;
    assert!(
        breached(&report, check),
        "{misbehaviour:?} was not reported under {check:?}: {:?}",
        report.results
    );
}

#[tokio::test(start_paused = true)]
async fn a_correct_provider_written_without_the_client_library_passes_every_check() {
    let report = report_for(Misbehaviour::None).await;
    assert!(report.breaches().is_empty(), "{:?}", report.breaches());
    assert!(
        report
            .results
            .iter()
            .all(|result| result.verdict == CheckVerdict::Passed),
        "every check applies to a provider that can focus: {:?}",
        report.results
    );
}

#[tokio::test(start_paused = true)]
async fn a_second_hello_after_the_welcome_is_caught() {
    assert_caught(
        Misbehaviour::SecondHelloAfterWelcome,
        PROVIDER_MESSAGES_ONLY,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_focus_answered_with_an_error_response_is_caught() {
    assert_caught(
        Misbehaviour::FocusAnsweredWithAnError,
        PROVIDER_MESSAGES_ONLY,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_focus_answered_past_the_timeout_is_caught() {
    assert_caught(
        Misbehaviour::FocusAnsweredPastTheTimeout,
        FOCUS_ANSWERED_IN_TIME,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_focus_answered_under_another_request_id_is_caught() {
    assert_caught(
        Misbehaviour::FocusAnsweredWithAnotherRequestId,
        FOCUS_ANSWERED_IN_TIME,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_snapshot_never_marked_last_is_caught() {
    assert_caught(Misbehaviour::SnapshotNeverMarkedLast, SNAPSHOT_IN_ORDER).await;
}

#[tokio::test(start_paused = true)]
async fn an_oversized_line_is_caught() {
    assert_caught(
        Misbehaviour::OversizedLineAfterSnapshot,
        PROVIDER_MESSAGES_ONLY,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_status_after_goodbye_is_caught() {
    assert_caught(Misbehaviour::StatusAfterGoodbye, PROVIDER_MESSAGES_ONLY).await;
}

#[tokio::test(start_paused = true)]
async fn staying_connected_after_a_refused_hello_is_caught() {
    assert_caught(
        Misbehaviour::StaysConnectedAfterRefusal,
        REFUSED_HELLO_ENDS_SESSION,
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn an_undeclared_kind_in_a_change_is_caught() {
    assert_caught(
        Misbehaviour::UndeclaredKindInAChange,
        THINGS_OF_DECLARED_KINDS,
    )
    .await;
}

/// Section 5: changes say a Thing was added, changed or removed. A change to
/// a Thing the provider never reported is as much a breach as removing one,
/// which the suite already catches.
#[tokio::test(start_paused = true)]
async fn a_change_to_a_thing_never_reported_is_caught() {
    let report = report_for(Misbehaviour::ChangeOfAThingNeverReported).await;
    assert!(
        !report.breaches().is_empty(),
        "no check caught a change to an unreported Thing: {:?}",
        report.results
    );
}

/// Section 4: a parent is another Thing of the same provider. A snapshot
/// naming a parent it never reported leaves the registry an orphan link.
#[tokio::test(start_paused = true)]
async fn a_parent_never_reported_is_caught() {
    let report = report_for(Misbehaviour::ParentNeverReported).await;
    assert!(
        !report.breaches().is_empty(),
        "no check caught a parent that was never reported: {:?}",
        report.results
    );
}

/// An addition for a local id already live, with no removal between, says
/// the provider has lost track of its own Things.
#[tokio::test(start_paused = true)]
async fn an_addition_of_a_live_local_id_is_caught() {
    let report = report_for(Misbehaviour::AddedTwiceWithoutRemoval).await;
    assert!(
        !report.breaches().is_empty(),
        "no check caught a second addition of a live local id: {:?}",
        report.results
    );
}

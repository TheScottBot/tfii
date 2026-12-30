//! Which program a provider is (section 11, WD6): a daemon that checks
//! refuses every program but the one for the id, one that does not is as it
//! always was, and a consumer is never asked. What macOS itself answers is
//! tested in `tfii-program-identity`; here a stand in answers, but for the
//! last tests, whose peers are this test's own process.
#![cfg(target_os = "macos")]

mod common;

use std::sync::{Arc, Mutex, PoisonError};

use common::{
    BROWSER_LIKE, Gate, NOT_ENABLED, OWNED_MULTIPLE, OWNED_SINGLE, PeerRewrite, TestDaemon,
    raw_provider_hello, start_daemon_checking, test_bounds,
};
use tfii_client::{CallError, ClientError};
use tfii_program_identity::{CertificateHash, ProgramDoubt};
use tfii_protocol::generated::{ProviderId, RefusalReason};
use tfii_provider_contract::fixtures::provider_id;
use tfii_provider_contract::raw_peer::RawRead;
use tfiid_ipc::events::RefusalCategory;
use tfiid_ipc::provider_program::{
    PeerProgram, ProviderProgramCheck, ProviderPrograms, SignedPrograms,
};

/// Answers for each provider id as told, and keeps whom it was asked about.
struct ScriptedCheck {
    answers: Vec<(&'static str, Result<(), ProgramDoubt>)>,
    asked: Mutex<Vec<(ProviderId, Option<PeerProgram>)>>,
}

impl ScriptedCheck {
    fn new(answers: &[(&'static str, Result<(), ProgramDoubt>)]) -> Arc<Self> {
        Arc::new(Self {
            answers: answers.to_vec(),
            asked: Mutex::default(),
        })
    }

    fn asked(&self) -> Vec<(ProviderId, Option<PeerProgram>)> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl ProviderProgramCheck for ScriptedCheck {
    fn check(&self, asked: &ProviderId, peer: Option<PeerProgram>) -> Result<(), ProgramDoubt> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((asked.clone(), peer));
        self.answers
            .iter()
            .find(|(provider, _)| provider_id(provider) == *asked)
            .map_or(Err(ProgramDoubt::AnotherProgram), |(_, answer)| *answer)
    }
}

fn start_checking(check: Arc<dyn ProviderProgramCheck>) -> TestDaemon {
    start_daemon_checking(test_bounds(), ProviderPrograms::Checked(check), None)
}

async fn assert_refused(test: &TestDaemon, provider: &str, category: RefusalCategory) {
    let refused = test.provider(provider, "Anything", &[]).await;
    assert!(
        matches!(
            refused,
            Err(ClientError::Hello(CallError::Refused {
                reason: Some(RefusalReason::RoleNotPermitted),
                ..
            }))
        ),
        "{provider}"
    );
    assert_eq!(test.daemon.counters().refusals(category), 1, "{provider}");
    assert_eq!(test.session_count_of(provider), 0);
}

#[tokio::test]
async fn the_right_program_becomes_the_provider() {
    let check = ScriptedCheck::new(&[(OWNED_SINGLE, Ok(()))]);
    let test = start_checking(check.clone());
    let double = test
        .provider(OWNED_SINGLE, "Windows", &[("window-1", "A window")])
        .await
        .expect("welcomed");
    test.wait_until_applied(&double).await;
    assert_eq!(common::live_thing_count(&test.daemon), 1);
    let asked = check.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, provider_id(OWNED_SINGLE));
    assert!(asked[0].1.is_some(), "the peer's own token was given");
}

#[tokio::test]
async fn each_doubt_refuses_the_hello_and_is_counted_apart() {
    let test = start_checking(ScriptedCheck::new(&[
        (OWNED_SINGLE, Err(ProgramDoubt::AnotherProgram)),
        (OWNED_MULTIPLE, Err(ProgramDoubt::Replaced)),
        (BROWSER_LIKE, Err(ProgramDoubt::Gone)),
    ]));
    assert_refused(
        &test,
        OWNED_SINGLE,
        RefusalCategory::ProviderProgramUnrecognised,
    )
    .await;
    assert_refused(
        &test,
        OWNED_MULTIPLE,
        RefusalCategory::ProviderProgramReplaced,
    )
    .await;
    assert_refused(
        &test,
        BROWSER_LIKE,
        RefusalCategory::ConnectionClosedBeforeCheck,
    )
    .await;
    assert_eq!(test.daemon.counters().sessions_started(), 0);
    test.wait_for_open_connections(0).await;
}

#[tokio::test]
async fn a_refused_program_is_answered_once_and_its_connection_closed() {
    let check = ScriptedCheck::new(&[(OWNED_SINGLE, Err(ProgramDoubt::AnotherProgram))]);
    let test = start_checking(check);
    let mut impostor = test.raw_peer().await;
    impostor
        .send_json(&raw_provider_hello(OWNED_SINGLE, "Impostor"))
        .await
        .expect("sent");
    let answer = impostor.expect_message().await;
    assert_eq!(answer["error"]["data"]["reason"], "role_not_permitted");
    assert!(matches!(impostor.read().await, RawRead::Closed));
    assert_eq!(test.session_count_of(OWNED_SINGLE), 0);
}

#[tokio::test]
async fn a_consumer_is_never_asked_what_it_is() {
    let check = ScriptedCheck::new(&[]);
    let test = start_checking(check.clone());
    let _consumer = test.consumer().await;
    assert_eq!(check.asked(), Vec::new());
}

#[tokio::test]
async fn an_id_that_is_not_enabled_is_refused_before_any_check() {
    let check = ScriptedCheck::new(&[(NOT_ENABLED, Ok(()))]);
    let test = start_checking(check.clone());
    assert!(matches!(
        test.provider(NOT_ENABLED, "Anything", &[]).await,
        Err(ClientError::Hello(CallError::Refused {
            reason: Some(RefusalReason::ProviderNotEnabled),
            ..
        }))
    ));
    assert_eq!(check.asked(), Vec::new());
}

/// Holds its answer until the test lets it go.
#[derive(Default)]
struct HeldCheck(Gate);

impl ProviderProgramCheck for HeldCheck {
    fn check(&self, _: &ProviderId, _: Option<PeerProgram>) -> Result<(), ProgramDoubt> {
        self.0.pass();
        Ok(())
    }
}

/// The daemon runs on one thread, here the test's own, so a check made on it
/// would hold up the consumer, and this test, until the gate gave up.
#[tokio::test]
async fn a_check_that_takes_long_holds_up_no_one_else() {
    let check = Arc::new(HeldCheck::default());
    let test = start_checking(check.clone());
    let mut provider = test.raw_peer().await;
    provider
        .send_json(&raw_provider_hello(BROWSER_LIKE, "Firefox"))
        .await
        .expect("sent");
    let mut consumer = test.consumer().await;
    consumer.providers().await.expect("answered meanwhile");
    assert_eq!(test.session_count_of(BROWSER_LIKE), 0);
    check.0.open();
    let welcome = provider.expect_message().await;
    assert_eq!(welcome["result"]["session"]["role"], "provider");
}

struct PanickingCheck;

impl ProviderProgramCheck for PanickingCheck {
    fn check(&self, _: &ProviderId, _: Option<PeerProgram>) -> Result<(), ProgramDoubt> {
        panic!("planted");
    }
}

#[tokio::test]
async fn a_check_that_fails_to_finish_refuses() {
    let test = start_checking(Arc::new(PanickingCheck));
    assert_refused(
        &test,
        BROWSER_LIKE,
        RefusalCategory::ProviderProgramUnrecognised,
    )
    .await;
}

fn signed_programs() -> Arc<SignedPrograms> {
    Arc::new(SignedPrograms {
        certificate: CertificateHash([7; 20]),
        programs: [(provider_id(BROWSER_LIKE), "tfii.test.program".to_owned())]
            .into_iter()
            .collect(),
    })
}

/// Asked of macOS itself: this test is signed ad hoc, as any program that
/// is not tfii's might be.
#[tokio::test]
async fn an_unsigned_peer_is_refused_by_a_signed_daemon() {
    let test = start_checking(signed_programs());
    assert_refused(
        &test,
        BROWSER_LIKE,
        RefusalCategory::ProviderProgramUnrecognised,
    )
    .await;
}

#[tokio::test]
async fn an_enabled_id_with_no_program_of_its_own_is_nobodys() {
    let test = start_checking(signed_programs());
    assert_refused(
        &test,
        OWNED_SINGLE,
        RefusalCategory::ProviderProgramUnrecognised,
    )
    .await;
}

/// A peer that ended before the kernel was asked, or after: no token, and a
/// token that names no process.
#[tokio::test]
async fn a_peer_gone_before_its_check_is_counted_as_gone() {
    for program in [None, Some(tfii_program_identity::macos::AuditToken([0; 8]))] {
        let test = start_daemon_checking(
            test_bounds(),
            ProviderPrograms::Checked(signed_programs()),
            Some(PeerRewrite {
                programs: [program].into(),
                ..PeerRewrite::default()
            }),
        );
        assert_refused(
            &test,
            BROWSER_LIKE,
            RefusalCategory::ConnectionClosedBeforeCheck,
        )
        .await;
    }
}

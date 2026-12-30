//! The composition root wires the daemon end to end, and nothing in the
//! daemon starts a process (WD2).
#![cfg(unix)]

use std::sync::Arc;

use tfii_client::{CallError, ClientError, ConsumerClient, DaemonEndpoint};
use tfii_protocol::generated::{ClientName, ListLimit, RefusalReason};
use tfii_provider_contract::fixtures::{ScratchDirectory, provided_thing, provider_hello};
use tfii_provider_contract::provider_double::{ProviderDouble, ProviderDoubleScript};
use tfii_provider_contract::waits::within_backstop;
use tfiid::{
    BROWSER_BRIDGE_PROVIDER_ID, OWNED_PROVIDERS, compose, in_memory_configuration,
    owned_provider_table,
};
use tfiid_ipc::configuration::ProviderLifecycle;
use tfiid_ipc::events::QuietEventLog;
use tfiid_ipc::peer::current_user;
use tfiid_ipc::provider_program::ProviderPrograms;

#[tokio::test]
async fn the_composed_daemon_serves_an_enabled_provider_and_a_consumer_over_its_socket() {
    let scratch = ScratchDirectory::new();
    let endpoint = DaemonEndpoint::for_home_directory(scratch.path()).expect("short");
    let user = current_user().expect("own user");
    let (daemon, listener) = compose(
        &endpoint,
        user,
        ProviderPrograms::AnyOfTheUser,
        Arc::new(QuietEventLog),
    )
    .await
    .expect("composes");
    let daemon = Arc::new(daemon);
    let serving_daemon = Arc::clone(&daemon);
    let serving = tokio::spawn(async move { serving_daemon.serve(listener).await });
    let _bridge = ProviderDouble::start(
        &endpoint,
        ProviderDoubleScript::new(
            provider_hello(BROWSER_BRIDGE_PROVIDER_ID, "Firefox"),
            vec![provided_thing("tab-1", "A tab")],
        ),
    )
    .await
    .expect("the browser bridge is enabled");
    let mut consumer =
        ConsumerClient::connect(&endpoint, ClientName::try_from("test").expect("short"))
            .await
            .expect("a consumer");
    within_backstop("the provider's snapshot", async {
        loop {
            let changed = daemon.changed();
            if daemon
                .live_sessions()
                .iter()
                .any(|live| live.thing_count == 1)
            {
                return;
            }
            changed.await;
        }
    })
    .await;
    let (things, _) = consumer
        .list(ListLimit::new_const(10), None)
        .await
        .expect("listed");
    assert_eq!(things.len(), 1);
    assert_eq!(things[0].details.title.as_str(), "A tab");
    let refused = ProviderDouble::start(
        &endpoint,
        ProviderDoubleScript::new(provider_hello("not-enabled", "Anything"), Vec::new()),
    )
    .await;
    assert!(matches!(
        refused,
        Err(ClientError::Hello(CallError::Refused {
            reason: Some(RefusalReason::ProviderNotEnabled),
            ..
        }))
    ));
    serving.abort();
}

#[test]
fn every_built_in_owned_provider_is_enabled_and_runs_as_a_single_instance() {
    let table = owned_provider_table();
    let configuration = in_memory_configuration();
    for (provider_id, _) in OWNED_PROVIDERS {
        let provider_id =
            tfii_protocol::generated::ProviderId::try_from(provider_id).expect("short");
        assert!(configuration.is_enabled(&provider_id));
        assert_eq!(
            table.lifecycle_of(&provider_id),
            ProviderLifecycle::OwnedSingleInstance
        );
    }
    let bridge =
        tfii_protocol::generated::ProviderId::try_from(BROWSER_BRIDGE_PROVIDER_ID).expect("short");
    assert!(configuration.is_enabled(&bridge));
    assert_eq!(
        table.lifecycle_of(&bridge),
        ProviderLifecycle::OwnedByAnotherApplication
    );
}

/// Every phrase by which Rust code starts another process.
const PROCESS_STARTING_PHRASES: [&str; 6] = [
    "process::Command",
    "Command::new",
    "tokio::process",
    "posix_spawn",
    "fork(",
    "execv",
];

fn rust_sources_under(directory: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("readable") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            rust_sources_under(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn neither_the_daemon_nor_its_transport_ever_starts_a_process() {
    let package = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sources = Vec::new();
    rust_sources_under(&package.join("src"), &mut sources);
    rust_sources_under(&package.join("crates/ipc/src"), &mut sources);
    assert!(sources.len() > 5, "the scan found the sources");
    for source in sources {
        let text = std::fs::read_to_string(&source).expect("readable");
        for phrase in PROCESS_STARTING_PHRASES {
            assert!(
                !text.contains(phrase),
                "{} contains {phrase}",
                source.display()
            );
        }
    }
}

#[test]
fn the_start_line_is_one_json_object_naming_the_version_and_configuration_seam() {
    let line = tfiid::started_line(&ProviderPrograms::AnyOfTheUser);
    assert!(!line.contains('\n'));
    let written: serde_json::Value = serde_json::from_str(&line).expect("one JSON object");
    assert_eq!(written["event"], "daemon_started");
    assert!(written.get("socket_path").is_none());
    assert_eq!(
        written["protocol"],
        serde_json::json!({"major":0,"minor":3})
    );
    assert_eq!(
        written["configuration"],
        "in_memory_seam_pending_section_15"
    );
    assert_eq!(written["provider_programs"], "any_of_the_user");
}

/// This test's own executable is a development build, as the daemon a
/// contributor builds is.
#[cfg(target_os = "macos")]
#[test]
fn a_daemon_without_a_certificate_asks_no_provider_what_it_is() {
    let programs = tfiid::provider_programs().expect("its own signature is readable");
    assert!(matches!(programs, ProviderPrograms::AnyOfTheUser));
}

#[cfg(target_os = "macos")]
#[test]
fn a_daemon_with_a_certificate_checks_a_program_for_every_provider_it_enables() {
    use tfii_program_identity::{CertificateHash, OwnSignature};
    let programs =
        tfiid::provider_programs_for(OwnSignature::Certificate(CertificateHash([7; 20])));
    assert!(matches!(programs, ProviderPrograms::Checked(_)));
    assert!(tfiid::started_line(&programs).contains("\"provider_programs\":\"signature_checked\""));
    let enabled: Vec<String> = in_memory_configuration()
        .enabled_providers()
        .map(|provider_id| provider_id.to_string())
        .collect();
    let mut with_a_program =
        tfiid::PROVIDER_SIGNING_IDENTIFIERS.map(|(provider_id, _)| provider_id);
    with_a_program.sort_unstable();
    assert_eq!(enabled, with_a_program);
}

/// The names the assembly signs with, read by running the packaging
/// scripts' own function, so a program renamed there cannot lock its
/// provider out.
#[cfg(target_os = "macos")]
#[test]
fn each_provider_is_known_by_the_identifier_the_assembly_signs_its_program_with() {
    let library = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packaging/macos/packaging-library.sh");
    let printed = std::process::Command::new("/bin/sh")
        .args([
            "-euc",
            ". \"$1\"; identifier_for_executable \"$provider_executable\"; \
             identifier_for_executable \"$native_host_executable\"",
            "sh",
        ])
        .arg(library)
        .output()
        .expect("sh runs");
    assert!(printed.status.success());
    let signed_with = String::from_utf8(printed.stdout).expect("text");
    let expected = tfiid::PROVIDER_SIGNING_IDENTIFIERS.map(|(_, identifier)| identifier);
    assert_eq!(signed_with.lines().collect::<Vec<_>>(), expected);
}

#[test]
fn each_start_failure_is_one_json_object_with_its_category() {
    let failures = [
        (
            tfiid::StartError::Bind(tfiid_ipc::transport::BindError::DaemonAlreadyListening),
            "daemon_already_listening",
        ),
        (
            tfiid::StartError::Bind(tfiid_ipc::transport::BindError::LockPathTaken),
            "lock_path_taken",
        ),
        (
            tfiid::StartError::Bind(tfiid_ipc::transport::BindError::DirectoryNotPrivate {
                mode: 0o755,
            }),
            "directory_not_private",
        ),
        (tfiid::StartError::UserUnknown, "user_unknown"),
        (
            tfiid::StartError::OwnSignatureUnreadable,
            "own_signature_unreadable",
        ),
        (tfiid::StartError::EndpointUnknown, "endpoint_unknown"),
        (tfiid::StartError::RuntimeUnavailable, "runtime_unavailable"),
    ];
    for (failure, category) in failures {
        let line = tfiid::start_failed_line(&failure);
        let written: serde_json::Value = serde_json::from_str(&line).expect("one JSON object");
        assert_eq!(written["event"], "daemon_start_failed");
        assert_eq!(written["category"], category);
    }
}

/// Section 21: no start line carries a path, even when the OS put one in
/// its error. The started line takes no endpoint, so it cannot name one.
#[test]
fn no_start_line_carries_a_path_even_one_the_os_gave() {
    let planted_home = "/Users/planted-home-name";
    let mut lines = vec![tfiid::started_line(&ProviderPrograms::AnyOfTheUser)];
    for os_error in [
        std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("{planted_home}/.tfii: permission denied"),
        ),
        std::io::Error::other(format!("cannot open {planted_home}/.tfii/tfiid.lock")),
    ] {
        lines.push(tfiid::start_failed_line(&tfiid::StartError::Bind(
            tfiid_ipc::transport::BindError::Io(os_error),
        )));
    }
    for line in lines {
        assert!(!line.contains(planted_home), "a start line carries a path");
        assert!(
            !line.contains("planted-home-name"),
            "a start line carries a path"
        );
    }
}

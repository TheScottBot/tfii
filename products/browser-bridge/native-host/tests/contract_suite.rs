//! The native host passes the provider contract suite (WE8, section 5).
//!
//! The suite starts a provider against a daemon double. Here the provider is
//! the host's relay with a scripted extension behind it: the extension
//! speaks the provider protocol through the client library, its lines
//! become native messages on the way to the host and back, and the host
//! relays them to the double exactly as it relays a browser's. The real
//! extension's behaviour is tested in TypeScript against a fake browser.
//!
//! The daemon double listens on a Unix domain socket, so this runs on Unix
//! until the Windows transport of WD15 exists.
#![cfg(unix)]

use std::future::Future;
use std::pin::Pin;

use tfii_browser_native_host::bridge_values::BridgeValues;
use tfii_browser_native_host::native_messaging::{FrameRead, read_frame, write_frame};
use tfii_browser_native_host::relay::{RelaySettings, relay};
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::transport::connect;
use tfii_client::{DaemonEndpoint, ProviderClient, ProviderHello};
use tfii_protocol::generated::{
    Continuity, DisplayName, FocusOutcome, InstanceLabel, Kind, KindDeclaration, LocalId,
    ProviderId, ProviderStatus,
};
use tfii_provider_contract::fixtures::{ScratchDirectory, local_id, provided_thing_of_kind};
use tfii_provider_contract::suite::{
    CheckVerdict, ProviderUnderTest, run_provider_contract_suite_in_held_time,
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::sync::Notify;

/// Room in each in memory pipe; any one message of this test fits.
const PIPE_BYTES: usize = 1 << 16;

/// The browser's process id the relay adds to windows in this test.
const BROWSER_PROCESS_ID: u32 = 4242;

fn values() -> BridgeValues {
    BridgeValues::built_in().expect("valid")
}

fn checked<Value: TryFrom<String>>(text: &str) -> Value {
    Value::try_from(text.to_owned()).unwrap_or_else(|_| panic!("{text} is within its bound"))
}

fn scripted_hello() -> ProviderHello {
    let bridge = values();
    let declaration = |kind: &str, display_name: &str| KindDeclaration {
        continuity: Continuity::Session,
        display_name: Some(checked::<DisplayName>(display_name)),
        kind: checked::<Kind>(kind),
    };
    ProviderHello {
        provider_id: checked::<ProviderId>(&bridge.provider_id),
        display_name: checked::<DisplayName>(&bridge.provider_display_name),
        instance_label: checked::<InstanceLabel>("Scripted"),
        kinds: vec![
            declaration(&bridge.window_kind, &bridge.window_kind_display_name),
            declaration(&bridge.tab_kind, &bridge.tab_kind_display_name),
        ],
        can_focus: true,
    }
}

/// A correct extension: hello, a snapshot of one window and its tab, a
/// healthy status, then focus answers until the connection ends.
async fn scripted_extension(line_side: DuplexStream) {
    let bridge = values();
    let Ok(mut client) = ProviderClient::over_stream(line_side, &scripted_hello()).await else {
        // A refused hello: the extension says nothing more, and its side of
        // the pipe closes as this returns.
        return;
    };
    let window = provided_thing_of_kind("window-1", "A window", &bridge.window_kind);
    let mut tab = provided_thing_of_kind("tab-2", "A tab", &bridge.tab_kind);
    tab.parent_local_id = Some(local_id("window-1"));
    let reported: Vec<LocalId> = vec![window.local_id.clone(), tab.local_id.clone()];
    if client.send_snapshot(vec![window, tab]).await.is_err()
        || client.send_status(ProviderStatus::Healthy).await.is_err()
    {
        return;
    }
    while let Some(request) = client.next_focus_request().await {
        let outcome = if reported.contains(&request.local_id) {
            FocusOutcome::Focused
        } else {
            FocusOutcome::NotFound
        };
        if client.answer_focus(&request, outcome).await.is_err() {
            return;
        }
    }
}

/// Turns the extension's lines into native messages towards the host, and
/// the host's native messages back into lines, as the browser carries them.
async fn carry_as_native_messages(line_side: DuplexStream, frame_side: DuplexStream) {
    let maximum_bytes = values().maximum_native_message_bytes;
    let (line_reader, mut line_writer) = tokio::io::split(line_side);
    let (mut frame_reader, mut frame_writer) = tokio::io::split(frame_side);
    let towards_host = async move {
        let mut lines = BoundedLineReader::new(line_reader);
        while let Ok(LineRead::Line(line)) = lines.read_line().await {
            if write_frame(&mut frame_writer, &line, maximum_bytes)
                .await
                .is_err()
            {
                break;
            }
        }
        let _ = frame_writer.shutdown().await;
    };
    let towards_extension = async move {
        while let Ok(FrameRead::Message(mut payload)) =
            read_frame(&mut frame_reader, maximum_bytes).await
        {
            payload.push(b'\n');
            if line_writer.write_all(&payload).await.is_err() {
                break;
            }
        }
        let _ = line_writer.shutdown().await;
    };
    tokio::join!(towards_host, towards_extension);
}

async fn relay_until_either_side_ends(
    host_extension_end: impl AsyncRead + AsyncWrite + Unpin,
    daemon: impl AsyncRead + AsyncWrite + Unpin,
) {
    let bridge = values();
    let settings = RelaySettings {
        provider_id: bridge.provider_id,
        window_kind: bridge.window_kind,
        tab_kind: bridge.tab_kind,
        maximum_native_message_bytes: bridge.maximum_native_message_bytes,
        browser_process_id: Some(BROWSER_PROCESS_ID),
        welcome_deadline: std::time::Duration::from_millis(bridge.welcome_deadline_milliseconds),
    };
    let (extension_input, extension_output) = tokio::io::split(host_extension_end);
    relay(extension_input, extension_output, daemon, &settings).await;
}

struct RelayedScriptedExtension;

impl ProviderUnderTest for RelayedScriptedExtension {
    fn start(&self, endpoint: DaemonEndpoint) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(async move {
            let Ok(daemon) = connect(&endpoint).await else {
                return;
            };
            let (extension_line_side, carrier_line_side) = tokio::io::duplex(PIPE_BYTES);
            let (carrier_frame_side, host_extension_end) = tokio::io::duplex(PIPE_BYTES);
            let extension = tokio::spawn(scripted_extension(extension_line_side));
            let carrier = tokio::spawn(carry_as_native_messages(
                carrier_line_side,
                carrier_frame_side,
            ));
            relay_until_either_side_ends(host_extension_end, daemon).await;
            // The browser closes the port when the host ends.
            extension.abort();
            carrier.abort();
        })
    }
}

#[tokio::test(start_paused = true)]
async fn the_native_host_passes_every_check_of_the_provider_contract_suite() {
    let scratch = ScratchDirectory::new();
    // The scripted extension never falls silent, so the clock never moves.
    let report = run_provider_contract_suite_in_held_time(
        &RelayedScriptedExtension,
        scratch.path(),
        &Notify::new(),
    )
    .await;
    let not_passed: Vec<(&str, &CheckVerdict)> = report
        .results
        .iter()
        .filter(|result| result.verdict != CheckVerdict::Passed)
        .map(|result| (result.check, &result.verdict))
        .collect();
    assert_eq!(not_passed, Vec::new());
    assert_eq!(report.results.len(), 13);
}

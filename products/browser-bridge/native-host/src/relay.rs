//! The relay between one extension connection and one daemon session
//! (section 10). The extension is the provider: it says hello, reports
//! snapshots and changes, reports its status and answers focus requests,
//! all as tfii protocol messages. The host decodes each with the bounded
//! codec, lets through only what a provider may send, and writes it to the
//! daemon as a line. From the daemon it lets through only the answer to the
//! hello and then focus requests, each as a native message, and it waits for
//! that answer only until the welcome deadline. Beside them, the host sends
//! the extension one message of its own: the settings from the
//! configuration file, first and again whenever they change
//! (`bridge_settings`).
//!
//! The extension's messages cross a trust boundary (section 22): a page can
//! set any title, and the extension cannot know which process it runs in. So
//! the hello must declare exactly the bridge's two kinds, every Thing must be
//! of one of them, and the host decides every anchor the associator matches
//! on: none on a tab, and on a window the browser's process id, with the
//! extension's bounds kept only beside it, since the process id is what
//! stops those bounds matching another application's window.
//!
//! Anything else ends the relay, logged by category: the extension is ours,
//! so a message outside the contract is a defect to report, never to pass on
//! or drop quietly (datum 0.15). The browser then sees the port close, and
//! the extension connects again later as a new session.

use tfii_client::contract_values::WRITE_TIMEOUT;
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_protocol::bounded::BoundedVec;
use tfii_protocol::codec::{ProtocolMessage, decode_line, encode_line};
use tfii_protocol::generated::{
    Anchors, Continuity, HelloParams, Notification, ProvidedThing, ProviderChange, Request,
    Response, ResultBody,
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Mutex, watch};

use crate::bridge_settings::{BridgeSettings, SettingsChannel};
use crate::native_messaging::{FrameRead, read_frame, write_frame};

/// What the relay needs to know beyond its streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelaySettings {
    /// The only provider id the extension may say hello with.
    pub provider_id: String,
    /// The kind whose Things get the process id anchor.
    pub window_kind: String,
    /// The bridge's other kind, its tabs.
    pub tab_kind: String,
    /// The bound on one native message, in both directions.
    pub maximum_native_message_bytes: usize,
    /// The browser's process id, the host's parent, when known. Any process
    /// id the extension supplies is replaced by this one, or removed when
    /// this is unknown: the extension cannot know it, so whatever it sends is
    /// not trusted.
    pub browser_process_id: Option<u32>,
    /// How long the relay waits, from its start, for the daemon's answer to
    /// the hello.
    pub welcome_deadline: std::time::Duration,
}

/// Why the relay ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayEnd {
    /// The browser closed the port: the extension disconnected, or the
    /// browser is quitting.
    ExtensionClosed,
    /// The extension said goodbye, which was passed on.
    ExtensionSaidGoodbye,
    /// The daemon closed the session.
    DaemonClosed,
    /// The daemon refused the hello; the refusal was passed on.
    HelloRefused,
    /// A frame from the extension was past the bound or cut short.
    ExtensionFrameRefused(&'static str),
    /// A message from the extension broke the codec or the provider role.
    ExtensionMessageRefused(&'static str),
    /// A line from the daemon that a provider never receives, or one too
    /// large for a native message.
    DaemonMessageRefused(&'static str),
    /// Writing to the browser failed or timed out.
    ExtensionWriteFailed,
    /// Writing to the daemon failed or timed out.
    DaemonWriteFailed,
    /// The daemon did not answer the hello within the welcome deadline.
    WelcomeTimedOut,
}

impl RelayEnd {
    /// The category logged for it.
    #[must_use]
    pub fn category(self) -> &'static str {
        match self {
            Self::ExtensionClosed => "extension_closed",
            Self::ExtensionSaidGoodbye => "extension_said_goodbye",
            Self::DaemonClosed => "daemon_closed",
            Self::HelloRefused => "hello_refused",
            Self::ExtensionFrameRefused(category)
            | Self::ExtensionMessageRefused(category)
            | Self::DaemonMessageRefused(category) => category,
            Self::ExtensionWriteFailed => "extension_write_failed",
            Self::DaemonWriteFailed => "daemon_write_failed",
            Self::WelcomeTimedOut => "welcome_timed_out",
        }
    }

    /// Whether the relay ended as sessions normally do, rather than on a
    /// fault on either side.
    #[must_use]
    pub fn is_orderly(self) -> bool {
        matches!(
            self,
            Self::ExtensionClosed | Self::ExtensionSaidGoodbye | Self::DaemonClosed
        )
    }
}

/// Relays until either side ends, then returns why. Dropping the daemon
/// stream on return closes the session, and the daemon removes its Things.
pub async fn relay<ExtensionInput, ExtensionOutput, DaemonStream>(
    extension_input: ExtensionInput,
    extension_output: ExtensionOutput,
    daemon_stream: DaemonStream,
    settings: &RelaySettings,
) -> RelayEnd
where
    ExtensionInput: AsyncRead + Unpin,
    ExtensionOutput: AsyncWrite + Unpin,
    DaemonStream: AsyncRead + AsyncWrite + Unpin,
{
    relay_beside(
        extension_input,
        extension_output,
        daemon_stream,
        settings,
        None,
    )
    .await
}

/// The settings the host gives the extension, and how their message is
/// named and versioned.
pub struct SettingsFeed {
    pub channel: SettingsChannel,
    pub settings: watch::Receiver<BridgeSettings>,
}

/// Relays as [`relay`] does, and also sends the extension the settings in
/// force at once, before anything from the daemon can arrive, and again
/// whenever they change.
pub async fn relay_with_settings<ExtensionInput, ExtensionOutput, DaemonStream>(
    extension_input: ExtensionInput,
    extension_output: ExtensionOutput,
    daemon_stream: DaemonStream,
    settings: &RelaySettings,
    feed: SettingsFeed,
) -> RelayEnd
where
    ExtensionInput: AsyncRead + Unpin,
    ExtensionOutput: AsyncWrite + Unpin,
    DaemonStream: AsyncRead + AsyncWrite + Unpin,
{
    relay_beside(
        extension_input,
        extension_output,
        daemon_stream,
        settings,
        Some(feed),
    )
    .await
}

async fn relay_beside<ExtensionInput, ExtensionOutput, DaemonStream>(
    extension_input: ExtensionInput,
    extension_output: ExtensionOutput,
    daemon_stream: DaemonStream,
    settings: &RelaySettings,
    feed: Option<SettingsFeed>,
) -> RelayEnd
where
    ExtensionInput: AsyncRead + Unpin,
    ExtensionOutput: AsyncWrite + Unpin,
    DaemonStream: AsyncRead + AsyncWrite + Unpin,
{
    let (daemon_input, daemon_output) = tokio::io::split(daemon_stream);
    // The daemon's answers and the host's settings both go to the
    // extension, each frame whole, one writer at a time.
    let extension_output = Mutex::new(extension_output);
    let towards_daemon = relay_extension_to_daemon(extension_input, daemon_output, settings);
    let towards_extension = relay_daemon_to_extension(daemon_input, &extension_output, settings);
    let settings_to_extension = async {
        match feed {
            Some(feed) => send_settings(feed, &extension_output, settings).await,
            None => std::future::pending().await,
        }
    };
    // Whichever direction ends first ends the relay; the others are dropped
    // part way, which is safe because nothing of them survives it. The
    // settings are polled first, so the extension has them before anything
    // the daemon sends.
    tokio::select! {
        biased;
        relay_end = settings_to_extension => relay_end,
        relay_end = towards_daemon => relay_end,
        relay_end = towards_extension => relay_end,
    }
}

/// Sends the settings in force, then again each time they change. Ends
/// only when writing to the extension fails; when the settings can no
/// longer change, it waits for the relay to end otherwise.
async fn send_settings<ExtensionOutput: AsyncWrite + Unpin>(
    mut feed: SettingsFeed,
    extension_output: &Mutex<ExtensionOutput>,
    settings: &RelaySettings,
) -> RelayEnd {
    loop {
        let payload = feed.settings.borrow_and_update().message(&feed.channel);
        if write_to_extension(extension_output, &payload, settings)
            .await
            .is_err()
        {
            return RelayEnd::ExtensionWriteFailed;
        }
        if feed.settings.changed().await.is_err() {
            return std::future::pending().await;
        }
    }
}

/// Writes one native message to the extension, within the write timeout.
async fn write_to_extension<ExtensionOutput: AsyncWrite + Unpin>(
    extension_output: &Mutex<ExtensionOutput>,
    payload: &[u8],
    settings: &RelaySettings,
) -> Result<(), ()> {
    let mut extension_output = extension_output.lock().await;
    let written = tokio::time::timeout(
        WRITE_TIMEOUT,
        write_frame(
            &mut *extension_output,
            payload,
            settings.maximum_native_message_bytes,
        ),
    )
    .await;
    if matches!(written, Ok(Ok(()))) {
        Ok(())
    } else {
        Err(())
    }
}

async fn relay_extension_to_daemon<ExtensionInput, DaemonOutput>(
    mut extension_input: ExtensionInput,
    mut daemon_output: DaemonOutput,
    settings: &RelaySettings,
) -> RelayEnd
where
    ExtensionInput: AsyncRead + Unpin,
    DaemonOutput: AsyncWrite + Unpin,
{
    let mut hello_sent = false;
    loop {
        let payload =
            match read_frame(&mut extension_input, settings.maximum_native_message_bytes).await {
                Ok(FrameRead::Message(payload)) => payload,
                Ok(FrameRead::End) => return RelayEnd::ExtensionClosed,
                Ok(FrameRead::Oversized { .. }) => {
                    return RelayEnd::ExtensionFrameRefused("extension_frame_oversized");
                }
                Ok(FrameRead::Truncated) => {
                    return RelayEnd::ExtensionFrameRefused("extension_frame_truncated");
                }
                Err(_) => return RelayEnd::ExtensionFrameRefused("extension_read_failed"),
            };
        let Ok(message) = decode_line(&payload) else {
            return RelayEnd::ExtensionMessageRefused("undecodable_message");
        };
        let checked = if hello_sent {
            check_provider_message(message, settings)
        } else {
            check_provider_hello(message, settings)
        };
        let message = match checked {
            Ok(message) => message,
            Err(category) => return RelayEnd::ExtensionMessageRefused(category),
        };
        hello_sent = true;
        let is_goodbye = matches!(
            message,
            ProtocolMessage::Notification(Notification::Goodbye { .. })
        );
        let Ok(line) = encode_line(&message) else {
            return RelayEnd::DaemonWriteFailed;
        };
        let written = tokio::time::timeout(
            WRITE_TIMEOUT,
            write_all_and_flush(&mut daemon_output, &line),
        )
        .await;
        if !matches!(written, Ok(Ok(()))) {
            return RelayEnd::DaemonWriteFailed;
        }
        if is_goodbye {
            // The goodbye is the session's last message (section 5).
            let _ = daemon_output.shutdown().await;
            return RelayEnd::ExtensionSaidGoodbye;
        }
    }
}

async fn write_all_and_flush<Writer: AsyncWrite + Unpin>(
    writer: &mut Writer,
    bytes: &[u8],
) -> std::io::Result<()> {
    writer.write_all(bytes).await?;
    writer.flush().await
}

/// The first message: a provider hello for the bridge's own provider id.
/// Saying hello as a consumer would let a page's extension read the whole
/// registry, and naming another provider would let it pose as one.
fn check_provider_hello(
    message: ProtocolMessage,
    settings: &RelaySettings,
) -> Result<ProtocolMessage, &'static str> {
    let ProtocolMessage::Request(Request::Hello { params, .. }) = &message else {
        return Err("hello_not_first");
    };
    let HelloParams::Provider {
        provider_id, kinds, ..
    } = params
    else {
        return Err("hello_not_a_provider");
    };
    if **provider_id != settings.provider_id {
        return Err("hello_for_another_provider");
    }
    // Exactly the window kind and the tab kind, each once and each for the
    // session, in either order.
    let declares = |kind: &str| {
        kinds
            .iter()
            .filter(|declaration| {
                *declaration.kind == *kind && declaration.continuity == Continuity::Session
            })
            .count()
            == 1
    };
    if kinds.len() != 2 || !declares(&settings.window_kind) || !declares(&settings.tab_kind) {
        return Err("hello_kinds_not_the_bridges");
    }
    Ok(message)
}

/// Every later message: what a provider sends (section 5), with the
/// browser's process id set on each window.
fn check_provider_message(
    message: ProtocolMessage,
    settings: &RelaySettings,
) -> Result<ProtocolMessage, &'static str> {
    match message {
        ProtocolMessage::Request(Request::Hello { .. }) => Err("second_hello"),
        ProtocolMessage::Notification(Notification::ProviderSnapshot {
            jsonrpc,
            mut params,
        }) => {
            params.things = anchored_things(params.things, settings)?;
            Ok(ProtocolMessage::Notification(
                Notification::ProviderSnapshot { jsonrpc, params },
            ))
        }
        ProtocolMessage::Notification(Notification::ProviderChanges {
            jsonrpc,
            mut params,
        }) => {
            let changes = params
                .changes
                .into_vec()
                .into_iter()
                .map(|change| {
                    Ok(match change {
                        ProviderChange::Added { thing } => ProviderChange::Added {
                            thing: anchored_thing(thing, settings)?,
                        },
                        ProviderChange::Changed { thing } => ProviderChange::Changed {
                            thing: anchored_thing(thing, settings)?,
                        },
                        removed @ ProviderChange::Removed { .. } => removed,
                    })
                })
                .collect::<Result<Vec<_>, &'static str>>()?;
            params.changes = same_bound(changes);
            Ok(ProtocolMessage::Notification(
                Notification::ProviderChanges { jsonrpc, params },
            ))
        }
        // A status, a goodbye, or the answer to a focus request.
        message @ (ProtocolMessage::Notification(
            Notification::ProviderStatus { .. } | Notification::Goodbye { .. },
        )
        | ProtocolMessage::Response(Response::Success {
            result: ResultBody::ProviderFocus { .. },
            ..
        })) => Ok(message),
        _ => Err("not_a_provider_message"),
    }
}

fn anchored_things<const MAXIMUM: usize>(
    things: BoundedVec<ProvidedThing, MAXIMUM>,
    settings: &RelaySettings,
) -> Result<BoundedVec<ProvidedThing, MAXIMUM>, &'static str> {
    Ok(same_bound(
        things
            .into_vec()
            .into_iter()
            .map(|thing| anchored_thing(thing, settings))
            .collect::<Result<Vec<_>, &'static str>>()?,
    ))
}

/// A list rebuilt from one of the same bound, with as many values.
fn same_bound<Element, const MAXIMUM: usize>(values: Vec<Element>) -> BoundedVec<Element, MAXIMUM> {
    BoundedVec::new(values)
        .unwrap_or_else(|| unreachable!("mapping a bounded list keeps its length"))
}

/// Refuses a Thing of any kind but the bridge's, and sets its anchors as
/// the host decides them: none on a tab; on a window, the browser's process
/// id when known, and the extension's bounds only beside it. Every other
/// anchor the extension sent, a window number or title, is dropped.
fn anchored_thing(
    mut thing: ProvidedThing,
    settings: &RelaySettings,
) -> Result<ProvidedThing, &'static str> {
    let kind: &str = &thing.details.kind;
    if kind == settings.tab_kind {
        thing.details.anchors = None;
        return Ok(thing);
    }
    if kind != settings.window_kind {
        return Err("thing_of_another_kind");
    }
    let process_id = settings
        .browser_process_id
        .and_then(|process_id| tfii_protocol::bounded::BoundedInteger::new(i64::from(process_id)));
    thing.details.anchors = process_id.map(|process_id| Anchors {
        bounds: thing
            .details
            .anchors
            .take()
            .and_then(|extension_anchors| extension_anchors.bounds),
        process_id: Some(process_id),
        window_number: None,
        window_title: None,
    });
    Ok(thing)
}

async fn relay_daemon_to_extension<DaemonInput, ExtensionOutput>(
    daemon_input: DaemonInput,
    extension_output: &Mutex<ExtensionOutput>,
    settings: &RelaySettings,
) -> RelayEnd
where
    DaemonInput: AsyncRead + Unpin,
    ExtensionOutput: AsyncWrite + Unpin,
{
    let mut daemon_lines = BoundedLineReader::new(daemon_input);
    let mut answered_hello = false;
    let welcome_due = tokio::time::Instant::now() + settings.welcome_deadline;
    loop {
        let read = if answered_hello {
            daemon_lines.read_line().await
        } else {
            let Ok(read) = tokio::time::timeout_at(welcome_due, daemon_lines.read_line()).await
            else {
                return RelayEnd::WelcomeTimedOut;
            };
            read
        };
        let line = match read {
            Ok(LineRead::Line(line)) => line,
            Ok(LineRead::End) | Err(_) => return RelayEnd::DaemonClosed,
            Ok(LineRead::Oversized) => {
                return RelayEnd::DaemonMessageRefused("daemon_line_oversized");
            }
        };
        let Ok(message) = decode_line(&line) else {
            return RelayEnd::DaemonMessageRefused("undecodable_daemon_message");
        };
        let refused_hello = match &message {
            ProtocolMessage::Response(Response::Failure { .. }) if !answered_hello => true,
            ProtocolMessage::Response(Response::Success {
                result: ResultBody::Hello { .. },
                ..
            }) if !answered_hello => false,
            ProtocolMessage::Request(Request::ProviderFocus { .. }) if answered_hello => false,
            _ => return RelayEnd::DaemonMessageRefused("not_for_a_provider"),
        };
        answered_hello = true;
        let Ok(encoded) = encode_line(&message) else {
            return RelayEnd::DaemonMessageRefused("undecodable_daemon_message");
        };
        let payload = encoded.strip_suffix(b"\n").unwrap_or(&encoded);
        if payload.len() > settings.maximum_native_message_bytes {
            return RelayEnd::DaemonMessageRefused("daemon_message_past_native_bound");
        }
        if write_to_extension(extension_output, payload, settings)
            .await
            .is_err()
        {
            return RelayEnd::ExtensionWriteFailed;
        }
        if refused_hello {
            return RelayEnd::HelloRefused;
        }
    }
}

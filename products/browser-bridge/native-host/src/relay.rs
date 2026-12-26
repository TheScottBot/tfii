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
//! The daemon may not be there yet. Until it is, the relay goes on reading
//! the extension, so a port the browser closes ends it at once. What the
//! extension says meanwhile, its hello, is checked as ever and held, within
//! the bound of one native message, and is the first thing the daemon gets.
//! The settings do not wait for the daemon.
//!
//! Anything else ends the relay, logged by category: the extension is ours,
//! so a message outside the contract is a defect to report, never to pass on
//! or drop quietly (datum 0.15). The browser then sees the port close, and
//! the extension connects again later as a new session.

use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use tfii_client::contract_values::WRITE_TIMEOUT;
use tfii_client::daemon_wait::connect_waiting;
use tfii_client::framing::{BoundedLineReader, LineRead};
use tfii_client::transport::ConnectError;
use tfii_client::{DaemonEndpoint, DaemonWait};
use tfii_protocol::bounded::BoundedVec;
use tfii_protocol::codec::{ProtocolMessage, decode_line, encode_line};
use tfii_protocol::generated::{
    Anchors, Continuity, HelloParams, Notification, ProvidedThing, ProviderChange, Request,
    Response, ResultBody,
};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Mutex, watch};

use crate::bridge_settings::{BridgeSettings, SettingsChannel};
use crate::native_messaging::{FrameRead, FrameReader, write_frame};

/// How the host waits for the daemon: for as long as the browser keeps the
/// port open. The extension closes it when no welcome has come within its
/// own deadline of 10 seconds, so the host needs no end of its own.
///
/// On macOS the daemon is met by the change its socket makes on the disk,
/// and these are only the looks behind that, as the window provider has
/// them. Windows does not say when a pipe is made, so there the pauses are
/// how the daemon is met, at most a second late.
pub const DAEMON_WAIT: DaemonWait = DaemonWait {
    first_pause: if cfg!(target_os = "macos") {
        Duration::from_secs(5)
    } else {
        Duration::from_millis(50)
    },
    longest_pause: if cfg!(target_os = "macos") {
        Duration::from_secs(5)
    } else {
        Duration::from_secs(1)
    },
    give_up_after: Duration::MAX,
};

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
    /// How long the relay waits, from when the daemon was connected, for its
    /// answer to the hello.
    pub welcome_deadline: Duration,
}

/// Why the relay ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayEnd {
    /// The browser closed the port: the extension disconnected, or the
    /// browser is quitting.
    ExtensionClosed,
    /// The browser closed the port while no daemon was listening yet.
    ExtensionClosedBeforeDaemon,
    /// The extension said goodbye, which was passed on if the daemon was
    /// there.
    ExtensionSaidGoodbye,
    /// The daemon closed the session.
    DaemonClosed,
    /// The daemon could not be connected to, for a reason waiting does not
    /// mend.
    DaemonUnreachable(&'static str),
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
            Self::ExtensionClosedBeforeDaemon => "extension_closed_before_daemon",
            Self::ExtensionSaidGoodbye => "extension_said_goodbye",
            Self::DaemonClosed => "daemon_closed",
            Self::HelloRefused => "hello_refused",
            Self::DaemonUnreachable(category)
            | Self::ExtensionFrameRefused(category)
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
            Self::ExtensionClosed
                | Self::ExtensionClosedBeforeDaemon
                | Self::ExtensionSaidGoodbye
                | Self::DaemonClosed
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
        std::future::ready(Ok(daemon_stream)),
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

/// Relays as [`relay_with_settings`] does, with the daemon at `endpoint`,
/// waiting for it as [`DAEMON_WAIT`] says. A wait that fails is reported by
/// why the relay ended, [`RelayEnd::DaemonUnreachable`].
pub async fn relay_to_daemon<ExtensionInput, ExtensionOutput>(
    extension_input: ExtensionInput,
    extension_output: ExtensionOutput,
    endpoint: &DaemonEndpoint,
    settings: &RelaySettings,
    feed: SettingsFeed,
) -> RelayEnd
where
    ExtensionInput: AsyncRead + Unpin,
    ExtensionOutput: AsyncWrite + Unpin,
{
    relay_with_settings(
        extension_input,
        extension_output,
        connect_waiting(endpoint, &DAEMON_WAIT, |_| {}),
        settings,
        feed,
    )
    .await
}

/// Relays as [`relay`] does, once `connecting` gives the daemon's stream,
/// and also sends the extension the settings in force at once, before the
/// daemon is there and before anything from it can arrive, and again
/// whenever they change. The browser closing the port ends it whether or not
/// the daemon has come.
pub async fn relay_with_settings<ExtensionInput, ExtensionOutput, DaemonStream>(
    extension_input: ExtensionInput,
    extension_output: ExtensionOutput,
    connecting: impl Future<Output = Result<DaemonStream, ConnectError>>,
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
        connecting,
        settings,
        Some(feed),
    )
    .await
}

async fn relay_beside<ExtensionInput, ExtensionOutput, DaemonStream>(
    extension_input: ExtensionInput,
    extension_output: ExtensionOutput,
    connecting: impl Future<Output = Result<DaemonStream, ConnectError>>,
    settings: &RelaySettings,
    feed: Option<SettingsFeed>,
) -> RelayEnd
where
    ExtensionInput: AsyncRead + Unpin,
    ExtensionOutput: AsyncWrite + Unpin,
    DaemonStream: AsyncRead + AsyncWrite + Unpin,
{
    // The daemon's answers and the host's settings both go to the
    // extension, each frame whole, one writer at a time.
    let extension_output = Mutex::new(extension_output);
    let settings_to_extension = async {
        match feed {
            Some(feed) => send_settings(feed, &extension_output, settings).await,
            None => std::future::pending().await,
        }
    };
    let session = async {
        let mut extension = ExtensionMessages::new(extension_input, settings);
        let (daemon_stream, held_lines) = match meet_daemon(&mut extension, connecting).await {
            Ok(met) => met,
            Err(relay_end) => return relay_end,
        };
        let (daemon_input, daemon_output) = tokio::io::split(daemon_stream);
        tokio::select! {
            biased;
            relay_end = relay_extension_to_daemon(extension, held_lines, daemon_output) => relay_end,
            relay_end = relay_daemon_to_extension(daemon_input, &extension_output, settings) => relay_end,
        }
    };
    // Whichever direction ends first ends the relay; the others are dropped
    // part way, which is safe because nothing of them survives it. The
    // settings are polled first, so the extension has them before anything
    // the daemon sends.
    tokio::select! {
        biased;
        relay_end = settings_to_extension => relay_end,
        relay_end = session => relay_end,
    }
}

/// Waits for the daemon's stream, reading the extension meanwhile. Gives the
/// stream and the lines held for it, or why the relay ended first.
async fn meet_daemon<ExtensionInput, DaemonStream>(
    extension: &mut ExtensionMessages<'_, ExtensionInput>,
    connecting: impl Future<Output = Result<DaemonStream, ConnectError>>,
) -> Result<(DaemonStream, Vec<u8>), RelayEnd>
where
    ExtensionInput: AsyncRead + Unpin,
{
    let mut connecting = pin!(connecting);
    let mut held_lines = Vec::new();
    loop {
        let message = tokio::select! {
            biased;
            connected = &mut connecting => {
                return match connected {
                    Ok(daemon_stream) => Ok((daemon_stream, held_lines)),
                    Err(error) => Err(RelayEnd::DaemonUnreachable(error.category())),
                };
            }
            message = extension.next() => message,
        };
        let message = message.map_err(|relay_end| match relay_end {
            RelayEnd::ExtensionClosed => RelayEnd::ExtensionClosedBeforeDaemon,
            other => other,
        })?;
        if message.is_goodbye {
            return Err(RelayEnd::ExtensionSaidGoodbye);
        }
        // The extension says only its hello before the welcome, so more than
        // this is a defect. Leaving it unread instead would hide the port's
        // closing behind it.
        let held_bytes = held_lines.len() + message.line.len();
        if !held_lines.is_empty() && held_bytes > extension.settings.maximum_native_message_bytes {
            return Err(RelayEnd::ExtensionMessageRefused("too_much_before_daemon"));
        }
        held_lines.extend(message.line);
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

/// The extension's messages, each checked and ready to send on.
struct ExtensionMessages<'settings, ExtensionInput> {
    frames: FrameReader<ExtensionInput>,
    settings: &'settings RelaySettings,
    hello_read: bool,
}

/// One message from the extension, as the daemon is to have it.
struct CheckedMessage {
    line: Vec<u8>,
    is_goodbye: bool,
}

impl<'settings, ExtensionInput: AsyncRead + Unpin> ExtensionMessages<'settings, ExtensionInput> {
    fn new(extension_input: ExtensionInput, settings: &'settings RelaySettings) -> Self {
        Self {
            frames: FrameReader::new(extension_input, settings.maximum_native_message_bytes),
            settings,
            hello_read: false,
        }
    }

    /// The next message, or why there is none. Cancel safe, as
    /// [`FrameReader::read_frame`] is.
    async fn next(&mut self) -> Result<CheckedMessage, RelayEnd> {
        let payload = match self.frames.read_frame().await {
            Ok(FrameRead::Message(payload)) => payload,
            Ok(FrameRead::End) => return Err(RelayEnd::ExtensionClosed),
            Ok(FrameRead::Oversized { .. }) => {
                return Err(RelayEnd::ExtensionFrameRefused("extension_frame_oversized"));
            }
            Ok(FrameRead::Truncated) => {
                return Err(RelayEnd::ExtensionFrameRefused("extension_frame_truncated"));
            }
            Err(_) => return Err(RelayEnd::ExtensionFrameRefused("extension_read_failed")),
        };
        let Ok(message) = decode_line(&payload) else {
            return Err(RelayEnd::ExtensionMessageRefused("undecodable_message"));
        };
        let message = if self.hello_read {
            check_provider_message(message, self.settings)
        } else {
            check_provider_hello(message, self.settings)
        }
        .map_err(RelayEnd::ExtensionMessageRefused)?;
        self.hello_read = true;
        let is_goodbye = matches!(
            message,
            ProtocolMessage::Notification(Notification::Goodbye { .. })
        );
        let line = encode_line(&message).map_err(|_| RelayEnd::DaemonWriteFailed)?;
        Ok(CheckedMessage { line, is_goodbye })
    }
}

/// Sends the daemon the lines held for it, then each message as it comes.
async fn relay_extension_to_daemon<ExtensionInput, DaemonOutput>(
    mut extension: ExtensionMessages<'_, ExtensionInput>,
    held_lines: Vec<u8>,
    mut daemon_output: DaemonOutput,
) -> RelayEnd
where
    ExtensionInput: AsyncRead + Unpin,
    DaemonOutput: AsyncWrite + Unpin,
{
    let mut message = CheckedMessage {
        line: held_lines,
        is_goodbye: false,
    };
    loop {
        let written = tokio::time::timeout(
            WRITE_TIMEOUT,
            write_all_and_flush(&mut daemon_output, &message.line),
        )
        .await;
        if !matches!(written, Ok(Ok(()))) {
            return RelayEnd::DaemonWriteFailed;
        }
        if message.is_goodbye {
            // The goodbye is the session's last message (section 5).
            let _ = daemon_output.shutdown().await;
            return RelayEnd::ExtensionSaidGoodbye;
        }
        message = match extension.next().await {
            Ok(message) => message,
            Err(relay_end) => return relay_end,
        };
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

#[cfg(test)]
mod tests {
    use super::{DAEMON_WAIT, Duration};
    use crate::bridge_values::BridgeValues;

    /// The extension closes the port at its deadline. A host that gave up
    /// first would send it back to its growing timer sooner, and one that
    /// looked no sooner could miss the daemon altogether.
    #[test]
    fn the_wait_outlasts_the_extensions_deadline_and_looks_within_it() {
        let values = BridgeValues::built_in().expect("valid");
        let deadline = Duration::from_millis(values.welcome_deadline_milliseconds);
        assert!(DAEMON_WAIT.give_up_after > deadline);
        assert!(DAEMON_WAIT.longest_pause < deadline);
    }
}

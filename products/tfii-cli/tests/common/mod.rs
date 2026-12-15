//! The doubles every command line test uses, held once (datum 0.7): a daemon
//! scripted per test that speaks the real protocol over an in memory stream
//! to the real client library, a connector that reaches nothing, a link
//! opener that records what it was asked to open, and the schema validator
//! the machine output is checked against.
#![allow(dead_code)]

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use tfii_cli::command_outcome::CommandOutcome;
use tfii_cli::commands::perform_command_line;
use tfii_cli::daemon_connector::{CLIENT_NAME, DaemonConnector, DaemonUnavailable};
use tfii_cli::summon_link::{LinkOpenFailure, LinkOpener};
use tfii_client::envelope::{changes_event, refusal_response, success_response};
use tfii_client::framing::{BoundedLineReader, LineRead, write_message};
use tfii_client::transport::ConnectError;
use tfii_client::{ClientError, ConsumerClient};
use tfii_foreground_lending::ForegroundLender;
use tfii_protocol::codec::{ProtocolMessage, decode_line};
use tfii_protocol::generated::{
    ChangesEventParams, ClientName, ContextLine, Cursor, FocusOutcome, KindDeclaration,
    Notification, PROTOCOL_VERSION, ProviderSummary, RefusalReason, Request, RequestId, ResultBody,
    SearchResult, SessionGrant, Thing,
};
use tokio::io::{DuplexStream, WriteHalf};

/// The scratch stream between the client and the scripted daemon: large
/// enough that a whole page of Things passes without the reader keeping up.
const SCRIPTED_STREAM_BYTES: usize = 8 * 1024 * 1024;

/// What the scripted daemon answers. Anything left at its default answers as
/// an empty, healthy daemon would.
#[derive(Clone, Default)]
pub struct DaemonScript {
    /// Listed by `things.list`, in pages of `list_page_size`.
    pub things: Vec<Thing>,
    /// Zero means one page holding every Thing.
    pub list_page_size: usize,
    /// The answer to every search, whatever its query.
    pub search_results: Vec<SearchResult>,
    pub search_refusal: Option<(RefusalReason, String)>,
    pub focus_outcome: Option<FocusOutcome>,
    pub focus_refusal: Option<(RefusalReason, String)>,
    pub providers: Vec<ProviderSummary>,
    /// The answer to every `providers.list`, in place of the listing.
    pub providers_refusal: Option<(RefusalReason, String)>,
    pub kinds: Vec<KindDeclaration>,
    /// Sent after the subscription is granted; then the daemon goes away.
    pub events: Vec<ChangesEventParams>,
    /// The answer to every subscription, in place of granting it.
    pub subscription_refusal: Option<(RefusalReason, String)>,
}

/// Every request the scripted daemon received, in order.
#[derive(Clone, Default)]
pub struct RequestRecord {
    requests: Arc<Mutex<Vec<Request>>>,
}

impl RequestRecord {
    fn push(&self, request: Request) {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
    }

    #[must_use]
    pub fn requests(&self) -> Vec<Request> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The ids of every `things.focus` request.
    #[must_use]
    pub fn focused_ids(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .filter_map(|request| match request {
                Request::ThingsFocus { params, .. } => Some(params.id.to_string()),
                _ => None,
            })
            .collect()
    }

    /// The parameters of every `changes.subscribe` request, as JSON, so a
    /// test reads them as any peer would.
    #[must_use]
    pub fn subscription_parameters(&self) -> Vec<Value> {
        self.requests()
            .into_iter()
            .filter(|request| matches!(request, Request::ChangesSubscribe { .. }))
            .map(|request| {
                serde_json::to_value(&request).expect("a request is JSON")["params"].clone()
            })
            .collect()
    }

    /// The query text of every `things.search` request.
    #[must_use]
    pub fn search_queries(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .filter_map(|request| match request {
                Request::ThingsSearch { params, .. } => Some(params.query.to_string()),
                _ => None,
            })
            .collect()
    }
}

/// Connects the client library to a daemon scripted by `script`, served on
/// its own task over an in memory stream.
pub struct ScriptedConnector {
    pub script: DaemonScript,
    pub record: RequestRecord,
    /// The client name each hello carried.
    pub client_names: Arc<Mutex<Vec<String>>>,
}

impl ScriptedConnector {
    #[must_use]
    pub fn new(script: DaemonScript) -> Self {
        Self {
            script,
            record: RequestRecord::default(),
            client_names: Arc::default(),
        }
    }
}

impl DaemonConnector for ScriptedConnector {
    async fn connect_consumer(&self) -> Result<ConsumerClient, DaemonUnavailable> {
        let (client_end, daemon_end) = tokio::io::duplex(SCRIPTED_STREAM_BYTES);
        tokio::spawn(serve_script(
            self.script.clone(),
            self.record.clone(),
            Arc::clone(&self.client_names),
            daemon_end,
        ));
        let client_name =
            ClientName::try_from(CLIENT_NAME).expect("the command line client name is valid");
        ConsumerClient::over_stream(client_end, client_name)
            .await
            .map_err(DaemonUnavailable::Session)
    }
}

/// A daemon that is not there: every connection is refused, and each attempt
/// is counted, so a command that needs no daemon can show it made none.
#[derive(Default)]
pub struct UnreachableConnector {
    pub attempts: RefCell<usize>,
}

impl DaemonConnector for UnreachableConnector {
    fn connect_consumer(&self) -> impl Future<Output = Result<ConsumerClient, DaemonUnavailable>> {
        *self.attempts.borrow_mut() += 1;
        std::future::ready(Err(DaemonUnavailable::Session(ClientError::Connect(
            ConnectError::Io(std::io::Error::from(std::io::ErrorKind::ConnectionRefused)),
        ))))
    }
}

/// Records every link it is asked to open and answers as told.
pub struct RecordingLinkOpener {
    answer: Result<(), LinkOpenFailure>,
    pub opened: RefCell<Vec<String>>,
}

impl RecordingLinkOpener {
    /// An opener for which some application answers every link.
    #[must_use]
    pub fn answering() -> Self {
        Self::answering_with(Ok(()))
    }

    #[must_use]
    pub fn answering_with(answer: Result<(), LinkOpenFailure>) -> Self {
        Self {
            answer,
            opened: RefCell::default(),
        }
    }
}

impl LinkOpener for RecordingLinkOpener {
    fn open_link(&self, link: &str) -> Result<(), LinkOpenFailure> {
        self.opened.borrow_mut().push(link.to_owned());
        self.answer.clone()
    }
}

/// What one command printed and how it ended.
#[derive(Debug)]
pub struct CommandRun {
    pub outcome: CommandOutcome,
    pub output: String,
    pub diagnostics: String,
}

/// Performs one command line, with its arguments after the program name.
pub async fn perform_with(
    arguments: &[&str],
    connector: &impl DaemonConnector,
    opener: &impl LinkOpener,
) -> CommandRun {
    perform_through(arguments, connector, opener, None).await
}

/// Performs one command line with a foreground lender, as on Windows.
pub async fn perform_lending(
    arguments: &[&str],
    connector: &impl DaemonConnector,
    lender: &dyn ForegroundLender,
) -> CommandRun {
    perform_through(
        arguments,
        connector,
        &RecordingLinkOpener::answering(),
        Some(lender),
    )
    .await
}

async fn perform_through(
    arguments: &[&str],
    connector: &impl DaemonConnector,
    opener: &impl LinkOpener,
    lender: Option<&dyn ForegroundLender>,
) -> CommandRun {
    let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
    let mut output = Vec::new();
    let mut diagnostics = Vec::new();
    let outcome = perform_command_line(
        &arguments,
        connector,
        opener,
        lender,
        &mut output,
        &mut diagnostics,
    )
    .await;
    CommandRun {
        outcome,
        output: String::from_utf8(output).expect("the command line client writes UTF-8"),
        diagnostics: String::from_utf8(diagnostics).expect("the command line client writes UTF-8"),
    }
}

/// Performs one command line against a daemon scripted by `script`, with a
/// link opener that answers, and returns the performed and what the daemon saw.
pub async fn perform_against(
    arguments: &[&str],
    script: DaemonScript,
) -> (CommandRun, RequestRecord) {
    let connector = ScriptedConnector::new(script);
    let performed = perform_with(arguments, &connector, &RecordingLinkOpener::answering()).await;
    (performed, connector.record)
}

async fn serve_script(
    script: DaemonScript,
    record: RequestRecord,
    client_names: Arc<Mutex<Vec<String>>>,
    daemon_end: DuplexStream,
) {
    let (read_half, mut writer) = tokio::io::split(daemon_end);
    let mut lines = BoundedLineReader::new(read_half);
    while let Ok(LineRead::Line(line)) = lines.read_line().await {
        // Anything but a valid request, a goodbye included, ends the
        // connection: a line the protocol refuses then fails the test on its
        // outcome.
        let Ok(ProtocolMessage::Request(request)) = decode_line(&line) else {
            return;
        };
        if let Request::Hello { params, .. } = &request
            && let tfii_protocol::generated::HelloParams::Consumer { client_name, .. } = params
        {
            client_names
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(client_name.to_string());
        }
        record.push(request.clone());
        let subscribed = matches!(request, Request::ChangesSubscribe { .. })
            && script.subscription_refusal.is_none();
        let reply = reply_to(&script, &request);
        if write_message(&mut writer, &reply).await.is_err() {
            return;
        }
        if subscribed {
            send_events_then_leave(&script, &mut writer).await;
            return;
        }
    }
}

async fn send_events_then_leave(script: &DaemonScript, writer: &mut WriteHalf<DuplexStream>) {
    for event in &script.events {
        if write_message(writer, &changes_event(event.clone()))
            .await
            .is_err()
        {
            return;
        }
    }
}

fn reply_to(script: &DaemonScript, request: &Request) -> ProtocolMessage {
    match request {
        Request::Hello { id, .. } => success(
            *id,
            json!({"method": "hello", "protocol": PROTOCOL_VERSION,
                "session": SessionGrant::Consumer, "operations": ["things.list",
                "things.search", "things.get", "things.focus", "providers.list",
                "changes.subscribe"], "filter_fields": ["kind", "app", "provider"],
                "kinds": script.kinds}),
        ),
        Request::ThingsList { id, params, .. } => {
            let page_size = if script.list_page_size == 0 {
                script.things.len().max(1)
            } else {
                script.list_page_size
            };
            let page_number: usize = params.cursor.as_ref().map_or(0, |cursor| {
                cursor.trim_start_matches("page-").parse().unwrap_or(0)
            });
            let page: Vec<&Thing> = script
                .things
                .iter()
                .skip(page_number * page_size)
                .take(page_size)
                .collect();
            let next_page_start = (page_number + 1) * page_size;
            let mut result = json!({"method": "things.list", "things": page});
            if next_page_start < script.things.len() {
                let cursor =
                    Cursor::try_from(format!("page-{}", page_number + 1)).expect("a short cursor");
                result["next_cursor"] = json!(cursor);
            }
            success(*id, result)
        }
        Request::ThingsSearch { id, .. } => match &script.search_refusal {
            Some((reason, message)) => refusal_response(*id, *reason, message),
            None => success(
                *id,
                json!({"method": "things.search", "results": script.search_results}),
            ),
        },
        Request::ThingsFocus { id, .. } => match (&script.focus_refusal, &script.focus_outcome) {
            (Some((reason, message)), _) => refusal_response(*id, *reason, message),
            (None, outcome) => success(
                *id,
                json!({"method": "things.focus",
                    "outcome": outcome.clone().unwrap_or(FocusOutcome::Focused)}),
            ),
        },
        Request::ProvidersList { id, .. } => match &script.providers_refusal {
            Some((reason, message)) => refusal_response(*id, *reason, message),
            None => success(
                *id,
                json!({"method": "providers.list", "providers": script.providers}),
            ),
        },
        Request::ChangesSubscribe { id, .. } => match &script.subscription_refusal {
            Some((reason, message)) => refusal_response(*id, *reason, message),
            None => success(*id, json!({"method": "changes.subscribe"})),
        },
        Request::ThingsGet { id, params, .. } => {
            match script.things.iter().find(|thing| thing.id == params.id) {
                Some(thing) => success(*id, json!({"method": "things.get", "thing": thing})),
                None => refusal_response(*id, RefusalReason::NotFound, "no live Thing has this id"),
            }
        }
        Request::ProviderFocus { id, .. } => refusal_response(
            *id,
            RefusalReason::InternalError,
            "the scripted daemon was not asked for this",
        ),
    }
}

fn success(request_id: RequestId, result: Value) -> ProtocolMessage {
    let result: ResultBody =
        serde_json::from_value(result).expect("every scripted result is a valid result body");
    success_response(request_id, result)
}

/// A Thing from its JSON, with every optional field the test gives.
#[must_use]
pub fn thing_from(value: Value) -> Thing {
    serde_json::from_value(value).expect("a valid Thing")
}

/// A focusable window Thing.
#[must_use]
pub fn window(id: &str, title: &str) -> Thing {
    thing_from(
        json!({"id": id, "provider": "macos-windows", "details": {"title": title,
        "kind": "macos.window", "application": {"bundle_identifier": "org.example.editor",
        "display_name": "Editor"}, "focusable": {"state": "focusable"}}}),
    )
}

#[must_use]
pub fn search_result(thing: Thing, context: &str) -> SearchResult {
    SearchResult {
        thing,
        context: ContextLine::try_from(context).expect("a short context line"),
    }
}

#[must_use]
pub fn providers_from(value: Value) -> Vec<ProviderSummary> {
    serde_json::from_value(value).expect("valid provider summaries")
}

#[must_use]
pub fn kinds_from(value: Value) -> Vec<KindDeclaration> {
    serde_json::from_value(value).expect("valid kind declarations")
}

#[must_use]
pub fn events_from(value: Value) -> Vec<ChangesEventParams> {
    serde_json::from_value(value).expect("valid change events")
}

/// The protocol's own examples, one message per line, from the schema's
/// directory.
fn example_messages() -> Vec<ProtocolMessage> {
    let examples_path = repository_path("shared/protocol/examples/valid-messages.ndjson");
    std::fs::read_to_string(&examples_path)
        .expect("the protocol examples are readable")
        .lines()
        .map(|line| decode_line(line.as_bytes()).expect("every example is valid"))
        .collect()
}

/// Every Thing in the protocol's examples, which between them carry every
/// optional field a Thing may have: a parent, metadata, both kinds of icon
/// and anchors.
#[must_use]
pub fn example_things() -> Vec<Thing> {
    example_messages()
        .into_iter()
        .filter_map(|message| match message {
            ProtocolMessage::Notification(Notification::ChangesEvent { params, .. }) => {
                Some(params.change)
            }
            _ => None,
        })
        .filter_map(|change| match change {
            tfii_protocol::generated::FeedChange::Snapshot { things, .. } => {
                Some(things.into_vec())
            }
            _ => None,
        })
        .flatten()
        .collect()
}

#[must_use]
pub fn repository_path(relative_path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative_path)
}

/// Checks JSON values against one definition of the protocol schema file,
/// read from `shared/protocol`, independently of the generated types.
pub struct SchemaDefinition {
    validator: jsonschema::Validator,
}

impl SchemaDefinition {
    /// The validator for `#/$defs/{definition_name}`.
    #[must_use]
    pub fn named(definition_name: &str) -> Self {
        let schema_text =
            std::fs::read_to_string(repository_path("shared/protocol/tfii-protocol.schema.json"))
                .expect("the schema is readable");
        let mut schema: Value = serde_json::from_str(&schema_text).expect("the schema is JSON");
        assert!(
            schema["$defs"].get(definition_name).is_some(),
            "the schema defines {definition_name}"
        );
        // The schema's root has no constraint of its own, so pointing it at
        // one definition makes the whole document that definition's
        // validator, with every reference it makes resolved as written.
        schema["$ref"] = json!(format!("#/$defs/{definition_name}"));
        let validator = jsonschema::validator_for(&schema).expect("the schema compiles");
        Self { validator }
    }

    /// The reasons `value` breaks the definition; empty when it is valid.
    #[must_use]
    pub fn breaches(&self, value: &Value) -> Vec<String> {
        self.validator
            .iter_errors(value)
            .map(|breach| breach.to_string())
            .collect()
    }

    /// Every line of `output` parsed as JSON and checked, returning the
    /// values.
    ///
    /// # Panics
    ///
    /// When a line is not JSON or breaks the definition.
    #[must_use]
    pub fn checked_lines(&self, output: &str) -> Vec<Value> {
        output
            .lines()
            .map(|line| {
                let value: Value = serde_json::from_str(line)
                    .unwrap_or_else(|error| panic!("not JSON ({error}): {line}"));
                let breaches = self.breaches(&value);
                assert_eq!(breaches, Vec::<String>::new(), "{line} breaks the schema");
                value
            })
            .collect()
    }
}

/// Text that would rewrite a terminal: an operating system command setting
/// the window title, a screen clear, a cursor move, a bell, a backspace, a
/// carriage return, DEL, and the eight bit control sequence introducer; and
/// a tab and a line feed, which would break the human output's columns and
/// lines.
pub const HOSTILE_TEXT: &str =
    "\u{1b}]0;owned\u{7}\u{1b}[2J\u{1b}[1;1HEvil\u{8}\r\u{7f}\u{9b}31m\tTi\ntle";

/// What [`HOSTILE_TEXT`] reads as once every control character is gone.
pub const HOSTILE_TEXT_STRIPPED: &str = "]0;owned[2J[1;1HEvil31mTitle";

/// Panics if `text` holds a control character other than the line feeds
/// and tabs the client itself lays its output out with. Provider text that
/// kept its own tab or line feed would not contain [`HOSTILE_TEXT_STRIPPED`].
pub fn assert_no_control_characters(text: &str) {
    let found: Vec<String> = text
        .chars()
        .filter(|character| character.is_control() && !['\n', '\t'].contains(character))
        .map(|character| format!("U+{:04X}", u32::from(character)))
        .collect();
    assert_eq!(
        found,
        Vec::<String>::new(),
        "control characters in {text:?}"
    );
}

/// Panics unless `text` holds none of [`HOSTILE_TEXT`]'s control characters
/// and shows what is left of it.
pub fn assert_hostile_text_shown_safely(text: &str) {
    assert_no_control_characters(text);
    assert!(text.contains(HOSTILE_TEXT_STRIPPED), "{text:?}");
}

/// Three providers: one with a healthy session, one with two degraded
/// sessions, one with a detail and one without, and one with no session.
#[must_use]
pub fn three_providers() -> Value {
    json!([
        {"provider_id": "macos-windows", "display_name": "macOS windows", "sessions": [
            {"instance_label": "Main", "status": {"state": "healthy"}}]},
        {"provider_id": "browser-bridge", "display_name": "Browser bridge", "sessions": [
            {"instance_label": "Firefox", "status": {"state": "degraded",
                "reason": "permission_missing", "detail": "grant access"}},
            {"instance_label": "Edge", "status": {"state": "degraded", "reason": "other"}}]},
        {"provider_id": "win32-windows", "display_name": "Windows windows", "sessions": []}
    ])
}

/// Focuses an id against a daemon whose provider reports the failure
/// `reason` with `detail`, and checks the exit code says so.
pub async fn perform_failed_focus(reason: &str, detail: &str) -> CommandRun {
    let script = DaemonScript {
        focus_outcome: Some(
            serde_json::from_value(json!({"result": "failed", "reason": reason,
                "detail": detail}))
            .expect("a valid outcome"),
        ),
        ..DaemonScript::default()
    };
    let (performed, _) = perform_against(&["focus", "macos-windows:1:a"], script).await;
    assert_eq!(
        performed.outcome,
        CommandOutcome::FocusFailed,
        "{performed:?}"
    );
    performed
}

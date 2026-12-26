//! Doubles for the independent tests of the command line client (T6), held
//! once and included by each `independent_*` test file. The developer's own
//! doubles in `common` answer every request in one fixed way; these answer
//! each request through a closure, so a test can hold a call unanswered,
//! refuse the second page of a listing, send a line the codec refuses, or
//! flood the change feed. The schema check here is written from the schema
//! file alone, without the `jsonschema` crate the developer's tests use, so
//! a fault shared by that crate and the generated types cannot hide.
#![allow(dead_code)]

use std::ffi::OsString;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Map, Value, json};
use tfii_cli::{
    command_outcome::CommandOutcome,
    commands::perform_command_line,
    daemon_connector::{CLIENT_NAME, DaemonConnector, DaemonUnavailable},
    summon_link::{LinkOpenFailure, LinkOpener},
};
use tfii_client::ConsumerClient;
use tfii_client::envelope::{changes_event, refusal_response, success_response};
use tfii_client::framing::{BoundedLineReader, LineRead, write_message};
use tfii_protocol::codec::{ProtocolMessage, decode_line};
use tfii_protocol::generated::{
    ChangesEventParams, ClientName, PROTOCOL_VERSION, RefusalReason, Request, RequestId,
    ResultBody, SessionGrant,
};
use tfii_provider_contract::waits::receive_within_backstop;
use tokio::io::AsyncWriteExt;

/// Room for a whole flood of change events without the client reading.
const STREAM_BYTES: usize = 16 * 1024 * 1024;

/// What the independent daemon does with one request.
pub enum Reply {
    Message(Box<ProtocolMessage>),
    /// Bytes written as they are, line feed included by the caller.
    Raw(Vec<u8>),
    /// Ends the connection.
    Leave,
}

/// Answers one request, given every request received so far, this one last.
pub type Responder = Arc<dyn Fn(&Request, &[Request]) -> Vec<Reply> + Send + Sync>;

/// A daemon whose every answer after the hello comes from a closure.
pub struct IndependentConnector {
    responder: Responder,
    kinds: Value,
    pub received: Arc<Mutex<Vec<Request>>>,
    pub connections: Arc<Mutex<usize>>,
    /// Told each time every reply to a request has been written.
    replies_written: Option<Sender<()>>,
    /// Serves from a thread and runtime of its own, so the daemon keeps
    /// writing while the command's thread is blocked.
    own_thread: bool,
    /// Answers the hello and then closes the connection both ways, so the
    /// next request has nowhere to be written.
    leave_after_hello: bool,
    /// The client's stream stops taking writes after the hello's line, as a
    /// daemon that has stopped reading would leave it.
    stall_writes_after_hello: bool,
}

impl IndependentConnector {
    pub fn new(
        responder: impl Fn(&Request, &[Request]) -> Vec<Reply> + Send + Sync + 'static,
    ) -> Self {
        Self::with_kinds(json!([]), responder)
    }

    pub fn with_kinds(
        kinds: Value,
        responder: impl Fn(&Request, &[Request]) -> Vec<Reply> + Send + Sync + 'static,
    ) -> Self {
        Self {
            responder: Arc::new(responder),
            kinds,
            received: Arc::default(),
            connections: Arc::default(),
            replies_written: None,
            own_thread: false,
            leave_after_hello: false,
            stall_writes_after_hello: false,
        }
    }

    #[must_use]
    pub fn stalling_writes_after_hello(mut self) -> Self {
        self.stall_writes_after_hello = true;
        self
    }

    #[must_use]
    pub fn leaving_after_hello(mut self) -> Self {
        self.leave_after_hello = true;
        self
    }

    #[must_use]
    pub fn received(&self) -> Vec<Request> {
        self.received
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl DaemonConnector for IndependentConnector {
    async fn connect_consumer(&self) -> Result<ConsumerClient, DaemonUnavailable> {
        *self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner) += 1;
        let (client_end, daemon_end) = tokio::io::duplex(STREAM_BYTES);
        let serving = serve(
            Arc::clone(&self.responder),
            self.kinds.clone(),
            Arc::clone(&self.received),
            daemon_end,
            self.leave_after_hello,
            self.replies_written.clone(),
        );
        if self.own_thread {
            std::thread::spawn(move || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("a runtime for the daemon double")
                    .block_on(serving);
            });
        } else {
            tokio::spawn(serving);
        }
        let client_name = ClientName::try_from(CLIENT_NAME).expect("a valid client name");
        if self.stall_writes_after_hello {
            let stalling = WritesStallAfterFirstLine {
                inner: client_end,
                first_line_written: false,
            };
            return ConsumerClient::over_stream(stalling, client_name)
                .await
                .map_err(DaemonUnavailable::Session);
        }
        ConsumerClient::over_stream(client_end, client_name)
            .await
            .map_err(DaemonUnavailable::Session)
    }
}

/// A client stream that takes its first line, the hello, and then never
/// takes another byte: every later write stays pending.
struct WritesStallAfterFirstLine {
    inner: tokio::io::DuplexStream,
    first_line_written: bool,
}

impl tokio::io::AsyncRead for WritesStallAfterFirstLine {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
        buffer: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_read(context, buffer)
    }
}

impl tokio::io::AsyncWrite for WritesStallAfterFirstLine {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
        bytes: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        if self.first_line_written {
            return std::task::Poll::Pending;
        }
        let written = std::pin::Pin::new(&mut self.inner).poll_write(context, bytes);
        if let std::task::Poll::Ready(Ok(count)) = &written
            && bytes[..*count].contains(&b'\n')
        {
            self.first_line_written = true;
        }
        written
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(context)
    }

    fn poll_shutdown(
        mut self: std::pin::Pin<&mut Self>,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(context)
    }
}

async fn serve(
    responder: Responder,
    kinds: Value,
    received: Arc<Mutex<Vec<Request>>>,
    daemon_end: tokio::io::DuplexStream,
    leave_after_hello: bool,
    replies_written: Option<Sender<()>>,
) {
    let (read_half, mut writer) = tokio::io::split(daemon_end);
    let mut incoming = BoundedLineReader::new(read_half);
    loop {
        let Ok(LineRead::Line(line)) = incoming.read_line().await else {
            return;
        };
        let decoded = decode_line(&line);
        // A goodbye or any other notification is not answered.
        let Ok(ProtocolMessage::Request(request)) = decoded else {
            continue;
        };
        let is_hello = matches!(request, Request::Hello { .. });
        let replies = if let Request::Hello { id, .. } = &request {
            let welcome = Reply::Message(Box::new(result(
                *id,
                json!({"method": "hello", "protocol": PROTOCOL_VERSION,
                    "session": SessionGrant::Consumer, "operations": ["things.list",
                    "things.search", "things.get", "things.focus", "providers.list",
                    "changes.subscribe"], "filter_fields": ["kind"], "kinds": kinds}),
            )));
            if leave_after_hello {
                vec![welcome, Reply::Leave]
            } else {
                vec![welcome]
            }
        } else {
            let history = {
                let mut received = received.lock().unwrap_or_else(PoisonError::into_inner);
                received.push(request.clone());
                received.clone()
            };
            responder(&request, &history)
        };
        for reply in replies {
            let written = match reply {
                Reply::Message(message) => write_message(&mut writer, &message).await.is_ok(),
                Reply::Raw(bytes) => writer.write_all(&bytes).await.is_ok(),
                Reply::Leave => return,
            };
            if !written {
                return;
            }
        }
        if !is_hello && let Some(replies_written) = &replies_written {
            // A test no longer waiting for them needs no telling.
            let _ = replies_written.send(());
        }
    }
}

/// The id of any request, read from its JSON form so no list of methods
/// is kept here.
///
/// # Panics
///
/// When a request has no integer id, which the schema forbids.
#[must_use]
pub fn request_id(request: &Request) -> RequestId {
    let written = serde_json::to_value(request).expect("a request serialises");
    serde_json::from_value(written["id"].clone()).expect("every request has an id")
}

/// A success response carrying the result written as JSON.
///
/// # Panics
///
/// When the test's result body is not valid.
#[must_use]
pub fn result(request_id: RequestId, body: Value) -> ProtocolMessage {
    let body: ResultBody = serde_json::from_value(body).expect("a valid result body");
    success_response(request_id, body)
}

/// The result answering `request`.
#[must_use]
pub fn answer(request: &Request, body: Value) -> Vec<Reply> {
    vec![Reply::Message(Box::new(result(request_id(request), body)))]
}

#[must_use]
pub fn refuse(request: &Request, reason: RefusalReason, message: &str) -> Vec<Reply> {
    vec![Reply::Message(Box::new(refusal_response(
        request_id(request),
        reason,
        message,
    )))]
}

/// # Panics
///
/// When the test's change is not valid.
#[must_use]
pub fn event(sequence: u64, change: Value) -> Reply {
    let mut params = Map::new();
    params.insert("sequence".to_owned(), json!(sequence));
    params.insert("change".to_owned(), change);
    let params: ChangesEventParams =
        serde_json::from_value(Value::Object(params)).expect("a valid change event");
    Reply::Message(Box::new(changes_event(params)))
}

/// A Thing as JSON, with every string the provider supplies set by the test.
#[must_use]
pub fn thing_json(id: &str, title: &str, application: &str, kind: &str) -> Value {
    json!({"id": id, "provider": "macos-windows", "details": {"title": title,
        "kind": kind, "application": {"bundle_identifier": "org.example.editor",
        "display_name": application}, "focusable": {"state": "focusable"}}})
}

#[must_use]
pub fn plain_thing(index: usize) -> Value {
    thing_json(
        &format!("macos-windows:1:{index}"),
        &format!("Window {index}"),
        "Editor",
        "macos.window",
    )
}

#[must_use]
pub fn search_result_json(thing: Value, context: &str) -> Value {
    let mut result = Map::new();
    result.insert("thing".to_owned(), thing);
    result.insert("context".to_owned(), json!(context));
    Value::Object(result)
}

/// The answer to each consumer operation, for a daemon that answers every
/// route a command can take.
#[derive(Clone)]
pub struct RouteAnswers {
    pub kinds: Value,
    pub things: Value,
    pub results: Value,
    pub focus_outcome: Value,
    pub providers: Value,
    /// Sent after the first subscription, numbered from zero; then the
    /// daemon leaves.
    pub changes: Vec<Value>,
}

/// A daemon answering every route from `answers`.
#[must_use]
pub fn every_route_daemon(answers: RouteAnswers) -> IndependentConnector {
    IndependentConnector::with_kinds(answers.kinds.clone(), move |request, history| {
        let body = match request {
            Request::ThingsList { .. } => {
                json!({"method": "things.list", "things": answers.things})
            }
            Request::ThingsSearch { .. } => {
                json!({"method": "things.search", "results": answers.results})
            }
            Request::ThingsFocus { .. } => {
                json!({"method": "things.focus", "outcome": answers.focus_outcome})
            }
            Request::ProvidersList { .. } => {
                json!({"method": "providers.list", "providers": answers.providers})
            }
            Request::ChangesSubscribe { .. } if history.len() == 1 => {
                return subscribed(request, answers.changes.clone(), true);
            }
            _ => return refuse(request, RefusalReason::InternalError, "not scripted"),
        };
        answer(request, body)
    })
}

/// The subscription granted, then `changes` numbered from zero, then the
/// daemon leaving if `then_leave`.
///
/// # Panics
///
/// When a change is not valid.
#[must_use]
pub fn subscribed(request: &Request, changes: Vec<Value>, then_leave: bool) -> Vec<Reply> {
    let mut replies = answer(request, json!({"method": "changes.subscribe"}));
    for (sequence, change) in (0_u64..).zip(changes) {
        replies.push(event(sequence, change));
    }
    if then_leave {
        replies.push(Reply::Leave);
    }
    replies
}

/// The change that starts an empty registry's snapshot.
#[must_use]
pub fn empty_snapshot() -> Value {
    json!({"change": "snapshot", "part": 0, "last": true, "things": []})
}

/// An opener that records each link and answers as told.
pub struct OpenerDouble {
    answer: Result<(), LinkOpenFailure>,
    pub opened: Mutex<Vec<String>>,
}

impl OpenerDouble {
    #[must_use]
    pub fn answering(answer: Result<(), LinkOpenFailure>) -> Self {
        Self {
            answer,
            opened: Mutex::default(),
        }
    }

    #[must_use]
    pub fn opened(&self) -> Vec<String> {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl LinkOpener for OpenerDouble {
    fn open_link(&self, link: &str) -> Result<(), LinkOpenFailure> {
        self.opened
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(link.to_owned());
        self.answer.clone()
    }
}

/// One command's outcome and the raw bytes it wrote.
#[derive(Debug)]
pub struct Performed {
    pub outcome: CommandOutcome,
    pub output: String,
    pub diagnostics: String,
}

/// # Panics
///
/// When the command writes anything that is not UTF-8.
pub async fn perform_os(
    arguments: Vec<OsString>,
    connector: &impl DaemonConnector,
    opener: &impl LinkOpener,
) -> Performed {
    let mut output = Vec::new();
    let mut diagnostics = Vec::new();
    let outcome = perform_command_line(
        &arguments,
        connector,
        opener,
        None,
        &mut output,
        &mut diagnostics,
    )
    .await;
    Performed {
        outcome,
        output: String::from_utf8(output).expect("standard output is UTF-8"),
        diagnostics: String::from_utf8(diagnostics).expect("standard error is UTF-8"),
    }
}

/// Standard output that blocks its thread on the first write, as a terminal
/// that cannot keep up would, until the daemon has written its whole feed.
struct StuckOutput {
    written: Vec<u8>,
    feed_written: Receiver<()>,
}

impl std::io::Write for StuckOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if self.written.is_empty() {
            let () = receive_within_backstop("the daemon to write its feed", &self.feed_written);
        }
        self.written.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Performs `arguments` against a daemon on its own thread, with standard
/// output stuck until that daemon has written every reply to the first
/// request: the client is then as far behind as it can be. It runs on a
/// thread and runtime of its own, so a command that loops without ever
/// yielding cannot hang the test.
///
/// # Panics
///
/// When the command does not end, or writes anything that is not UTF-8.
#[must_use]
pub fn perform_behind_a_whole_feed(
    arguments: &[&str],
    mut connector: IndependentConnector,
) -> Performed {
    let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
    let (replies_written, feed_written) = channel();
    connector.own_thread = true;
    connector.replies_written = Some(replies_written);
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let mut output = StuckOutput {
            written: Vec::new(),
            feed_written,
        };
        let mut diagnostics = Vec::new();
        let outcome = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime for the command")
            .block_on(perform_command_line(
                &arguments,
                &connector,
                &OpenerDouble::answering(Ok(())),
                None,
                &mut output,
                &mut diagnostics,
            ));
        let _ = sender.send(Performed {
            outcome,
            output: String::from_utf8(output.written).expect("standard output is UTF-8"),
            diagnostics: String::from_utf8(diagnostics).expect("standard error is UTF-8"),
        });
    });
    receive_within_backstop("the command to end", &receiver)
}

pub async fn perform(arguments: &[&str], connector: &impl DaemonConnector) -> Performed {
    perform_os(
        arguments.iter().map(OsString::from).collect(),
        connector,
        &OpenerDouble::answering(Ok(())),
    )
    .await
}

/// Every character that is not ordinary printable text to a terminal: C0,
/// DEL and C1 controls, and the Unicode format characters a terminal may
/// act on or that hide or reorder text (bidirectional overrides,
/// isolates and marks, zero width characters, the byte order mark), and
/// the line and paragraph separators.
///
/// Re-aimed by test-F1 (14 December 2026) to the rule adopted in F1, still
/// written here from Unicode 17 rather than read from the product: every
/// `Default_Ignorable_Code_Point` (which holds the soft hyphen, the Hangul
/// fillers, U+180E, U+206A to U+206F and the tag characters), the
/// interlinear annotation characters U+FFF9 to U+FFFB and the Egyptian
/// hieroglyph format controls U+13430 to U+1343F, and (round 3) the Khitan
/// small script filler U+16FE4, a zero width filler. The joiners and the
/// variation selectors are hazards too: the human output keeps one only
/// where it joins or modifies a visible character, and the machine output
/// escapes every one.
#[must_use]
pub fn is_terminal_hazard(character: char) -> bool {
    let code_point = u32::from(character);
    character.is_control()
        || matches!(
            code_point,
            0x00AD
                | 0x034F
                | 0x061C
                | 0x115F..=0x1160
                | 0x17B4..=0x17B5
                | 0x180B..=0x180F
                | 0x200B..=0x200F
                | 0x2028..=0x202E
                | 0x2060..=0x206F
                | 0x3164
                | 0xFE00..=0xFE0F
                | 0xFEFF
                | 0xFFA0
                | 0xFFF0..=0xFFFB
                | 0x1_3430..=0x1_343F
                | 0x1_6FE4
                | 0x1_BCA0..=0x1_BCA3
                | 0x1_D173..=0x1_D17A
                | 0xE_0000..=0xE_0FFF
        )
}

/// Every C0 and C1 control, DEL, and a set of escape sequences.
#[must_use]
pub fn every_control_character() -> String {
    (0_u32..0x20)
        .chain(0x7F..=0x9F)
        .filter_map(char::from_u32)
        .collect::<String>()
        + "\u{1b}]0;owned\u{7}\u{1b}[2J\u{1b}P+q\u{1b}\\\u{9b}6n\u{1b}]52;c;Zm9v\u{7}"
}

/// Bidirectional controls and zero width characters.
pub const BIDI_AND_ZERO_WIDTH: &str = "\u{202E}gnp.exe\u{202C}\u{2066}\u{2067}\u{2068}\u{2069}\u{202A}\u{202B}\u{202D}\u{200E}\u{200F}\u{061C}\u{200B}\u{200C}\u{200D}\u{2060}\u{FEFF}\u{2028}\u{2029}";

/// A validator for one definition of the protocol schema, written from the
/// schema file's own keywords. Any keyword it does not know fails the check,
/// so it can never pass a value by ignoring part of the schema.
pub struct IndependentSchema {
    definitions: Map<String, Value>,
    root: String,
}

impl IndependentSchema {
    /// # Panics
    ///
    /// When the schema file cannot be read or lacks the definition.
    #[must_use]
    pub fn named(definition: &str) -> Self {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../shared/protocol/tfii-protocol.schema.json");
        let schema: Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("schema readable"))
                .expect("schema is JSON");
        let definitions = schema["$defs"].as_object().expect("$defs").clone();
        assert!(definitions.contains_key(definition), "{definition}");
        Self {
            definitions,
            root: definition.to_owned(),
        }
    }

    /// The breaches of `value`, each with its JSON path.
    #[must_use]
    pub fn breaches(&self, value: &Value) -> Vec<String> {
        let mut found = Vec::new();
        let root = &self.definitions[&self.root];
        self.check(root, value, "$", &mut found);
        found
    }

    fn check(&self, schema: &Value, value: &Value, path: &str, found: &mut Vec<String>) {
        let schema_object = schema.as_object().expect("a schema is an object");
        for (keyword, argument) in schema_object {
            match keyword.as_str() {
                "$ref" => {
                    let name = argument
                        .as_str()
                        .and_then(|reference| reference.strip_prefix("#/$defs/"))
                        .expect("a local reference");
                    self.check(&self.definitions[name], value, path, found);
                }
                "type" => check_type(argument, value, path, found),
                "const" if value != argument => found.push(format!("{path}: not {argument}")),
                "enum" if !argument.as_array().expect("enum").contains(value) => {
                    found.push(format!("{path}: not in {argument}"));
                }
                "const" | "enum" | "description" | "title" => {}
                "oneOf" => self.check_one_of(argument, value, path, found),
                "required" => check_required(argument, value, path, found),
                "properties" => self.check_properties(argument, value, path, found),
                "additionalProperties" => {
                    check_no_additional_properties(schema_object, argument, value, path, found);
                }
                "maxLength" | "minLength" | "maximum" | "minimum" | "maxItems" | "minItems" => {
                    check_bound(keyword, argument, value, path, found);
                }
                "items" => {
                    if let Some(elements) = value.as_array() {
                        for (index, element) in elements.iter().enumerate() {
                            self.check(argument, element, &format!("{path}[{index}]"), found);
                        }
                    }
                }
                unknown => panic!("the independent validator does not know {unknown}"),
            }
        }
    }

    fn check_one_of(&self, argument: &Value, value: &Value, path: &str, found: &mut Vec<String>) {
        let matching = argument
            .as_array()
            .expect("oneOf")
            .iter()
            .filter(|alternative| {
                let mut inner = Vec::new();
                self.check(alternative, value, path, &mut inner);
                inner.is_empty()
            })
            .count();
        if matching != 1 {
            found.push(format!("{path}: {matching} alternatives match"));
        }
    }

    fn check_properties(
        &self,
        argument: &Value,
        value: &Value,
        path: &str,
        found: &mut Vec<String>,
    ) {
        if let Some(object) = value.as_object() {
            for (field, field_schema) in argument.as_object().expect("properties") {
                if let Some(field_value) = object.get(field) {
                    self.check(field_schema, field_value, &format!("{path}.{field}"), found);
                }
            }
        }
    }

    /// Parses every line of `output` as JSON and checks it.
    ///
    /// # Panics
    ///
    /// On the first line that is not JSON or breaks the definition.
    #[must_use]
    pub fn checked_lines(&self, output: &str) -> Vec<Value> {
        let mut values = Vec::new();
        for line in output.lines() {
            let parsed = serde_json::from_str::<Value>(line);
            let Ok(value) = parsed else {
                panic!("not JSON: {line:?}");
            };
            let breaches = self.breaches(&value);
            assert_eq!(
                breaches,
                Vec::<String>::new(),
                "{line} breaks {}",
                self.root
            );
            values.push(value);
        }
        values
    }
}

fn check_type(argument: &Value, value: &Value, path: &str, found: &mut Vec<String>) {
    let allowed: Vec<&str> = match argument {
        Value::String(single) => vec![single.as_str()],
        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
        _ => panic!("type argument"),
    };
    if !allowed.iter().any(|name| type_matches(name, value)) {
        found.push(format!("{path}: not of type {allowed:?}"));
    }
}

fn check_required(argument: &Value, value: &Value, path: &str, found: &mut Vec<String>) {
    if let Some(object) = value.as_object() {
        for field in argument.as_array().expect("required") {
            let field = field.as_str().expect("a field name");
            if !object.contains_key(field) {
                found.push(format!("{path}: missing {field}"));
            }
        }
    }
}

fn check_no_additional_properties(
    schema_object: &Map<String, Value>,
    argument: &Value,
    value: &Value,
    path: &str,
    found: &mut Vec<String>,
) {
    assert_eq!(argument, &json!(false), "only false is used");
    if let Some(object) = value.as_object() {
        let known = schema_object
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for field in object.keys() {
            if !known.contains_key(field) {
                found.push(format!("{path}: unknown field {field}"));
            }
        }
    }
}

/// A length, count or value bound. JSON Schema counts a string's length in
/// code points.
fn check_bound(
    keyword: &str,
    argument: &Value,
    value: &Value,
    path: &str,
    found: &mut Vec<String>,
) {
    let measured: Option<i64> = match keyword {
        "maxLength" | "minLength" => value
            .as_str()
            .map(|text| i64::try_from(text.chars().count()).expect("a length")),
        "maxItems" | "minItems" => value
            .as_array()
            .map(|elements| i64::try_from(elements.len()).expect("a count")),
        _ => value.as_i64(),
    };
    let Some(measured) = measured else {
        return;
    };
    let bound = argument.as_i64().expect("a bound");
    let is_breach = if keyword.starts_with("max") {
        measured > bound
    } else {
        measured < bound
    };
    if is_breach {
        found.push(format!("{path}: {measured} breaks {keyword} {bound}"));
    }
}

fn type_matches(name: &str, value: &Value) -> bool {
    match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        // An integer is written with no fraction and no exponent.
        "integer" => value.is_i64() || value.is_u64(),
        other => panic!("unknown type {other}"),
    }
}

#[test]
fn the_independent_validator_refuses_what_the_schema_forbids() {
    let thing = IndependentSchema::named("Thing");
    assert_eq!(thing.breaches(&plain_thing(1)), Vec::<String>::new());
    let mut unknown_field = plain_thing(1);
    unknown_field["extra"] = json!(1);
    assert_ne!(thing.breaches(&unknown_field), Vec::<String>::new());
    let mut long_title = plain_thing(1);
    long_title["details"]["title"] = json!("t".repeat(1025));
    assert_ne!(thing.breaches(&long_title), Vec::<String>::new());
    let mut empty_id = plain_thing(1);
    empty_id["id"] = json!("");
    assert_ne!(thing.breaches(&empty_id), Vec::<String>::new());
    let mut bad_focusable = plain_thing(1);
    bad_focusable["details"]["focusable"] = json!({"state": "not_focusable"});
    assert_ne!(thing.breaches(&bad_focusable), Vec::<String>::new());
    let outcome = IndependentSchema::named("FocusOutcome");
    assert_ne!(
        outcome.breaches(&json!({"result": "failed", "reason": "sleepy"})),
        Vec::<String>::new()
    );
}

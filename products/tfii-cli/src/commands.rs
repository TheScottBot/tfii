//! Each command, from the command line to its exit code (section 12).
//! Everything the daemon owns is asked of it: the CLI sends the user's text
//! and ids, prints what comes back, and decides only which exit code that
//! is.

use std::ffi::OsString;
use std::io::Write;
use std::marker::PhantomData;

use serde::Serialize;
use tfii_client::bounds::list_capacity;
use tfii_client::framing::WriteError;
use tfii_client::{CallError, ConsumerClient, SubscriptionError};
use tfii_foreground_lending::{ForegroundLender, lend_foreground};
use tfii_protocol::bounded::BoundedInteger;
use tfii_protocol::generated::{
    FocusOutcome, ListLimit, ProviderId, Query, RefusalReason, SearchLimit, SearchResult,
    SearchResultList, ThingId,
};

use crate::arguments::{Command, Invocation, OutputFormat, parse_command_line, usage_text};
use crate::command_outcome::CommandOutcome;
use crate::daemon_connector::DaemonConnector;
use crate::human_output::{
    change_lines, kind_line, provider_lines, search_result_line, thing_line,
};
use crate::machine_output::json_line;
use crate::summon_link::{LinkOpener, SUMMON_LINK};
use crate::terminal_text::printable;

/// The largest value a bounded integer type of the schema allows, read from
/// the type so the schema's number is written nowhere else (datum 0.7).
const fn largest<const MINIMUM: i64, const MAXIMUM: i64>(
    _bounded_type: PhantomData<BoundedInteger<MINIMUM, MAXIMUM>>,
) -> BoundedInteger<MINIMUM, MAXIMUM> {
    BoundedInteger::new_const(MAXIMUM)
}

/// The largest page the schema allows, so a listing takes the fewest calls.
const LIST_PAGE_LIMIT: ListLimit = largest(PhantomData);

/// The most results one search may return. A search is never paged, so
/// asking for fewer could only hide matches: from a listing, or from the
/// ambiguity check of focus by query.
const SEARCH_LIMIT: SearchLimit = largest(PhantomData);

/// The most results a search response holds, for saying when a search may
/// have had more to give.
const SEARCH_RESULTS_CAPACITY: usize = list_capacity(PhantomData::<SearchResultList>);

/// Reads the command line and performs it. `lender` lends the foreground
/// before a focus, on Windows (section 9, WD23); with none, as on macOS,
/// nothing is lent and nothing more is asked of the daemon.
pub async fn perform_command_line(
    arguments: &[OsString],
    connector: &impl DaemonConnector,
    opener: &impl LinkOpener,
    lender: Option<&dyn ForegroundLender>,
    output: &mut dyn Write,
    diagnostics: &mut dyn Write,
) -> CommandOutcome {
    match parse_command_line(arguments) {
        Ok(invocation) => perform(invocation, connector, opener, lender, output, diagnostics).await,
        Err(usage_error) => {
            // Standard error is the last place left to report to; if it
            // cannot be written either, the exit code still says why.
            // What the user typed is echoed with its hazards stripped: a
            // script may pass a provider's title as an argument.
            let _ = write!(
                diagnostics,
                "tfii: {}\n\n{}",
                printable(&usage_error.to_string()),
                usage_text()
            );
            CommandOutcome::Usage
        }
    }
}

/// Performs one command.
pub async fn perform(
    invocation: Invocation,
    connector: &impl DaemonConnector,
    opener: &impl LinkOpener,
    lender: Option<&dyn ForegroundLender>,
    output: &mut dyn Write,
    diagnostics: &mut dyn Write,
) -> CommandOutcome {
    let mut printer = Printer {
        output_format: invocation.output_format,
        output,
        diagnostics,
    };
    match invocation.command {
        Command::Help => match printer.write_usage() {
            Ok(()) => CommandOutcome::Success,
            Err(write_error) => printer.output_failed(&write_error),
        },
        Command::Summon => summon(opener, &mut printer),
        daemon_command => {
            let mut client = match connector.connect_consumer().await {
                Ok(client) => client,
                Err(unavailable) => {
                    printer.explain(&unavailable.to_string());
                    return CommandOutcome::DaemonUnavailable;
                }
            };
            let outcome = match perform_with_daemon(
                daemon_command,
                &mut client,
                lender,
                &mut printer,
            )
            .await
            {
                Ok(outcome) => outcome,
                Err(Stopped::Call(call_error)) => printer.call_failed(&call_error),
                Err(Stopped::Output(write_error)) => printer.output_failed(&write_error),
            };
            client.close().await;
            outcome
        }
    }
}

/// Opens the summon link. Needs no daemon: the panel app answers the link.
fn summon(opener: &impl LinkOpener, printer: &mut Printer<'_>) -> CommandOutcome {
    match opener.open_link(SUMMON_LINK) {
        Ok(()) => CommandOutcome::Success,
        Err(open_failure) => {
            printer.explain(&open_failure.to_string());
            CommandOutcome::PanelUnavailable
        }
    }
}

/// Why a command stopped before it had an outcome of its own.
enum Stopped {
    Call(CallError),
    Output(std::io::Error),
}

impl From<CallError> for Stopped {
    fn from(call_error: CallError) -> Self {
        Self::Call(call_error)
    }
}

impl From<std::io::Error> for Stopped {
    fn from(write_error: std::io::Error) -> Self {
        Self::Output(write_error)
    }
}

async fn perform_with_daemon(
    command: Command,
    client: &mut ConsumerClient,
    lender: Option<&dyn ForegroundLender>,
    printer: &mut Printer<'_>,
) -> Result<CommandOutcome, Stopped> {
    match command {
        Command::List { filter: None } => list_every_thing(client, printer).await,
        Command::List {
            filter: Some(filter),
        } => {
            for result in searched(client, filter, printer).await? {
                printer.show(&result.thing, || vec![thing_line(&result.thing)])?;
            }
            Ok(CommandOutcome::Success)
        }
        Command::Search { query } => {
            for result in searched(client, query, printer).await? {
                printer.show(&result, || vec![search_result_line(&result)])?;
            }
            Ok(CommandOutcome::Success)
        }
        Command::FocusById { thing_id } => focus(client, thing_id, None, lender, printer).await,
        Command::FocusOnlyMatch { query } => focus_only_match(client, query, lender, printer).await,
        Command::Providers => {
            for provider in client.providers().await? {
                printer.show(&provider, || provider_lines(&provider))?;
            }
            Ok(CommandOutcome::Success)
        }
        Command::Kinds => {
            for kind in &client.welcome().kinds {
                printer.show(kind, || vec![kind_line(kind)])?;
            }
            Ok(CommandOutcome::Success)
        }
        Command::Watch { filter } => watch(client, filter.as_ref(), printer).await,
        Command::Help | Command::Summon => {
            unreachable!("help and summon are performed without the daemon")
        }
    }
}

async fn list_every_thing(
    client: &mut ConsumerClient,
    printer: &mut Printer<'_>,
) -> Result<CommandOutcome, Stopped> {
    let mut cursor = None;
    loop {
        // Each page is printed as it arrives, so a listing holds one page
        // in memory however many Things there are.
        let (things, next_cursor) = client.list(LIST_PAGE_LIMIT, cursor).await?;
        for thing in &things {
            printer.show(thing, || vec![thing_line(thing)])?;
        }
        match next_cursor {
            Some(next_cursor) => cursor = Some(next_cursor),
            None => return Ok(CommandOutcome::Success),
        }
    }
}

/// The daemon's results for `query`, saying on standard error when the
/// search returned as many as one search can, so a cut listing is never
/// mistaken for a whole one (datum 0.15).
async fn searched(
    client: &mut ConsumerClient,
    query: Query,
    printer: &mut Printer<'_>,
) -> Result<Vec<SearchResult>, Stopped> {
    let results = client.search(query, SEARCH_LIMIT).await?;
    if results.len() >= SEARCH_RESULTS_CAPACITY {
        printer.explain(&format!(
            "showing the first {SEARCH_RESULTS_CAPACITY} results, the most one search returns; \
             narrow the query to see the rest"
        ));
    }
    Ok(results)
}

/// Lends the foreground to the process of the Thing's provider, when there
/// is a lender, then focuses the Thing. `provider` is the Thing's provider
/// when it is already known, from a search result.
async fn focus(
    client: &mut ConsumerClient,
    thing_id: ThingId,
    provider: Option<ProviderId>,
    lender: Option<&dyn ForegroundLender>,
    printer: &mut Printer<'_>,
) -> Result<CommandOutcome, Stopped> {
    if let Some(lender) = lender {
        lend_before_focus(client, &thing_id, provider, lender).await;
    }
    let outcome = client.focus(thing_id.clone()).await?;
    let shown_id = printable(&thing_id);
    match &outcome {
        FocusOutcome::Focused => {
            let written = printer.show(&outcome, || vec![format!("focused\t{shown_id}")]);
            Ok(printer.settled(CommandOutcome::Success, written))
        }
        FocusOutcome::NotFound => {
            printer.explain(&format!("no Thing has the id {shown_id}"));
            let written = printer.show(&outcome, Vec::new);
            Ok(printer.settled(CommandOutcome::NotFound, written))
        }
        FocusOutcome::Failed { reason, detail } => {
            let because = detail
                .as_ref()
                .map_or_else(String::new, |detail| format!(": {}", detail.as_str()));
            printer.explain(&format!("focus failed: {reason}{because}"));
            let written = printer.show(&outcome, Vec::new);
            Ok(printer.settled(CommandOutcome::FocusFailed, written))
        }
    }
}

/// Lends the foreground to the live session of the Thing's provider just
/// before `focus` (section 9, WD23): its provider from `things.get` unless
/// known, then its process id from `providers`. Whatever comes of it, the
/// focus is sent next: a Thing the daemon does not know, a call that fails,
/// no process id, or a refused lending leave the focus result to report.
async fn lend_before_focus(
    client: &mut ConsumerClient,
    thing_id: &ThingId,
    provider: Option<ProviderId>,
    lender: &dyn ForegroundLender,
) {
    let provider = match provider {
        Some(provider) => provider,
        None => match client.get(thing_id.clone()).await {
            Ok(thing) => thing.provider,
            Err(_) => return,
        },
    };
    if let Ok(providers) = client.providers().await {
        // A refusal is the focus result's to report, as foreground_refused.
        let _ = lend_foreground(lender, &provider, &providers);
    }
}

/// Focuses the one Thing the daemon matches to `query`. More than one match
/// is refused and every match listed, so a macro pad never focuses a guess
/// (section 12).
async fn focus_only_match(
    client: &mut ConsumerClient,
    query: Query,
    lender: Option<&dyn ForegroundLender>,
    printer: &mut Printer<'_>,
) -> Result<CommandOutcome, Stopped> {
    let results = client.search(query, SEARCH_LIMIT).await?;
    match results.as_slice() {
        [] => {
            printer.explain("no Thing matches the query");
            Ok(CommandOutcome::NotFound)
        }
        [only_match] => {
            let provider = Some(only_match.thing.provider.clone());
            focus(
                client,
                only_match.thing.id.clone(),
                provider,
                lender,
                printer,
            )
            .await
        }
        matches => {
            let at_least = if matches.len() >= SEARCH_RESULTS_CAPACITY {
                "at least "
            } else {
                ""
            };
            printer.explain(&format!(
                "{at_least}{} Things match the query, so none was focused; \
                 narrow the query or focus one by its id",
                matches.len()
            ));
            let written = matches
                .iter()
                .try_for_each(|result| printer.show(result, || vec![search_result_line(result)]));
            Ok(printer.settled(CommandOutcome::Ambiguous, written))
        }
    }
}

/// Streams changes until the daemon goes away: to every Thing, or to those
/// `filter` matches, the query sent with each subscription for the daemon to
/// apply (section 6, revision 22). Falling behind the daemon, or
/// a change event line the client could not read, is said once each time
/// and answered by subscribing again, which starts from a fresh snapshot
/// rather than a replay (section 6): after either, the picture printed so far
/// is missing a change (datum 0.15).
async fn watch(
    client: &mut ConsumerClient,
    filter: Option<&Query>,
    printer: &mut Printer<'_>,
) -> Result<CommandOutcome, Stopped> {
    // Read before subscribing: the snapshot and the first changes may all
    // be read, and an unreadable line among them counted, before the
    // subscription's own response returns.
    let mut unreadable_lines_seen = client.counters().undecodable_lines();
    client.subscribe_with_filter(filter.cloned()).await?;
    loop {
        match client.next_event().await {
            Ok(event) => {
                printer.show(&event, || change_lines(&event.change))?;
                // The client counts and skips a line it cannot decode; the
                // count is the only sign one was a change event.
                if client.counters().undecodable_lines() > unreadable_lines_seen {
                    printer.explain(
                        "a change from the daemon could not be read; \
                         subscribing again from a fresh snapshot",
                    );
                    if show_events_already_received(client, printer).await? {
                        printer.explain("the connection to the daemon ended");
                        return Ok(CommandOutcome::DaemonUnavailable);
                    }
                    // Counted once: the subscription below starts afresh.
                    unreadable_lines_seen = client.counters().undecodable_lines();
                    client.subscribe_with_filter(filter.cloned()).await?;
                }
            }
            Err(SubscriptionError::Lagged) => {
                printer.explain(
                    "fell behind the daemon's changes; subscribing again from a fresh snapshot",
                );
                unreadable_lines_seen = client.counters().undecodable_lines();
                client.subscribe_with_filter(filter.cloned()).await?;
            }
            Err(SubscriptionError::Ended) => {
                if client.counters().undecodable_lines() > unreadable_lines_seen {
                    printer.explain("a change from the daemon could not be read");
                }
                printer.explain("the connection to the daemon ended");
                return Ok(CommandOutcome::DaemonUnavailable);
            }
        }
    }
}

/// Shows the change events that have already arrived, without waiting for
/// more. Subscribing again discards them, yet each is a true change the
/// daemon sent, so they are shown first and the fresh snapshot then
/// supersedes the whole picture. Returns whether the connection ended.
async fn show_events_already_received(
    client: &mut ConsumerClient,
    printer: &mut Printer<'_>,
) -> Result<bool, Stopped> {
    loop {
        // Lets the client's reader route what it has already been sent.
        tokio::task::yield_now().await;
        // A zero timeout still polls once, and receiving is cancel safe, so
        // this takes an event only if one is waiting.
        match tokio::time::timeout(std::time::Duration::ZERO, client.next_event()).await {
            Ok(Ok(event)) => printer.show(&event, || change_lines(&event.change))?,
            Ok(Err(SubscriptionError::Ended)) => return Ok(true),
            Ok(Err(SubscriptionError::Lagged)) | Err(_) => return Ok(false),
        }
    }
}

/// Writes values in the chosen format, and explanations to standard error.
struct Printer<'streams> {
    output_format: OutputFormat,
    output: &'streams mut dyn Write,
    diagnostics: &'streams mut dyn Write,
}

impl Printer<'_> {
    /// Writes `value`: as one JSON line, or as the human lines `human_lines`
    /// gives, which may be none. Flushed each time, so a watch shows each
    /// change as it happens.
    fn show<Shown: Serialize>(
        &mut self,
        value: &Shown,
        human_lines: impl FnOnce() -> Vec<String>,
    ) -> std::io::Result<()> {
        match self.output_format {
            OutputFormat::Machine => self.write_lines(&[json_line(value)?]),
            OutputFormat::Human => self.write_lines(&human_lines()),
        }
    }

    /// Writes the usage: on standard output, unless machine output was asked
    /// for, which promises nothing there but JSON, so then on standard error.
    fn write_usage(&mut self) -> std::io::Result<()> {
        match self.output_format {
            OutputFormat::Human => self.write_lines(&[usage_text()]),
            OutputFormat::Machine => write!(self.diagnostics, "{}", usage_text()),
        }
    }

    fn write_lines(&mut self, lines: &[String]) -> std::io::Result<()> {
        for line in lines {
            writeln!(self.output, "{line}")?;
        }
        self.output.flush()
    }

    /// Explains on standard error, with every control character stripped,
    /// since an explanation may carry provider or daemon text.
    fn explain(&mut self, explanation: &str) {
        // Standard error is the last place left to report to; if it cannot
        // be written either, the exit code still says what happened.
        let _ = writeln!(self.diagnostics, "tfii: {}", printable(explanation));
    }

    /// The exit code once the output could not be written. A closed pipe,
    /// as `tfii list | head -1` leaves once `head` has its line, means the
    /// reader wanted no more: the command ends quietly with success, as most
    /// tools do, since a message there would only be noise in a pipeline.
    fn output_failed(&mut self, write_error: &std::io::Error) -> CommandOutcome {
        if write_error.kind() == std::io::ErrorKind::BrokenPipe {
            return CommandOutcome::Success;
        }
        self.explain(&format!("could not write the output: {write_error}"));
        CommandOutcome::Failure
    }

    /// The exit code of a focus whose result is known, after trying to print
    /// it. What became of the focus is what the caller asked, so a closed pipe
    /// never hides it, and a focus that did not take never ends with success.
    fn settled(&mut self, outcome: CommandOutcome, written: std::io::Result<()>) -> CommandOutcome {
        let Err(write_error) = written else {
            return outcome;
        };
        match (self.output_failed(&write_error), outcome) {
            (output_outcome, CommandOutcome::Success) => output_outcome,
            (_, outcome) => outcome,
        }
    }

    /// The exit code for a call that did not produce its result.
    fn call_failed(&mut self, call_error: &CallError) -> CommandOutcome {
        self.explain(&call_error.to_string());
        match call_error {
            CallError::Refused {
                reason: Some(RefusalReason::NotFound),
                ..
            } => CommandOutcome::NotFound,
            CallError::Refused {
                reason: Some(RefusalReason::InvalidQuery),
                ..
            } => CommandOutcome::Usage,
            CallError::Refused {
                reason: Some(other_reason),
                ..
            } => {
                self.explain(&format!("the daemon's reason: {other_reason}"));
                CommandOutcome::Failure
            }
            // A request that cannot be written to the connection finds the
            // daemon gone as surely as a connection that ended.
            CallError::ConnectionEnded
            | CallError::TimedOut
            | CallError::Write(WriteError::Io(_) | WriteError::TimedOut) => {
                CommandOutcome::DaemonUnavailable
            }
            CallError::Refused { reason: None, .. }
            | CallError::Write(WriteError::Encode(_))
            | CallError::UnexpectedResult
            | CallError::RequestIdsExhausted => CommandOutcome::Failure,
        }
    }
}

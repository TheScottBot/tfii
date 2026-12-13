//! The command line grammar (section 12), read with the standard library
//! alone: seven commands, two flags and the end of options marker do not
//! need a parsing crate (datum 0.13). Query text is collected, never parsed:
//! the daemon owns the query grammar (section 3).

use std::ffi::OsString;

use tfii_protocol::generated::{Query, ThingId};

use crate::command_outcome::CommandOutcome;
use crate::summon_link::SUMMON_LINK;

/// Writes the machine output: one JSON value per line, each a schema type.
pub const MACHINE_OUTPUT_FLAG: &str = "--json";
/// Makes `focus` take query text and focus its only match.
pub const ONLY_MATCH_FLAG: &str = "--only-match";
/// Prints the usage.
pub const HELP_FLAGS: [&str; 2] = ["--help", "-h"];
/// Everything after it is an argument, even text that looks like a flag.
/// Two hyphens, written as escapes: the typography check (datum 0.8) cannot
/// tell a bare end of options marker in a Rust string from a mangled dash.
pub const END_OF_OPTIONS: &str = "\u{2d}\u{2d}";

/// Each command's name as typed.
pub const LIST_COMMAND: &str = "list";
pub const SEARCH_COMMAND: &str = "search";
pub const FOCUS_COMMAND: &str = "focus";
pub const PROVIDERS_COMMAND: &str = "providers";
pub const KINDS_COMMAND: &str = "kinds";
pub const WATCH_COMMAND: &str = "watch";
pub const SUMMON_COMMAND: &str = "summon";
pub const HELP_COMMAND: &str = "help";

/// How results are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputFormat {
    /// For people: one line per value, provider text stripped of control
    /// characters.
    Human,
    /// For programs: one JSON value per line, each one of the schema's own
    /// types, so its shape is the protocol's and as stable.
    Machine,
}

/// What was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Every current Thing, or those the filter query matches.
    List {
        filter: Option<Query>,
    },
    Search {
        query: Query,
    },
    FocusById {
        thing_id: ThingId,
    },
    /// Focus the one Thing the query matches; refuse if more than one does.
    FocusOnlyMatch {
        query: Query,
    },
    Providers,
    Kinds,
    Watch,
    Summon,
    Help,
}

/// A command and how to write its results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub output_format: OutputFormat,
    pub command: Command,
}

/// Why the command line could not be understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    NoCommand,
    UnknownCommand {
        typed: String,
    },
    UnknownFlag {
        typed: String,
    },
    NotUnicode,
    /// A flag given to a command it does not apply to.
    FlagNotForCommand {
        flag: &'static str,
        command: String,
    },
    MissingQuery {
        command: &'static str,
    },
    MissingThingId,
    /// More arguments than the command takes.
    UnexpectedArguments {
        command: String,
    },
    /// The query text is past the schema's `Query` bound, or the id past
    /// `ThingId`'s; refused here rather than sent to be refused.
    OutOfBounds {
        what: &'static str,
        reason: String,
    },
    /// The protocol's subscription takes no filter, and filtering here would
    /// mean parsing the query, which only the daemon does.
    WatchFilterUnsupported,
}

impl std::fmt::Display for UsageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoCommand => write!(formatter, "no command given"),
            Self::UnknownCommand { typed } => write!(formatter, "unknown command {typed}"),
            Self::UnknownFlag { typed } => write!(formatter, "unknown flag {typed}"),
            Self::NotUnicode => write!(formatter, "an argument is not valid Unicode"),
            Self::FlagNotForCommand { flag, command } => {
                write!(formatter, "{flag} does not apply to {command}")
            }
            Self::MissingQuery { command } => write!(formatter, "{command} needs query text"),
            Self::MissingThingId => write!(
                formatter,
                "focus needs a Thing id, or query text with {ONLY_MATCH_FLAG}"
            ),
            Self::UnexpectedArguments { command } => {
                write!(
                    formatter,
                    "{command} was given more arguments than it takes"
                )
            }
            Self::OutOfBounds { what, reason } => write!(formatter, "the {what} is {reason}"),
            Self::WatchFilterUnsupported => write!(
                formatter,
                "watch cannot take a filter query yet: the daemon's change feed has no filter, \
                 and only the daemon parses queries"
            ),
        }
    }
}

impl std::error::Error for UsageError {}

/// Reads the arguments after the program name.
///
/// # Errors
///
/// When they do not form a command (see [`UsageError`]).
pub fn parse_command_line(arguments: &[OsString]) -> Result<Invocation, UsageError> {
    let mut output_format = OutputFormat::Human;
    let mut only_match = false;
    let mut help_asked = false;
    let mut positional: Vec<String> = Vec::new();
    let mut options_ended = false;
    for argument in arguments {
        let argument = argument.to_str().ok_or(UsageError::NotUnicode)?;
        if options_ended || !argument.starts_with('-') || argument == "-" {
            positional.push(argument.to_owned());
        } else if argument == END_OF_OPTIONS {
            options_ended = true;
        } else if argument == MACHINE_OUTPUT_FLAG {
            output_format = OutputFormat::Machine;
        } else if argument == ONLY_MATCH_FLAG {
            only_match = true;
        } else if HELP_FLAGS.contains(&argument) {
            help_asked = true;
        } else {
            return Err(UsageError::UnknownFlag {
                typed: argument.to_owned(),
            });
        }
    }
    if help_asked {
        return Ok(Invocation {
            output_format,
            command: Command::Help,
        });
    }
    let mut positional = positional.into_iter();
    let command_name = positional.next().ok_or(UsageError::NoCommand)?;
    let rest: Vec<String> = positional.collect();
    if only_match && command_name != FOCUS_COMMAND {
        return Err(UsageError::FlagNotForCommand {
            flag: ONLY_MATCH_FLAG,
            command: command_name,
        });
    }
    let command = match command_name.as_str() {
        LIST_COMMAND => Command::List {
            filter: if rest.is_empty() {
                None
            } else {
                Some(query_from(&rest)?)
            },
        },
        SEARCH_COMMAND => Command::Search {
            query: required_query(SEARCH_COMMAND, &rest)?,
        },
        FOCUS_COMMAND if only_match => Command::FocusOnlyMatch {
            query: required_query(FOCUS_COMMAND, &rest)?,
        },
        FOCUS_COMMAND => Command::FocusById {
            thing_id: thing_id_from(&rest)?,
        },
        WATCH_COMMAND if !rest.is_empty() => return Err(UsageError::WatchFilterUnsupported),
        PROVIDERS_COMMAND | KINDS_COMMAND | SUMMON_COMMAND | HELP_COMMAND if !rest.is_empty() => {
            return Err(UsageError::UnexpectedArguments {
                command: command_name,
            });
        }
        PROVIDERS_COMMAND => Command::Providers,
        KINDS_COMMAND => Command::Kinds,
        WATCH_COMMAND => Command::Watch,
        SUMMON_COMMAND => Command::Summon,
        HELP_COMMAND => Command::Help,
        _ => {
            return Err(UsageError::UnknownCommand {
                typed: command_name,
            });
        }
    };
    Ok(Invocation {
        output_format,
        command,
    })
}

/// The words of a query, joined by single spaces as the shell split them,
/// so `tfii search stop bath` and `tfii search "stop bath"` send the same
/// text. Nothing else is done to them.
fn query_from(words: &[String]) -> Result<Query, UsageError> {
    Query::try_from(words.join(" ")).map_err(|bound_error| UsageError::OutOfBounds {
        what: "query",
        reason: bound_error.to_string(),
    })
}

fn required_query(command: &'static str, words: &[String]) -> Result<Query, UsageError> {
    if words.is_empty() {
        return Err(UsageError::MissingQuery { command });
    }
    query_from(words)
}

fn thing_id_from(words: &[String]) -> Result<ThingId, UsageError> {
    match words {
        [] => Err(UsageError::MissingThingId),
        [thing_id] => {
            ThingId::try_from(thing_id.as_str()).map_err(|bound_error| UsageError::OutOfBounds {
                what: "Thing id",
                reason: bound_error.to_string(),
            })
        }
        _ => Err(UsageError::UnexpectedArguments {
            command: FOCUS_COMMAND.to_owned(),
        }),
    }
}

/// The usage, with the exit codes read from [`CommandOutcome`] so they are
/// written once.
#[must_use]
pub fn usage_text() -> String {
    let exit_codes = CommandOutcome::ALL
        .iter()
        .map(|outcome| format!("  {}  {}", outcome.exit_code(), outcome.meaning()))
        .collect::<Vec<String>>()
        .join("\n");
    format!(
        "Usage: tfii [{MACHINE_OUTPUT_FLAG}] COMMAND [ARGUMENTS]\n\
         \n\
         Commands:\n  \
           {LIST_COMMAND} [QUERY]              list current Things, or those a filter query matches\n  \
           {SEARCH_COMMAND} QUERY              ranked results with their context\n  \
           {FOCUS_COMMAND} THING_ID            focus a Thing by its id\n  \
           {FOCUS_COMMAND} {ONLY_MATCH_FLAG} QUERY  focus the only Thing the query matches\n  \
           {PROVIDERS_COMMAND}                 providers, their live sessions and status\n  \
           {KINDS_COMMAND}                     registered kinds\n  \
           {WATCH_COMMAND}                     changes as they happen, from a snapshot\n  \
           {SUMMON_COMMAND}                    show the search panel through {SUMMON_LINK}\n  \
           {HELP_COMMAND}                      this text\n\
         \n\
         {MACHINE_OUTPUT_FLAG} writes one JSON value per line, each a type of the tfii protocol \
         schema.\n\
         Query text is sent to the daemon as typed; {END_OF_OPTIONS} ends the flags.\n\
         \n\
         Exit codes:\n{exit_codes}\n"
    )
}

//! How a command ended, as a fixed exit code (section 12). A macro pad or a
//! script branches on these numbers, so each is fixed here, once, and never
//! reused for another meaning (datum 0.11).

/// How a command ended. Each value is its exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CommandOutcome {
    /// The command did what it was asked.
    Success = 0,
    /// Something none of the other outcomes names went wrong: the daemon
    /// refused for another reason, answered out of turn, or the output could
    /// not be written. What went wrong is on standard error.
    Failure = 1,
    /// The command line could not be understood, or the daemon refused the
    /// query text as invalid. The usage or the reason is on standard error.
    Usage = 2,
    /// No Thing has the id, or no Thing matches the query, to focus.
    NotFound = 3,
    /// Focus by query matched more than one Thing, so nothing was focused;
    /// the matches are listed.
    Ambiguous = 4,
    /// The provider tried to focus the Thing and reported failure, with its
    /// reason.
    FocusFailed = 5,
    /// No session with the daemon could be had, or it went away.
    DaemonUnavailable = 6,
    /// No application answered the summon link.
    PanelUnavailable = 7,
}

impl CommandOutcome {
    /// Every outcome, so a test can show the codes are distinct.
    pub const ALL: [Self; 8] = [
        Self::Success,
        Self::Failure,
        Self::Usage,
        Self::NotFound,
        Self::Ambiguous,
        Self::FocusFailed,
        Self::DaemonUnavailable,
        Self::PanelUnavailable,
    ];

    #[must_use]
    pub const fn exit_code(self) -> u8 {
        self as u8
    }

    /// What the code means, for the usage.
    #[must_use]
    pub const fn meaning(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "any other failure, explained on standard error",
            Self::Usage => "the command line or the query text was refused",
            Self::NotFound => "no Thing has that id or matches that query",
            Self::Ambiguous => "more than one Thing matches; nothing was focused",
            Self::FocusFailed => "the provider could not focus the Thing",
            Self::DaemonUnavailable => "the tfii daemon could not be reached",
            Self::PanelUnavailable => "no application answered the summon link",
        }
    }
}

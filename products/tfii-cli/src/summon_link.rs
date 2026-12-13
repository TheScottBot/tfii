//! The summon link (section 13, The summon link): `tfii summon` opens
//! `tfii://summon` through the platform's own link opener, so the panel app
//! that registered the `tfii` scheme appears as if its trigger were pressed.
//! It needs no daemon. The opener sits behind [`LinkOpener`], so the command
//! is tested with a double and never shows a real panel.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The only link the command opens. The panels refuse any other host, path,
/// query or fragment, so this carries nothing but the request to appear.
pub const SUMMON_LINK: &str = "tfii://summon";

/// macOS's own opener, at its fixed system path so no `PATH` entry can stand
/// in for it. `-u` opens the argument as a URL even if a file of that name
/// exists. Run on this Mac on 12 December 2026 with a scheme nothing claims,
/// it said no application knows how to open the URL and exited 1.
pub const MACOS_OPENER_PROGRAM: &str = "/usr/bin/open";

/// The flag that makes [`MACOS_OPENER_PROGRAM`] treat its argument as a URL.
pub const MACOS_OPENER_URL_FLAG: &str = "-u";

/// Why the link was not opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkOpenFailure {
    /// The opener ran and reported that nothing answered the link: no panel
    /// app has registered the scheme. `None` when it was ended by a signal.
    NothingAnswered { opener_exit_code: Option<i32> },
    /// The opener itself could not be started.
    OpenerNotStarted { error_kind: std::io::ErrorKind },
    /// This platform's opener is not built (see [`UnbuiltLinkOpener`]).
    NotBuiltForThisPlatform,
}

impl std::fmt::Display for LinkOpenFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NothingAnswered {
                opener_exit_code: Some(exit_code),
            } => write!(
                formatter,
                "no application answered {SUMMON_LINK} (the link opener exited {exit_code}); \
                 is the tfii panel installed?"
            ),
            Self::NothingAnswered {
                opener_exit_code: None,
            } => write!(
                formatter,
                "no application answered {SUMMON_LINK} (the link opener was stopped by a signal)"
            ),
            Self::OpenerNotStarted { error_kind } => write!(
                formatter,
                "could not start the link opener to open {SUMMON_LINK}: {error_kind}"
            ),
            Self::NotBuiltForThisPlatform => write!(
                formatter,
                "opening {SUMMON_LINK} is not built for this platform yet; \
                 on Windows it waits for the panel's scheme registration (WE13)"
            ),
        }
    }
}

impl std::error::Error for LinkOpenFailure {}

/// Opens a link through whatever the platform uses to open one.
pub trait LinkOpener {
    /// Opens `link`, and returns once the opener says whether anything
    /// answered it.
    ///
    /// # Errors
    ///
    /// When nothing answered the link, or the opener could not be used.
    fn open_link(&self, link: &str) -> Result<(), LinkOpenFailure>;
}

/// An opener that is a program taking the link as its last argument. It is
/// started directly, never through a shell, so the link is one argument
/// whatever it holds.
pub struct CommandLinkOpener {
    opener_program: PathBuf,
    leading_arguments: Vec<OsString>,
}

impl CommandLinkOpener {
    /// macOS's `/usr/bin/open -u`.
    #[must_use]
    pub fn macos() -> Self {
        Self::with_program(MACOS_OPENER_PROGRAM, &[MACOS_OPENER_URL_FLAG])
    }

    /// Any opener program, as the tests use to give a known exit status.
    #[must_use]
    pub fn with_program(opener_program: &str, leading_arguments: &[&str]) -> Self {
        Self {
            opener_program: PathBuf::from(opener_program),
            leading_arguments: leading_arguments.iter().map(OsString::from).collect(),
        }
    }

    /// The command that opens `link`. Its own output is discarded: the
    /// outcome is read from its exit status and reported in this client's
    /// own words, and macOS's opener would otherwise print a second, longer
    /// message for the same failure.
    #[must_use]
    pub fn opening_command(&self, link: &str) -> Command {
        let mut opening = Command::new(&self.opener_program);
        opening
            .args(&self.leading_arguments)
            .arg(link)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        opening
    }
}

impl LinkOpener for CommandLinkOpener {
    fn open_link(&self, link: &str) -> Result<(), LinkOpenFailure> {
        let finished = self.opening_command(link).status().map_err(|start_error| {
            LinkOpenFailure::OpenerNotStarted {
                error_kind: start_error.kind(),
            }
        })?;
        if finished.success() {
            Ok(())
        } else {
            Err(LinkOpenFailure::NothingAnswered {
                opener_exit_code: finished.code(),
            })
        }
    }
}

/// A platform whose opener is not built. It refuses loudly rather than
/// guessing: on Windows the scheme is registered by the installer (WE13),
/// and how an opener there reports a link nothing answered has not been
/// checked on a Windows machine, so the panel unavailable code could not be
/// honoured yet.
pub struct UnbuiltLinkOpener;

impl LinkOpener for UnbuiltLinkOpener {
    fn open_link(&self, _link: &str) -> Result<(), LinkOpenFailure> {
        Err(LinkOpenFailure::NotBuiltForThisPlatform)
    }
}

/// This platform's opener.
#[cfg(target_os = "macos")]
#[must_use]
pub fn platform_link_opener() -> CommandLinkOpener {
    CommandLinkOpener::macos()
}

/// This platform's opener: not built yet, so it refuses loudly.
#[cfg(not(target_os = "macos"))]
#[must_use]
pub fn platform_link_opener() -> UnbuiltLinkOpener {
    UnbuiltLinkOpener
}

#[cfg(test)]
mod tests {
    use super::{CommandLinkOpener, LinkOpenFailure, LinkOpener, SUMMON_LINK};

    #[test]
    fn the_macos_opener_is_open_with_the_url_flag_and_exactly_the_link() {
        let opening = CommandLinkOpener::macos().opening_command(SUMMON_LINK);
        assert_eq!(opening.get_program(), "/usr/bin/open");
        let arguments: Vec<&std::ffi::OsStr> = opening.get_args().collect();
        assert_eq!(arguments, ["-u", "tfii://summon"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_platform_opener_on_macos_is_open_with_the_url_flag() {
        let opening = super::platform_link_opener().opening_command(SUMMON_LINK);
        assert_eq!(opening.get_program(), "/usr/bin/open");
    }

    #[cfg(unix)]
    #[test]
    fn an_opener_that_exits_zero_opened_the_link() {
        let opener = CommandLinkOpener::with_program("/usr/bin/true", &[]);
        assert_eq!(opener.open_link(SUMMON_LINK), Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn an_opener_that_exits_non_zero_means_nothing_answered_the_link() {
        let opener = CommandLinkOpener::with_program("/usr/bin/false", &[]);
        assert_eq!(
            opener.open_link(SUMMON_LINK),
            Err(LinkOpenFailure::NothingAnswered {
                opener_exit_code: Some(1)
            })
        );
    }

    #[test]
    fn an_opener_that_cannot_start_is_reported_with_why() {
        let opener = CommandLinkOpener::with_program("/nonexistent/tfii-opener", &[]);
        assert_eq!(
            opener.open_link(SUMMON_LINK),
            Err(LinkOpenFailure::OpenerNotStarted {
                error_kind: std::io::ErrorKind::NotFound
            })
        );
    }
}

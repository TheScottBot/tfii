//! The configuration file, read at the host's start and again whenever it
//! changes (section 15). Once a second the host reads the file, bounded as
//! the reader bounds it, and compares its bytes with the last read, so an
//! edit is seen whatever it keeps of the file's length and times.
//!
//! A refused file leaves the last good settings in force. They outlive the
//! host: each file accepted is copied whole to `configuration.last-good.json`
//! beside it, and a host that starts with a refused file applies that copy
//! if it is good. With no good settings at all, the host sends the reason
//! and no settings, and the extension keeps what it has. The reason is
//! logged once for each change and sent to the extension, which reports it
//! in its provider status, so `tfii providers` shows it.
//!
//! A file found gone after it was there is taken as gone only when the next
//! look, a second later, finds it gone too, so an editor saving by renaming
//! does not drop the rules for a moment. A link to nothing counts as gone.
//! A missing file means the defaults, and the last good copy is removed.

use std::path::PathBuf;
use std::time::Duration;

use tfii_configuration::{
    BrowserConfiguration, ConfigurationProblem, last_good_path, parse_configuration,
    read_configuration_bytes, remove_last_good, write_last_good,
};
use tokio::sync::watch;

use crate::bridge_settings::BridgeSettings;
use crate::observability::{
    LastGood, LastGoodCopy, configuration_applied_line, configuration_refused_line,
};

/// How often the host looks at the file.
pub const CONFIGURATION_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// What one look found.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
    Missing,
    Bytes(Vec<u8>),
    Unreadable(ConfigurationProblem),
}

fn seen_at(path: &std::path::Path) -> Seen {
    match read_configuration_bytes(path) {
        Ok(Some(bytes)) => Seen::Bytes(bytes),
        Ok(None) => Seen::Missing,
        Err(problem) => Seen::Unreadable(problem),
    }
}

/// The file at one path, and the settings it last gave.
#[derive(Debug)]
pub struct ConfigurationWatch {
    path: PathBuf,
    last_seen: Option<Seen>,
    /// The file was found gone at the last look, after it was there, and
    /// is not yet taken as gone.
    gone_once: bool,
    settings: BridgeSettings,
}

impl ConfigurationWatch {
    /// A watch that has not looked yet, with no settings in force.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            last_seen: None,
            gone_once: false,
            settings: BridgeSettings::none_yet(),
        }
    }

    /// The settings in force.
    #[must_use]
    pub fn settings(&self) -> &BridgeSettings {
        &self.settings
    }

    /// Looks at the file, and applies it when it is new or changed. Returns
    /// the log line for what was applied, or `None` when nothing changed.
    pub fn look(&mut self) -> Option<String> {
        let seen = seen_at(&self.path);
        let was_there = matches!(self.last_seen, Some(Seen::Bytes(_) | Seen::Unreadable(_)));
        if seen == Seen::Missing && was_there && !self.gone_once {
            self.gone_once = true;
            return None;
        }
        self.gone_once = false;
        if self.last_seen.as_ref() == Some(&seen) {
            return None;
        }
        self.last_seen = Some(seen.clone());
        Some(match seen {
            Seen::Missing => {
                let copy = if remove_last_good(&self.path).is_ok() {
                    LastGoodCopy::Removed
                } else {
                    LastGoodCopy::NotRemoved
                };
                self.applied(BrowserConfiguration::default(), copy)
            }
            Seen::Bytes(bytes) => match parse_configuration(&bytes) {
                Ok(configuration) => {
                    let copy = if write_last_good(&self.path, &bytes).is_ok() {
                        LastGoodCopy::Written
                    } else {
                        LastGoodCopy::NotWritten
                    };
                    self.applied(configuration.browser, copy)
                }
                Err(problem) => self.refused(problem),
            },
            Seen::Unreadable(problem) => self.refused(problem),
        })
    }

    fn applied(&mut self, browser: BrowserConfiguration, copy: LastGoodCopy) -> String {
        let line = configuration_applied_line(&browser, copy);
        self.settings = BridgeSettings {
            browser: Some(browser),
            configuration_problem: None,
        };
        line
    }

    /// The file is refused: the settings this host has stay, or, with none,
    /// the last good copy's, if it is itself good.
    fn refused(&mut self, problem: ConfigurationProblem) -> String {
        self.settings.configuration_problem = Some(problem.to_string());
        let last_good = if self.settings.browser.is_some() {
            LastGood::Kept
        } else {
            match read_configuration_bytes(&last_good_path(&self.path)) {
                Ok(Some(bytes)) => match parse_configuration(&bytes) {
                    Ok(configuration) => {
                        self.settings.browser = Some(configuration.browser);
                        LastGood::Applied
                    }
                    Err(_) => LastGood::None,
                },
                Ok(None) | Err(_) => LastGood::None,
            }
        };
        configuration_refused_line(problem, last_good)
    }
}

/// Looks at the file every `interval`, sending the settings whenever they
/// change and logging each change, until the receiving side is gone.
pub async fn keep_watching(
    mut configuration: ConfigurationWatch,
    settings: watch::Sender<BridgeSettings>,
    interval: Duration,
    mut log: impl FnMut(&str),
) {
    let mut ticks = tokio::time::interval(interval);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        if settings.is_closed() {
            return;
        }
        if let Some(line) = configuration.look() {
            log(&line);
            let latest = configuration.settings().clone();
            settings.send_if_modified(|current| {
                let changed = *current != latest;
                *current = latest;
                changed
            });
        }
    }
}

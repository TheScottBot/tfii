//! The configuration file, read at the host's start and again whenever it
//! changes (section 15). On macOS the disk says when it may have, by
//! `tfii_client::directory_watch`, and a slow look stands behind that; on
//! Windows the host looks once a second. Each look reads the file, bounded
//! as the reader bounds it, and compares its bytes with the last read, so an
//! edit is seen whatever it keeps of the file's length and times, and any
//! other change in the folder, the host's own copy included, does nothing.
//!
//! A refused file leaves the last good settings in force. They outlive the
//! host: each file accepted is copied whole to `configuration.last-good.json`
//! beside it, and a host that starts with a refused file applies that copy
//! if it is good. With no good settings at all, the host sends the reason
//! and no settings, and the extension keeps what it has. The reason is
//! logged once for each change and sent to the extension, which reports it
//! in its provider status, so `tfii providers` shows it.
//!
//! A file found gone after it was there is taken as gone only when it is
//! still gone a second later, so an editor saving by renaming does not drop
//! the rules for a moment. A link to nothing counts as gone.
//! A missing file means the defaults, and the last good copy is removed.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tfii_configuration::{
    BrowserConfiguration, ConfigurationProblem, last_good_path, parse_configuration,
    read_configuration_bytes, remove_last_good, write_last_good,
};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use crate::bridge_settings::BridgeSettings;
use crate::observability::{
    LastGood, LastGoodCopy, configuration_applied_line, configuration_refused_line,
};

/// How long a file that was there must be gone before it is taken as gone.
pub const GONE_AFTER: Duration = Duration::from_secs(1);

/// When the host looks at the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookTimes {
    /// From being told of a change to the look, so a program that empties
    /// the file and then writes it at once is not caught half way. Nothing
    /// says when a writer has finished, so one that pauses for longer can
    /// be: that file is refused, the last good settings stay, and the look
    /// its next write brings mends it.
    pub settle: Duration,
    /// From one look to the next that a change brings, at least, so a folder
    /// that changes all the time costs no more than this.
    pub least_between: Duration,
    /// From one look to the next when nothing is told.
    pub slow_look: Duration,
}

/// The slow look finds a change that is never told
/// (`tfii_client::directory_watch::next_file_change` names them).
#[cfg(target_os = "macos")]
pub const LOOK_TIMES: LookTimes = LookTimes {
    settle: Duration::from_millis(100),
    least_between: Duration::from_secs(1),
    slow_look: Duration::from_secs(30),
};

/// Here nothing is told, so the slow look is how a change is found. Windows
/// can tell of changes in a folder (`ReadDirectoryChangesW`), but only
/// through a platform call this product may not make (section 3's unsafe
/// allowlist), and one small read a second costs next to nothing.
#[cfg(not(target_os = "macos"))]
pub const LOOK_TIMES: LookTimes = LookTimes {
    settle: Duration::ZERO,
    least_between: Duration::ZERO,
    slow_look: Duration::from_secs(1),
};

/// What one look found.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
    Missing,
    Bytes(Vec<u8>),
    Unreadable(ConfigurationProblem),
}

fn seen_at(path: &Path) -> Seen {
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
    /// When the file was first found gone, after it was there, while it is
    /// not yet taken as gone.
    gone_since: Option<Instant>,
    settings: BridgeSettings,
}

impl ConfigurationWatch {
    /// A watch that has not looked yet, with no settings in force.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            last_seen: None,
            gone_since: None,
            settings: BridgeSettings::none_yet(),
        }
    }

    /// The settings in force.
    #[must_use]
    pub fn settings(&self) -> &BridgeSettings {
        &self.settings
    }

    /// When to look again at a file found gone, to see whether it still is.
    #[must_use]
    pub fn gone_look_due(&self) -> Option<Instant> {
        self.gone_since.map(|since| since + GONE_AFTER)
    }

    /// Looks at the file, the time being `now`, and applies it when it is
    /// new or changed. Returns the log line for what was applied, or `None`
    /// when nothing changed.
    pub fn look(&mut self, now: Instant) -> Option<String> {
        let seen = seen_at(&self.path);
        let was_there = matches!(self.last_seen, Some(Seen::Bytes(_) | Seen::Unreadable(_)));
        if seen == Seen::Missing && was_there {
            let since = *self.gone_since.get_or_insert(now);
            if now < since + GONE_AFTER {
                return None;
            }
        }
        self.gone_since = None;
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

/// Looks at the file at once and again whenever it may have changed, as
/// `times` says, sending the settings whenever they change and logging each
/// change, until the receiving side is gone.
pub async fn keep_watching(
    configuration: ConfigurationWatch,
    settings: watch::Sender<BridgeSettings>,
    times: &LookTimes,
    log: impl FnMut(&str),
) {
    #[cfg(target_os = "macos")]
    let next_change = {
        let path = configuration.path.clone();
        move || tfii_client::directory_watch::next_file_change(&path)
    };
    #[cfg(not(target_os = "macos"))]
    let next_change = std::future::pending;
    look_after_changes(configuration, settings, times, next_change, log).await;
}

/// As [`keep_watching`], told of changes by `next_change`. It is called
/// before each look and gives a future that ends when the file may have
/// changed since that call, so a change made during or after the look is not
/// missed.
async fn look_after_changes<Change: Future<Output = ()>>(
    mut configuration: ConfigurationWatch,
    settings: watch::Sender<BridgeSettings>,
    times: &LookTimes,
    next_change: impl Fn() -> Change,
    mut log: impl FnMut(&str),
) {
    loop {
        let changed = next_change();
        let looked_at = Instant::now();
        if let Some(line) = configuration.look(looked_at) {
            log(&line);
            let latest = configuration.settings().clone();
            settings.send_if_modified(|current| {
                let changed = *current != latest;
                *current = latest;
                changed
            });
        }
        let slow_look = looked_at + times.slow_look;
        let next_look = configuration
            .gone_look_due()
            .map_or(slow_look, |due| due.min(slow_look));
        let change_settled = async {
            changed.await;
            let settled = Instant::now() + times.settle;
            sleep_until(settled.max(looked_at + times.least_between)).await;
        };
        tokio::select! {
            () = settings.closed() => return,
            () = change_settled => {}
            () = sleep_until(next_look) => {}
        }
    }
}

/// When the looks fall, on a clock that moves only when nothing else is left
/// to do, with the changes told by the test.
#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use tfii_provider_contract::fixtures::ScratchDirectory;
    use tfii_provider_contract::waits::within_backstop;

    use super::*;

    const TIMES: LookTimes = LookTimes {
        settle: Duration::from_millis(100),
        least_between: Duration::from_secs(1),
        slow_look: Duration::from_secs(30),
    };

    const GOOD: &str =
        r#"{"format_version": 1, "browser": {"excluded_url_hosts": ["bank.example"]}}"#;

    fn good_file(scratch: &ScratchDirectory) -> PathBuf {
        let path = scratch.path().join("configuration.json");
        std::fs::write(&path, GOOD).expect("written");
        path
    }

    /// Watches the file at `path` until it has looked `count` times, and
    /// gives when each look was, in milliseconds. `change_after` is called
    /// at each look, with its number from 1, and gives how long after it a
    /// change is told, if one is.
    async fn looks(
        path: PathBuf,
        count: usize,
        change_after: impl Fn(usize) -> Option<Duration>,
    ) -> (Vec<u128>, BridgeSettings) {
        let started = Instant::now();
        let (sender, receiver) = watch::channel(BridgeSettings::none_yet());
        let receiver = RefCell::new(Some(receiver));
        let last_settings = RefCell::new(BridgeSettings::none_yet());
        let taken = RefCell::new(Vec::new());
        let next_change = || {
            taken.borrow_mut().push(started.elapsed().as_millis());
            let number = taken.borrow().len();
            if number > count {
                // The look before this one was the last wanted.
                if let Some(receiver) = receiver.borrow_mut().take() {
                    *last_settings.borrow_mut() = receiver.borrow().clone();
                }
            }
            let after = change_after(number);
            async move {
                match after {
                    Some(after) => tokio::time::sleep(after).await,
                    None => std::future::pending().await,
                }
            }
        };
        let watching = look_after_changes(
            ConfigurationWatch::new(path),
            sender,
            &TIMES,
            next_change,
            |_| {},
        );
        within_backstop("the looks", watching).await;
        let mut taken = taken.into_inner();
        taken.truncate(count);
        (taken, last_settings.into_inner())
    }

    /// What the times below mean is shown by the tests after this one.
    #[test]
    fn the_times_the_host_ships_with() {
        let shipped = if cfg!(target_os = "macos") {
            TIMES
        } else {
            LookTimes {
                settle: Duration::ZERO,
                least_between: Duration::ZERO,
                slow_look: Duration::from_secs(1),
            }
        };
        assert_eq!(LOOK_TIMES, shipped);
    }

    #[tokio::test(start_paused = true)]
    async fn a_file_nothing_is_told_of_is_looked_at_slowly() {
        let scratch = ScratchDirectory::new();
        let (taken, _) = looks(good_file(&scratch), 3, |_| None).await;
        assert_eq!(taken, [0, 30_000, 60_000]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_is_looked_at_once_it_has_settled() {
        let scratch = ScratchDirectory::new();
        let after = |number| (number == 1).then_some(Duration::from_secs(7));
        let (taken, _) = looks(good_file(&scratch), 3, after).await;
        assert_eq!(taken, [0, 7_100, 37_100]);
    }

    #[tokio::test(start_paused = true)]
    async fn changes_without_end_are_looked_at_once_a_second() {
        let scratch = ScratchDirectory::new();
        let (taken, _) = looks(good_file(&scratch), 4, |_| Some(Duration::ZERO)).await;
        assert_eq!(taken, [0, 1_000, 2_000, 3_000]);
    }

    /// Nothing is told after the file goes, so the look a second later is
    /// the watch's own.
    #[tokio::test(start_paused = true)]
    async fn a_file_found_gone_is_looked_for_again_a_second_later() {
        let scratch = ScratchDirectory::new();
        let path = good_file(&scratch);
        let removed = path.clone();
        let after = move |number| {
            if number == 2 {
                std::fs::remove_file(&removed).expect("removed");
            }
            (number == 1).then_some(Duration::from_secs(5))
        };
        let (taken, settings) = looks(path.clone(), 2, &after).await;
        assert_eq!(taken, [0, 5_100]);
        let rules = settings.browser.expect("still in force").excluded_url_hosts;
        assert_eq!(rules, ["bank.example"]);
        std::fs::write(&path, GOOD).expect("written");
        let (taken, settings) = looks(path, 4, after).await;
        assert_eq!(taken, [0, 5_100, 6_100, 36_100]);
        assert_eq!(settings, BridgeSettings::defaults());
    }
}

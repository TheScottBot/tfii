//! Fixtures every test of the provider shares, so none is written twice
//! (datum 0.7). Every executable, description and title is invented (datum
//! 0.17 item 17).

use std::time::{Duration, Instant};

use tfii_protocol::generated::{
    DegradedReason, LocalId, ProvidedThing, ProviderChange, ProviderStatus,
};
use tfii_provider_win32_windows::provider_values::{ProviderBounds, ProviderTimings};
use tfii_provider_win32_windows::window_provider::{Outgoing, WindowProvider};

use crate::double::Win32Double;

pub const NOTES: u32 = 4_100;
pub const NOTES_EXECUTABLE: &str = "quillnotes.exe";
pub const NOTES_DESCRIPTION: &str = "Quill Notes";
pub const CHAT: u32 = 4_200;
pub const CHAT_EXECUTABLE: &str = "parley.exe";
pub const CHAT_DESCRIPTION: &str = "Parley";

/// Notes with two windows (handles 11 and 12), chat with one (21).
#[must_use]
pub fn desk_of_three() -> Win32Double {
    let double = Win32Double::default();
    double.launch(NOTES, NOTES_EXECUTABLE, Some(NOTES_DESCRIPTION));
    double.launch(CHAT, CHAT_EXECUTABLE, Some(CHAT_DESCRIPTION));
    double.open(11, NOTES, "Garden plan");
    double.open(12, NOTES, "Reading list");
    double.open(21, CHAT, "Lunch thread");
    double
}

/// Moments counted from one start, so tests read in milliseconds.
#[derive(Debug, Clone, Copy)]
pub struct Moments(Instant);

impl Moments {
    #[must_use]
    pub fn now() -> Self {
        Self(Instant::now())
    }

    #[must_use]
    pub fn after(self, milliseconds: u64) -> Instant {
        self.0 + Duration::from_millis(milliseconds)
    }
}

/// A provider over the double with the standard timings and bounds.
#[must_use]
pub fn provider_for(double: &Win32Double) -> WindowProvider<Win32Double> {
    WindowProvider::new(
        double.clone(),
        ProviderTimings::STANDARD,
        ProviderBounds::STANDARD,
    )
}

/// A started provider, the moment it started, and what it sent then.
#[must_use]
pub fn started(double: &Win32Double) -> (WindowProvider<Win32Double>, Moments, Vec<Outgoing>) {
    let moments = Moments::now();
    let mut provider = provider_for(double);
    let opening = provider.start(moments.after(0));
    (provider, moments, opening)
}

/// The Things of the last snapshot sent.
#[must_use]
pub fn snapshot(outgoing: &[Outgoing]) -> Vec<ProvidedThing> {
    let snapshots: Vec<&Vec<ProvidedThing>> = outgoing
        .iter()
        .filter_map(|message| {
            if let Outgoing::Snapshot(things) = message {
                Some(things)
            } else {
                None
            }
        })
        .collect();
    snapshots
        .last()
        .map_or_else(Vec::new, |things| (*things).clone())
}

/// Every change sent, as one short line each: `added ID TITLE`, `changed ID
/// TITLE` or `removed ID`.
#[must_use]
pub fn change_lines(outgoing: &[Outgoing]) -> Vec<String> {
    let mut lines = Vec::new();
    for message in outgoing {
        let Outgoing::Changes(changes) = message else {
            continue;
        };
        for change in changes {
            lines.push(match change {
                ProviderChange::Removed { local_id } => format!("removed {}", local_id.as_str()),
                ProviderChange::Changed { thing } => {
                    format!(
                        "changed {} {}",
                        thing.local_id.as_str(),
                        thing.details.title.as_str()
                    )
                }
                ProviderChange::Added { thing } => {
                    format!(
                        "added {} {}",
                        thing.local_id.as_str(),
                        thing.details.title.as_str()
                    )
                }
            });
        }
    }
    lines
}

/// Every Thing added or changed, in order.
#[must_use]
pub fn changed_things(outgoing: &[Outgoing]) -> Vec<ProvidedThing> {
    let mut things = Vec::new();
    for message in outgoing {
        if let Outgoing::Changes(changes) = message {
            for change in changes {
                if let ProviderChange::Added { thing } | ProviderChange::Changed { thing } = change
                {
                    things.push(thing.clone());
                }
            }
        }
    }
    things
}

/// Every status sent: `None` for healthy, or the degraded reason.
#[must_use]
pub fn statuses(outgoing: &[Outgoing]) -> Vec<Option<DegradedReason>> {
    outgoing
        .iter()
        .filter_map(|message| match message {
            Outgoing::Status(ProviderStatus::Healthy) => Some(None),
            Outgoing::Status(ProviderStatus::Degraded { reason, .. }) => Some(Some(*reason)),
            Outgoing::Snapshot(_) | Outgoing::Changes(_) => None,
        })
        .collect()
}

/// The titles of Things, in order.
#[must_use]
pub fn titles(things: &[ProvidedThing]) -> Vec<String> {
    things
        .iter()
        .map(|thing| thing.details.title.to_string())
        .collect()
}

/// The local id of the Thing titled `title`.
#[must_use]
pub fn id_of(things: &[ProvidedThing], title: &str) -> LocalId {
    things
        .iter()
        .find(|thing| thing.details.title.as_str() == title)
        .map_or_else(
            || panic!("nothing titled {title}"),
            |thing| thing.local_id.clone(),
        )
}

/// Asserts that nothing was found, showing what was when it fails.
pub fn assert_none<Found: std::fmt::Debug>(found: &[Found]) {
    assert!(found.is_empty(), "{found:?}");
}

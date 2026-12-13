//! The windows the provider knows, each with its local id (section 4). It
//! matches each new reading of an application's windows against the last by
//! the platform's element equality, gives a window seen for the first time a
//! fresh local id, and reports what appeared, changed and vanished among the
//! windows the publishing rule admits.
//!
//! Local ids are never reused within a session, so a closed window's id can
//! never name a window opened later (WR13).

use std::collections::BTreeMap;

use tfii_protocol::generated::LocalId;

use crate::observability::{ProviderCounters, category};
use crate::provider_values::ProviderBounds;
use crate::publishing_rule::{
    Unpublishable, WindowFacts, constant_text, publishable_application, window_facts,
};
use crate::window_system::{ProcessIdentifier, RunningApplication, WindowReading};

/// A change among published windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEvent {
    /// A window became publishable: new, or newly titled, standard or
    /// minimised.
    Appeared {
        local_id: LocalId,
        facts: WindowFacts,
    },
    /// A published window's facts changed.
    Updated {
        local_id: LocalId,
        facts: WindowFacts,
    },
    /// A window that was ever published closed, or its application went.
    /// Its removal may already have been published.
    Vanished { local_id: LocalId },
    /// A published window is still open but stopped being publishable, as
    /// when its title is cleared for a moment.
    Withdrawn { local_id: LocalId },
}

/// Why a window the provider has seen is not published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Withheld {
    /// The publishing rule refuses the window itself.
    Rule(Unpublishable),
    /// The publishing rule refuses its application; counted once for the
    /// application, not once per window.
    Application,
    /// The published bound was reached.
    PublishedBound,
}

/// One window the provider has seen.
#[derive(Debug, Clone)]
struct TrackedWindow<Window> {
    local_id: LocalId,
    window: Window,
    /// The facts last read, when the window is published.
    published_facts: Option<WindowFacts>,
    /// Why it is not published, when it is not.
    withheld: Option<Withheld>,
    /// Whether it was ever published, so its closing is reported even while
    /// a withdrawal is still held.
    ever_published: bool,
}

/// The windows of one application, in the order it last reported them.
#[derive(Debug, Clone)]
struct TrackedApplication<Window> {
    application: RunningApplication,
    /// Why its windows are not published, when the rule refuses the
    /// application itself.
    refusal: Option<Unpublishable>,
    windows: Vec<TrackedWindow<Window>>,
}

/// Every window the provider knows, by application.
#[derive(Debug, Clone)]
pub struct WindowTracker<Window> {
    bounds: ProviderBounds,
    applications: BTreeMap<ProcessIdentifier, TrackedApplication<Window>>,
    next_serial: u64,
}

impl<Window: Clone + PartialEq> WindowTracker<Window> {
    #[must_use]
    pub fn new(bounds: ProviderBounds) -> Self {
        Self {
            bounds,
            applications: BTreeMap::new(),
            next_serial: 0,
        }
    }

    /// Applies a fresh reading of one application's windows.
    pub fn reconcile_application(
        &mut self,
        application: &RunningApplication,
        readings: Vec<WindowReading<Window>>,
        counters: &mut ProviderCounters,
    ) -> Vec<WindowEvent> {
        let previous = self.applications.remove(&application.process_id);
        let identity = publishable_application(application);
        let refusal = identity.as_ref().err().copied();
        let previous_refusal = previous.as_ref().and_then(|tracked| tracked.refusal);
        if let Some(reason) = refusal
            && previous_refusal != Some(reason)
        {
            counters.add(reason.category());
        }
        let mut unmatched = previous.map_or_else(Vec::new, |tracked| tracked.windows);
        let mut verdicts = Vec::with_capacity(readings.len());
        for reading in readings {
            let earlier = unmatched
                .iter()
                .position(|tracked| tracked.window == reading.window)
                .map(|index| unmatched.swap_remove(index));
            let verdict = match &identity {
                Ok(published_application) => {
                    window_facts(published_application, &reading).map_err(Withheld::Rule)
                }
                Err(_) => Err(Withheld::Application),
            };
            let tracked = earlier.unwrap_or_else(|| TrackedWindow {
                local_id: self.fresh_local_id(),
                window: reading.window,
                published_facts: None,
                withheld: None,
                ever_published: false,
            });
            verdicts.push((tracked, verdict));
        }
        let mut events: Vec<WindowEvent> = unmatched
            .into_iter()
            .filter(|closed| closed.ever_published)
            .map(|closed| WindowEvent::Vanished {
                local_id: closed.local_id,
            })
            .collect();
        // Windows already published keep their place; new ones take what
        // room the published bound leaves, in the application's order.
        let published_elsewhere = self.published_count();
        let staying = verdicts
            .iter()
            .filter(|(tracked, verdict)| tracked.published_facts.is_some() && verdict.is_ok())
            .count();
        let mut room = self
            .bounds
            .maximum_published_windows
            .saturating_sub(published_elsewhere + staying);
        let mut windows = Vec::with_capacity(verdicts.len());
        for (mut tracked, verdict) in verdicts {
            let verdict = match verdict {
                Ok(facts) if tracked.published_facts.is_none() => {
                    if room == 0 {
                        Err(Withheld::PublishedBound)
                    } else {
                        room -= 1;
                        Ok(facts)
                    }
                }
                other => other,
            };
            events.extend(Self::apply_verdict(&mut tracked, verdict, counters));
            windows.push(tracked);
        }
        self.applications.insert(
            application.process_id,
            TrackedApplication {
                application: application.clone(),
                refusal,
                windows,
            },
        );
        events
    }

    /// Records a window's new verdict, counting a newly withheld window by
    /// its reason, and says what changed among published windows.
    fn apply_verdict(
        tracked: &mut TrackedWindow<Window>,
        verdict: Result<WindowFacts, Withheld>,
        counters: &mut ProviderCounters,
    ) -> Option<WindowEvent> {
        match verdict {
            Ok(facts) => {
                tracked.withheld = None;
                let event = match &tracked.published_facts {
                    None => Some(WindowEvent::Appeared {
                        local_id: tracked.local_id.clone(),
                        facts: facts.clone(),
                    }),
                    Some(earlier) if *earlier != facts => Some(WindowEvent::Updated {
                        local_id: tracked.local_id.clone(),
                        facts: facts.clone(),
                    }),
                    Some(_) => None,
                };
                tracked.published_facts = Some(facts);
                tracked.ever_published = true;
                event
            }
            Err(withheld) => {
                if tracked.withheld != Some(withheld) {
                    match withheld {
                        Withheld::Rule(reason) => counters.add(reason.category()),
                        Withheld::PublishedBound => {
                            counters.add(category::WINDOWS_PAST_PUBLISHED_BOUND);
                        }
                        Withheld::Application => {}
                    }
                }
                tracked.withheld = Some(withheld);
                tracked
                    .published_facts
                    .take()
                    .map(|_| WindowEvent::Withdrawn {
                        local_id: tracked.local_id.clone(),
                    })
            }
        }
    }

    fn fresh_local_id(&mut self) -> LocalId {
        self.next_serial += 1;
        constant_text(&format!("window-{}", self.next_serial))
    }

    fn published_count(&self) -> usize {
        self.applications
            .values()
            .flat_map(|tracked| tracked.windows.iter())
            .filter(|window| window.published_facts.is_some())
            .count()
    }

    /// Forgets an application that has gone, with all its windows.
    pub fn forget_application(&mut self, process_id: ProcessIdentifier) -> Vec<WindowEvent> {
        self.applications
            .remove(&process_id)
            .map_or_else(Vec::new, |tracked| tracked.windows)
            .into_iter()
            .filter(|window| window.ever_published)
            .map(|window| WindowEvent::Vanished {
                local_id: window.local_id,
            })
            .collect()
    }

    /// Forgets every window, as when the permission is lost. Local ids are
    /// still never reused.
    pub fn forget_everything(&mut self) {
        self.applications.clear();
    }

    /// The applications being tracked.
    #[must_use]
    pub fn tracked_applications(&self) -> Vec<ProcessIdentifier> {
        self.applications.keys().copied().collect()
    }

    /// A tracked application as it was last listed.
    #[must_use]
    pub fn application(&self, process_id: ProcessIdentifier) -> Option<&RunningApplication> {
        self.applications
            .get(&process_id)
            .map(|tracked| &tracked.application)
    }

    /// Records a tracked application's latest listing, as when it is renamed
    /// within the same launch. Its windows are reread under it next time.
    pub fn refresh_application(&mut self, application: &RunningApplication) {
        if let Some(tracked) = self.applications.get_mut(&application.process_id) {
            tracked.application = application.clone();
        }
    }

    /// Every published window, in application then window order.
    #[must_use]
    pub fn published(&self) -> Vec<(LocalId, WindowFacts)> {
        self.applications
            .values()
            .flat_map(|tracked| tracked.windows.iter())
            .filter_map(|window| {
                window
                    .published_facts
                    .clone()
                    .map(|facts| (window.local_id.clone(), facts))
            })
            .collect()
    }

    /// The window, its application and its last facts for a published local
    /// id.
    #[must_use]
    pub fn published_window(
        &self,
        local_id: &LocalId,
    ) -> Option<(ProcessIdentifier, Window, WindowFacts)> {
        self.applications.iter().find_map(|(process_id, tracked)| {
            tracked.windows.iter().find_map(|window| {
                let facts = window.published_facts.as_ref()?;
                (window.local_id == *local_id)
                    .then(|| (*process_id, window.window.clone(), facts.clone()))
            })
        })
    }
}

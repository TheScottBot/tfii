//! The in memory window system every test runs the provider against, in
//! place of the Accessibility API (WE7: the provider is tested with the
//! Accessibility layer behind a test double, needing no permission). Tests
//! change its applications and windows as a user would, then let the
//! provider read them. Every name is invented (datum 0.17 item 17).

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::{Pin, pin};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(unix)]
use tfii_provider_contract::waits::within_backstop;
use tfii_provider_macos_windows::clock::Clock;
use tfii_provider_macos_windows::provider_values::STANDARD_WINDOW_SUBROLE;
use tfii_provider_macos_windows::window_system::{
    PlatformSignal, ProcessIdentifier, ProviderWaker, ReadFailure, RunningApplication, StepFailure,
    WindowFrame, WindowReading, WindowSystem,
};

/// The double's reference to a window: a number the test chooses.
pub type DoubleWindow = u64;

/// One window as the double holds it.
#[derive(Debug, Clone)]
pub struct DoubleWindowState {
    pub window: DoubleWindow,
    pub title: Option<String>,
    pub subrole: Option<String>,
    pub minimised: bool,
    pub frame: Option<WindowFrame>,
}

/// One running application as the double holds it.
#[derive(Debug, Clone)]
pub struct DoubleApplication {
    pub application: RunningApplication,
    pub windows: Vec<DoubleWindowState>,
    /// Reads time out, as from a hung application.
    pub unresponsive: bool,
}

/// One step a focus took, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusStep {
    Unminimised(DoubleWindow),
    Activated(ProcessIdentifier),
    Raised(DoubleWindow),
    AwaitedActivation(ProcessIdentifier),
}

/// What the double's Accessibility permission is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DoublePermission {
    #[default]
    Missing,
    Granted,
    /// Every read is refused as `apiDisabled` although the process reports
    /// itself trusted, as tccd does for a stale grant (WF14).
    StaleGrant,
}

/// What one permission covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PermissionScope {
    /// Every application or none, as before macOS 27.3.
    #[default]
    AllOrNone,
    /// Each application the person chooses.
    EachApplication,
}

/// Everything the double knows and has been asked.
#[derive(Debug, Default)]
pub struct DoubleState {
    pub permission: DoublePermission,
    pub permission_scope: PermissionScope,
    /// Applications the person has not allowed, while others may be.
    pub refused: BTreeSet<ProcessIdentifier>,
    /// Applications whose permission alone was asked after, in order.
    pub permission_checks: Vec<ProcessIdentifier>,
    /// How many times macOS was asked for the permission.
    pub permission_requests: usize,
    pub applications: Vec<DoubleApplication>,
    /// Applications whose observers cannot be created yet.
    pub unwatchable: BTreeSet<ProcessIdentifier>,
    pub watched: BTreeSet<ProcessIdentifier>,
    /// Applications that accept the activation request but never become
    /// active (WF8).
    pub never_activate: BTreeSet<ProcessIdentifier>,
    /// Raising fails as refused.
    pub refuse_raise: bool,
    pub active_application: Option<ProcessIdentifier>,
    pub focus_steps: Vec<FocusStep>,
    /// Applications read, in order, and the largest limit asked for.
    pub reads: Vec<ProcessIdentifier>,
    pub largest_read_limit: usize,
    pub signals: Vec<PlatformSignal>,
    pub woken: bool,
    /// Launches so far, the source of each launch's identity.
    pub launches: u64,
    /// Platform failure categories waiting to be reported.
    pub failures: Vec<&'static str>,
    /// Applications whose observers were dropped, in order.
    pub forgotten: Vec<ProcessIdentifier>,
    /// While set, every read waits once begun, as on an application that has
    /// not answered yet, but for so many let go on.
    pub reads_held_but_for: Option<usize>,
    /// Reads begun, counted before a read waits.
    pub reads_begun: usize,
    /// Every wake of the provider's thread: the session wakes it once for
    /// each focus request it hands over.
    pub wakes: usize,
    /// How far the clock has been moved. It moves only by hand, or by a step
    /// that takes time.
    pub elapsed: Duration,
    /// Until when the provider's thread waits for signals, while it does.
    pub waiting_until: Option<Duration>,
    /// Every line the provider's driver wrote.
    #[cfg(unix)]
    pub lines: Vec<String>,
    /// The provider's driver has returned.
    #[cfg(unix)]
    pub driver_ended: bool,
}

impl DoubleState {
    fn application(&self, process_id: ProcessIdentifier) -> Option<&DoubleApplication> {
        self.applications
            .iter()
            .find(|candidate| candidate.application.process_id == process_id)
    }

    fn application_mut(&mut self, process_id: ProcessIdentifier) -> &mut DoubleApplication {
        self.applications
            .iter_mut()
            .find(|candidate| candidate.application.process_id == process_id)
            .unwrap_or_else(|| panic!("no double application {process_id}"))
    }

    fn window_mut(&mut self, window: DoubleWindow) -> Option<&mut DoubleWindowState> {
        self.applications
            .iter_mut()
            .flat_map(|application| application.windows.iter_mut())
            .find(|candidate| candidate.window == window)
    }

    /// The provider's thread waits, having taken every signal and wake.
    #[cfg(unix)]
    #[must_use]
    pub fn idle(&self) -> bool {
        self.signals.is_empty()
            && !self.woken
            && self
                .waiting_until
                .is_some_and(|deadline| deadline > self.elapsed)
    }

    fn read_refused(&self, process_id: ProcessIdentifier) -> bool {
        self.permission != DoublePermission::Granted || self.refused.contains(&process_id)
    }

    fn step_refused(&self, window: DoubleWindow) -> bool {
        let owner = self.applications.iter().find(|application| {
            application
                .windows
                .iter()
                .any(|candidate| candidate.window == window)
        });
        self.read_refused(owner.map_or(0, |found| found.application.process_id))
    }
}

struct DoubleShared {
    state: Mutex<DoubleState>,
    /// When the double's clock reads zero.
    started: Instant,
    /// Tells threads of each change.
    changed: Condvar,
    /// Tells tasks of each change.
    told: tokio::sync::Notify,
}

impl DoubleShared {
    fn change<Answer>(&self, change: impl FnOnce(&mut DoubleState) -> Answer) -> Answer {
        let answer = change(&mut lock(self));
        self.tell();
        answer
    }

    fn tell(&self) {
        self.changed.notify_all();
        self.told.notify_waiters();
    }

    /// Completes once `condition` holds.
    async fn reach(&self, condition: impl Fn(&DoubleState) -> bool) {
        loop {
            // Enabled before the look, so no change between the look and the
            // wait is missed.
            let mut told = pin!(self.told.notified());
            told.as_mut().enable();
            if condition(&lock(self)) {
                return;
            }
            told.await;
        }
    }
}

/// The double's clock, moved by [`WindowSystemDouble::advance`].
impl Clock for DoubleShared {
    fn now(&self) -> Instant {
        self.started + lock(self).elapsed
    }

    fn sleep_until(&self, deadline: Instant) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(self.reach(move |state| self.started + state.elapsed >= deadline))
    }
}

/// The double. Clones share one state, so a test keeps a clone to change the
/// world while the provider owns another.
#[derive(Clone)]
pub struct WindowSystemDouble {
    shared: Arc<DoubleShared>,
}

struct DoubleWaker {
    shared: Arc<DoubleShared>,
}

impl ProviderWaker for DoubleWaker {
    fn wake(&self) {
        self.shared.change(|state| {
            state.woken = true;
            state.wakes += 1;
        });
    }
}

fn lock(shared: &DoubleShared) -> MutexGuard<'_, DoubleState> {
    shared
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl WindowSystemDouble {
    /// A double whose process is trusted, with no applications.
    #[must_use]
    pub fn trusted() -> Self {
        let double = Self::untrusted();
        double.change(|state| state.permission = DoublePermission::Granted);
        double
    }

    /// The person allows every application but these, as from macOS 27.3.
    pub fn choose_all_but(&self, refused: &[ProcessIdentifier]) {
        self.change(|state| {
            state.permission_scope = PermissionScope::EachApplication;
            state.refused = refused.iter().copied().collect();
        });
    }

    /// A double whose process holds no Accessibility grant.
    #[must_use]
    pub fn untrusted() -> Self {
        Self {
            shared: Arc::new(DoubleShared {
                state: Mutex::new(DoubleState::default()),
                started: Instant::now(),
                changed: Condvar::new(),
                told: tokio::sync::Notify::new(),
            }),
        }
    }

    /// Changes the double's state.
    pub fn change<Answer>(&self, change: impl FnOnce(&mut DoubleState) -> Answer) -> Answer {
        self.shared.change(change)
    }

    /// Reads the double's state.
    pub fn inspect<Answer>(&self, inspect: impl FnOnce(&DoubleState) -> Answer) -> Answer {
        inspect(&lock(&self.shared))
    }

    /// The clock the provider and its session read.
    #[must_use]
    pub fn clock(&self) -> Arc<dyn Clock> {
        Arc::clone(&self.shared) as Arc<dyn Clock>
    }

    #[must_use]
    pub fn now(&self) -> Instant {
        self.shared.now()
    }

    /// Moves the clock on, as a step that takes `by` does.
    #[cfg(unix)]
    pub fn advance(&self, by: Duration) {
        self.change(|state| state.elapsed += by);
    }

    /// Waits until `condition` holds of the double.
    #[cfg(unix)]
    pub async fn wait_for(&self, awaited: &str, condition: impl Fn(&DoubleState) -> bool) {
        within_backstop(awaited, self.shared.reach(condition)).await;
    }

    /// Waits until the provider's thread has done all it can at this time,
    /// or its driver has returned. True while it is still driven.
    #[cfg(unix)]
    pub async fn wait_until_idle(&self) -> bool {
        self.wait_for("the provider's thread to come back and wait", |state| {
            state.idle() || state.driver_ended
        })
        .await;
        !self.inspect(|state| state.driver_ended)
    }

    /// As [`Self::wait_until_idle`], then moves the clock to the moment the
    /// provider waits for, so what is due then is done.
    #[cfg(unix)]
    pub async fn run_to_next_deadline(&self) -> bool {
        let driven = self.wait_until_idle().await;
        self.change(|state| {
            if let Some(deadline) = state.waiting_until {
                state.elapsed = state.elapsed.max(deadline);
            }
        });
        driven
    }

    /// Reports `signal`, moves the clock on to the read it makes due, and
    /// waits until that read has begun; it is held there.
    #[cfg(unix)]
    pub async fn hold_the_read_after(&self, signal: PlatformSignal) {
        let begun = self.change(|state| {
            state.reads_held_but_for = Some(0);
            state.reads_begun
        });
        self.signal(signal);
        self.run_to_next_deadline().await;
        self.wait_for("the read to begin", |state| state.reads_begun > begun)
            .await;
    }

    /// Lets the held read go on, and every later one.
    #[cfg(unix)]
    pub fn let_reads_go(&self) {
        self.change(|state| state.reads_held_but_for = None);
    }

    /// Counts a read begun, and waits while reads are held.
    pub fn begin_read(&self) {
        self.change(|state| state.reads_begun += 1);
        let mut state = lock(&self.shared);
        while let Some(let_go) = state.reads_held_but_for {
            if let_go > 0 {
                state.reads_held_but_for = Some(let_go - 1);
                return;
            }
            state = self
                .shared
                .changed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    /// Launches an application with no windows. Each launch has its own
    /// identity, as a relaunch under a reused process id does.
    pub fn launch(&self, process_id: ProcessIdentifier, bundle_identifier: &str, name: &str) {
        let launch_identity = self.change(|state| {
            state.launches += 1;
            state.launches
        });
        self.launch_application(RunningApplication {
            process_id,
            bundle_identifier: Some(bundle_identifier.to_owned()),
            display_name: Some(name.to_owned()),
            launch_identity,
        });
    }

    /// Launches an application exactly as described.
    pub fn launch_application(&self, application: RunningApplication) {
        self.change(|state| {
            state.applications.push(DoubleApplication {
                application,
                windows: Vec::new(),
                unresponsive: false,
            });
        });
    }

    /// Opens a standard window with a title.
    pub fn open(&self, process_id: ProcessIdentifier, window: DoubleWindow, title: &str) {
        self.open_window(
            process_id,
            DoubleWindowState {
                window,
                title: Some(title.to_owned()),
                subrole: Some(STANDARD_WINDOW_SUBROLE.to_owned()),
                minimised: false,
                frame: Some(WindowFrame {
                    left: 10.0,
                    top: 20.0,
                    width: 800.0,
                    height: 600.0,
                }),
            },
        );
    }

    /// Opens a window exactly as described.
    pub fn open_window(&self, process_id: ProcessIdentifier, window: DoubleWindowState) {
        self.change(|state| state.application_mut(process_id).windows.push(window));
    }

    pub fn retitle(&self, window: DoubleWindow, title: Option<&str>) {
        self.change(|state| {
            if let Some(found) = state.window_mut(window) {
                found.title = title.map(str::to_owned);
            }
        });
    }

    pub fn set_minimised(&self, window: DoubleWindow, minimised: bool) {
        self.change(|state| {
            if let Some(found) = state.window_mut(window) {
                found.minimised = minimised;
            }
        });
    }

    pub fn close(&self, window: DoubleWindow) {
        self.change(|state| {
            for application in &mut state.applications {
                application
                    .windows
                    .retain(|candidate| candidate.window != window);
            }
        });
    }

    pub fn terminate(&self, process_id: ProcessIdentifier) {
        self.change(|state| {
            state
                .applications
                .retain(|candidate| candidate.application.process_id != process_id);
        });
    }

    /// Queues a signal as an observer or the workspace would deliver it. Only
    /// the session tests send one, and they run on Unix alone.
    #[cfg(unix)]
    pub fn signal(&self, signal: PlatformSignal) {
        self.change(|state| state.signals.push(signal));
    }

    #[must_use]
    pub fn minimised(&self, window: DoubleWindow) -> bool {
        self.inspect(|state| {
            state
                .applications
                .iter()
                .flat_map(|application| application.windows.iter())
                .any(|candidate| candidate.window == window && candidate.minimised)
        })
    }

    #[must_use]
    pub fn focus_steps(&self) -> Vec<FocusStep> {
        self.inspect(|state| state.focus_steps.clone())
    }

    #[must_use]
    pub fn reads(&self) -> Vec<ProcessIdentifier> {
        self.inspect(|state| state.reads.clone())
    }
}

impl WindowSystem for WindowSystemDouble {
    type Window = DoubleWindow;

    fn accessibility_trusted(&mut self) -> bool {
        self.inspect(|state| state.permission != DoublePermission::Missing)
    }

    fn permission_is_per_application(&self) -> bool {
        self.inspect(|state| state.permission_scope == PermissionScope::EachApplication)
    }

    fn application_allowed(&mut self, application: &RunningApplication) -> bool {
        self.change(|state| {
            state.permission_checks.push(application.process_id);
            application.bundle_identifier.is_none() || !state.read_refused(application.process_id)
        })
    }

    fn ask_for_permission(&mut self) {
        self.change(|state| state.permission_requests += 1);
    }

    fn regular_applications(&mut self) -> Vec<RunningApplication> {
        self.inspect(|state| {
            state
                .applications
                .iter()
                .map(|application| application.application.clone())
                .collect()
        })
    }

    fn windows_of(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
    ) -> Result<Vec<WindowReading<DoubleWindow>>, ReadFailure> {
        self.begin_read();
        self.change(|state| {
            state.reads.push(process_id);
            state.largest_read_limit = state.largest_read_limit.max(limit);
            if state.read_refused(process_id) {
                return Err(ReadFailure::PermissionMissing);
            }
            let application = state
                .application(process_id)
                .ok_or(ReadFailure::ApplicationGone)?;
            if application.unresponsive {
                return Err(ReadFailure::ApplicationUnresponsive);
            }
            Ok(application
                .windows
                .iter()
                .take(limit)
                .map(|window| WindowReading {
                    window: window.window,
                    title: window.title.clone(),
                    subrole: window.subrole.clone(),
                    minimised: window.minimised,
                    frame: window.frame,
                })
                .collect())
        })
    }

    fn watch_application(&mut self, process_id: ProcessIdentifier) -> Result<(), ReadFailure> {
        self.change(|state| {
            if state.read_refused(process_id) {
                return Err(ReadFailure::PermissionMissing);
            }
            if state.unwatchable.contains(&process_id) {
                return Err(ReadFailure::ApplicationUnresponsive);
            }
            state.watched.insert(process_id);
            Ok(())
        })
    }

    /// Asks `interrupted` before each window, as the platform asks between
    /// one window's messages and the next.
    fn windows_of_until(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Option<Result<Vec<WindowReading<DoubleWindow>>, ReadFailure>> {
        let read = self.windows_of(process_id, limit);
        if let Ok(readings) = &read {
            for _ in readings {
                if interrupted() {
                    return None;
                }
            }
        }
        Some(read)
    }

    fn forget_application(&mut self, process_id: ProcessIdentifier) {
        self.change(|state| {
            state.forgotten.push(process_id);
            state.watched.remove(&process_id);
        });
    }

    fn unminimise(&mut self, window: &DoubleWindow) -> Result<(), StepFailure> {
        self.change(|state| {
            if state.step_refused(*window) {
                return Err(StepFailure::PermissionMissing);
            }
            let found = state.window_mut(*window).ok_or(StepFailure::WindowGone)?;
            found.minimised = false;
            state.focus_steps.push(FocusStep::Unminimised(*window));
            Ok(())
        })
    }

    fn activate(&mut self, process_id: ProcessIdentifier) -> bool {
        self.change(|state| {
            state.focus_steps.push(FocusStep::Activated(process_id));
            let running = state.application(process_id).is_some();
            if running && !state.never_activate.contains(&process_id) {
                state.active_application = Some(process_id);
            }
            running
        })
    }

    fn raise(&mut self, window: &DoubleWindow) -> Result<(), StepFailure> {
        self.change(|state| {
            if state.step_refused(*window) {
                return Err(StepFailure::PermissionMissing);
            }
            if state.window_mut(*window).is_none() {
                return Err(StepFailure::WindowGone);
            }
            if state.refuse_raise {
                return Err(StepFailure::Refused);
            }
            state.focus_steps.push(FocusStep::Raised(*window));
            Ok(())
        })
    }

    fn wait_until_active(&mut self, process_id: ProcessIdentifier, within: Duration) -> bool {
        let _ = within;
        self.change(|state| {
            state
                .focus_steps
                .push(FocusStep::AwaitedActivation(process_id));
            state.active_application == Some(process_id)
        })
    }

    fn wait_for_signals(&mut self, timeout: Duration) -> Vec<PlatformSignal> {
        let mut state = lock(&self.shared);
        let deadline = state.elapsed + timeout;
        while state.signals.is_empty() && !state.woken && state.elapsed < deadline {
            if state.waiting_until != Some(deadline) {
                state.waiting_until = Some(deadline);
                self.shared.told.notify_waiters();
            }
            state = self
                .shared
                .changed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        state.waiting_until = None;
        state.woken = false;
        std::mem::take(&mut state.signals)
    }

    fn waker(&self) -> Arc<dyn ProviderWaker> {
        Arc::new(DoubleWaker {
            shared: Arc::clone(&self.shared),
        })
    }

    fn drain_failures(&mut self) -> Vec<&'static str> {
        self.change(|state| std::mem::take(&mut state.failures))
    }
}

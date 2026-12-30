//! The narrow surface between the provider's logic and the platform (section
//! 9). Everything the provider asks of macOS goes through [`WindowSystem`], so
//! the logic is tested against an in memory double with no Accessibility
//! permission, and the one implementation that calls the Accessibility API
//! (`accessibility`, macOS only) holds every `unsafe` block in the product.
//!
//! The trait speaks in plain values: the platform reports what it read, and
//! the provider decides what is published, coalesced and focused.

use std::sync::Arc;
use std::time::Duration;

/// An operating system process id, as the workspace reports it for a running
/// application.
pub type ProcessIdentifier = u32;

/// A regular application the workspace lists: one with a Dock icon and a menu
/// bar, the only kind whose windows a user would search for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningApplication {
    pub process_id: ProcessIdentifier,
    /// Absent for an application without an `Info.plist`.
    pub bundle_identifier: Option<String>,
    /// The localised name, absent when the application gives none.
    pub display_name: Option<String>,
    /// Which launch of the application this is. A process id can be reused
    /// by a later process, so an application is known by its process id and
    /// this together: on macOS, the process's start time as the kernel
    /// records it, or zero when it cannot be read, which the provider treats
    /// as unknown and observes afresh at each change of the list.
    pub launch_identity: u64,
}

/// A window's frame in screen points, as the Accessibility API reports its
/// position and size. Fractional, because the API reports floating point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowFrame {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// One window as read from its application's accessibility element.
///
/// `window` is the platform's own reference to it, compared by the platform's
/// equality: the Accessibility API gives a window no stable number (Plan
/// record, section 5), so the provider recognises a window it has seen before
/// only by asking whether two references name the same element.
#[derive(Debug, Clone)]
pub struct WindowReading<Window> {
    pub window: Window,
    /// Absent when the attribute could not be read.
    pub title: Option<String>,
    /// Absent when the attribute could not be read.
    pub subrole: Option<String>,
    /// False when the attribute could not be read, since a window that cannot
    /// say it is minimised is shown as it is found.
    pub minimised: bool,
    /// Absent when either the position or the size could not be read.
    pub frame: Option<WindowFrame>,
}

/// Why an application's windows could not be read or watched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadFailure {
    /// The Accessibility API refused the call: this process is not a trusted
    /// client, tccd refuses a stale grant (WF14), or, from macOS 27.3, the
    /// person has not allowed this one application.
    PermissionMissing,
    /// The application did not answer within the messaging timeout.
    ApplicationUnresponsive,
    /// The application has gone.
    ApplicationGone,
    /// Any other refusal, named by its category only.
    Other,
}

/// Why one step of a focus failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepFailure {
    PermissionMissing,
    /// The window's element is no longer valid: the window has closed.
    WindowGone,
    /// The application refused or did not answer.
    Refused,
}

/// What woke the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlatformSignal {
    /// An application launched or terminated.
    ApplicationsChanged,
    /// An accessibility observer reported a window of this application
    /// created, destroyed, retitled, focused, minimised or restored.
    WindowsChanged(ProcessIdentifier),
}

/// Wakes the thread that drives the provider, from any thread, so a focus
/// request or the end of the session is seen without waiting for the next
/// deadline.
pub trait ProviderWaker: Send + Sync {
    fn wake(&self);
}

/// The platform, as the provider needs it.
pub trait WindowSystem {
    /// The platform's reference to one window.
    type Window: Clone + PartialEq;

    /// Whether this process is a trusted Accessibility client. Never prompts.
    /// Where the permission is given application by application, it is so
    /// with one application allowed, which may not even be running.
    fn accessibility_trusted(&mut self) -> bool;

    /// Whether the permission can be given for some applications and not for
    /// others, as from macOS 27.3. A refusal is then one application's while
    /// the process is still trusted; otherwise it is always the loss of the
    /// whole permission.
    fn permission_is_per_application(&self) -> bool {
        false
    }

    /// Whether the person allows this process to read `application`, asked
    /// without sending the application anything. True when that cannot be
    /// asked, so the read itself is tried. Never prompts.
    fn application_allowed(&mut self, application: &RunningApplication) -> bool {
        let _ = application;
        true
    }

    /// Asks macOS for the permission, which may show the person a dialog and
    /// lists this program where the permission is given. Called only when the
    /// provider was told to ask.
    fn ask_for_permission(&mut self) {}

    /// The regular applications running now.
    fn regular_applications(&mut self) -> Vec<RunningApplication>;

    /// The windows of one application, at most `limit` of them; the rest are
    /// not read, so a misbehaving application cannot make one read unbounded.
    ///
    /// # Errors
    ///
    /// As [`ReadFailure`].
    fn windows_of(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
    ) -> Result<Vec<WindowReading<Self::Window>>, ReadFailure>;

    /// As [`Self::windows_of`], asking `interrupted` between one window's
    /// messages and the next and giving up, with `None`, as soon as it says
    /// so: an application slow to answer each message would otherwise hold
    /// a waiting focus for the whole read. Nothing of a read given up is
    /// returned, so no window is ever published half read. By default the
    /// read is never given up.
    fn windows_of_until(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Option<Result<Vec<WindowReading<Self::Window>>, ReadFailure>> {
        let _ = interrupted;
        Some(self.windows_of(process_id, limit))
    }

    /// Starts observing one application's windows, so changes arrive as
    /// [`PlatformSignal::WindowsChanged`].
    ///
    /// # Errors
    ///
    /// As [`ReadFailure`]; the provider retries at its next resync.
    fn watch_application(&mut self, process_id: ProcessIdentifier) -> Result<(), ReadFailure>;

    /// Stops observing an application that has gone.
    fn forget_application(&mut self, process_id: ProcessIdentifier);

    /// Restores a minimised window.
    ///
    /// # Errors
    ///
    /// As [`StepFailure`].
    fn unminimise(&mut self, window: &Self::Window) -> Result<(), StepFailure>;

    /// Asks the application to activate. True when the request was sent,
    /// which does not mean it was honoured (WF8).
    fn activate(&mut self, process_id: ProcessIdentifier) -> bool;

    /// Raises the window and makes it its application's main window.
    ///
    /// # Errors
    ///
    /// As [`StepFailure`].
    fn raise(&mut self, window: &Self::Window) -> Result<(), StepFailure>;

    /// Whether the application is active, waiting at most `within` for it to
    /// become so (section 9: a raise whose application does not become active
    /// is a failed focus, never assumed to have worked).
    fn wait_until_active(&mut self, process_id: ProcessIdentifier, within: Duration) -> bool;

    /// Waits at most `timeout` for something to happen, and returns what did.
    /// A call to the [`ProviderWaker`] ends the wait early with no signal.
    fn wait_for_signals(&mut self, timeout: Duration) -> Vec<PlatformSignal>;

    /// The waker for this system's waits.
    fn waker(&self) -> Arc<dyn ProviderWaker>;

    /// The categories of the platform's own failures since last asked, for
    /// the provider to count and log: a messaging timeout that could not be
    /// set, for one. Bounded by the resyncs between two calls.
    fn drain_failures(&mut self) -> Vec<&'static str> {
        Vec::new()
    }
}

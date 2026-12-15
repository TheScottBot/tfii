//! The in memory Win32 every test runs the provider against (WE11: the
//! provider is tested with the Win32 layer behind a test double). Tests open,
//! change and close windows as a user would, decide how Windows answers a
//! request for the foreground, and look at what the provider asked. Every
//! executable, description and title is invented (datum 0.17 item 17).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use tfii_provider_win32_windows::window_system::{
    Cloaking, DescribeFailure, Elevation, ForegroundObservation, InFront, PlatformLimitation,
    ProcessDescription, ProcessIdentifier, WindowHandle, WindowReading, WindowRectangle,
    WindowStyles, WindowSystem,
};

/// How the double's Windows answers `SetForegroundWindow`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ForegroundAnswer {
    /// The window comes to the front, and the call returns true.
    #[default]
    Grant,
    /// Nothing changes, and the call returns false, as when the foreground
    /// lock refuses a background process (WF17).
    Refuse,
    /// The call returns true but another window stays in front.
    ClaimButKeepAnother,
    /// The call returns true and this window comes to the front instead,
    /// as a modal dialog the target shows takes the foreground.
    FrontInstead(WindowHandle),
}

/// Everything the double holds and has been asked.
#[derive(Debug, Default)]
pub struct Desk {
    /// Top level windows in `EnumWindows` order.
    pub windows: Vec<WindowReading>,
    pub processes: BTreeMap<ProcessIdentifier, Result<ProcessDescription, DescribeFailure>>,
    pub elevated: BTreeSet<ProcessIdentifier>,
    pub limitations: Vec<PlatformLimitation>,
    pub foreground: Option<WindowHandle>,
    /// Each owned window's owner (`GetWindow` with `GW_OWNER`).
    pub owners: BTreeMap<WindowHandle, WindowHandle>,
    pub foreground_answer: ForegroundAnswer,
    /// A restore request is accepted but the window stays minimised.
    pub restore_ignored: bool,
    /// What the provider asked, in order.
    pub restored: Vec<WindowHandle>,
    pub foreground_requests: Vec<WindowHandle>,
    pub described: Vec<ProcessIdentifier>,
    pub elevation_reads: Vec<ProcessIdentifier>,
    pub enumerations: usize,
    pub window_reads: usize,
}

impl Desk {
    fn window(&self, window: WindowHandle) -> Option<&WindowReading> {
        self.windows.iter().find(|reading| reading.window == window)
    }

    fn window_mut(&mut self, window: WindowHandle) -> &mut WindowReading {
        self.windows
            .iter_mut()
            .find(|reading| reading.window == window)
            .unwrap_or_else(|| panic!("the double has no window {window}"))
    }
}

/// The double. Clones share one desk, so a test keeps a clone to change the
/// world while the provider owns another.
#[derive(Clone, Default)]
pub struct Win32Double {
    desk: Arc<Mutex<Desk>>,
}

impl Win32Double {
    pub fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A process running `executable`, described as `description`.
    pub fn launch(
        &self,
        process_id: ProcessIdentifier,
        executable: &str,
        description: Option<&str>,
    ) {
        self.desk().processes.insert(
            process_id,
            Ok(ProcessDescription {
                executable_name: executable.to_owned(),
                file_description: description.map(str::to_owned),
            }),
        );
    }

    /// Opens an ordinary window at the bottom of the order: visible, top
    /// level, unowned, not cloaked, 800 by 600.
    pub fn open(&self, window: WindowHandle, process_id: ProcessIdentifier, title: &str) {
        self.desk()
            .windows
            .push(ordinary_window(window, process_id, title));
    }

    /// Changes one window as `change` says.
    pub fn change(&self, window: WindowHandle, change: impl FnOnce(&mut WindowReading)) {
        change(self.desk().window_mut(window));
    }

    pub fn retitle(&self, window: WindowHandle, title: Option<&str>) {
        self.change(window, |reading| reading.title = title.map(str::to_owned));
    }

    pub fn close(&self, window: WindowHandle) {
        self.desk()
            .windows
            .retain(|reading| reading.window != window);
    }

    pub fn minimised(&self, window: WindowHandle) -> bool {
        self.desk()
            .window(window)
            .is_some_and(|reading| reading.minimised)
    }
}

/// An ordinary window as the double first opens it.
#[must_use]
pub fn ordinary_window(
    window: WindowHandle,
    process_id: ProcessIdentifier,
    title: &str,
) -> WindowReading {
    WindowReading {
        window,
        process_id,
        title: Some(title.to_owned()),
        visible: true,
        styles: WindowStyles::default(),
        owned: false,
        minimised: false,
        rectangle: Some(WindowRectangle {
            left: 10,
            top: 20,
            right: 810,
            bottom: 620,
        }),
        cloaking: Cloaking::NotCloaked,
        frame_host: None,
    }
}

impl WindowSystem for Win32Double {
    fn top_level_windows(&mut self, limit: usize) -> Vec<WindowHandle> {
        let mut desk = self.desk();
        desk.enumerations += 1;
        desk.windows
            .iter()
            .take(limit)
            .map(|reading| reading.window)
            .collect()
    }

    fn read_window(&mut self, window: WindowHandle) -> Option<WindowReading> {
        let mut desk = self.desk();
        desk.window_reads += 1;
        desk.window(window).cloned()
    }

    fn describe_process(
        &mut self,
        process_id: ProcessIdentifier,
    ) -> Result<ProcessDescription, DescribeFailure> {
        let mut desk = self.desk();
        desk.described.push(process_id);
        desk.processes
            .get(&process_id)
            .cloned()
            .unwrap_or(Err(DescribeFailure::Gone))
    }

    fn limitations(&mut self) -> Vec<PlatformLimitation> {
        self.desk().limitations.clone()
    }

    fn restore(&mut self, window: WindowHandle) {
        let mut desk = self.desk();
        desk.restored.push(window);
        if !desk.restore_ignored {
            desk.window_mut(window).minimised = false;
        }
    }

    fn bring_to_foreground(&mut self, window: WindowHandle) -> bool {
        let mut desk = self.desk();
        desk.foreground_requests.push(window);
        match desk.foreground_answer {
            ForegroundAnswer::Grant => {
                desk.foreground = Some(window);
                true
            }
            ForegroundAnswer::Refuse => false,
            ForegroundAnswer::ClaimButKeepAnother => true,
            ForegroundAnswer::FrontInstead(instead) => {
                desk.foreground = Some(instead);
                true
            }
        }
    }

    fn observe(&mut self, window: WindowHandle) -> ForegroundObservation {
        let desk = self.desk();
        let reading = desk.window(window);
        ForegroundObservation {
            exists: reading.is_some(),
            process_id: reading.map_or(0, |reading| reading.process_id),
            in_front: in_front(&desk, window),
            minimised: reading.is_some_and(|reading| reading.minimised),
        }
    }

    fn elevation(&mut self, process_id: ProcessIdentifier) -> Elevation {
        let mut desk = self.desk();
        desk.elevation_reads.push(process_id);
        if desk.elevated.contains(&process_id) {
            Elevation::Elevated
        } else {
            Elevation::NotElevated
        }
    }
}

/// How the foreground stands to `target`, following owners as Win32 does.
fn in_front(desk: &Desk, target: WindowHandle) -> InFront {
    let Some(foreground) = desk.foreground else {
        return InFront::Other;
    };
    if foreground == target {
        return InFront::Target;
    }
    let mut current = foreground;
    while let Some(owner) = desk.owners.get(&current) {
        if *owner == target {
            return InFront::OwnedByTarget;
        }
        current = *owner;
    }
    InFront::Other
}

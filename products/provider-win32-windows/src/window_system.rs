//! The narrow surface between the provider's logic and Win32 (section 9's
//! Windows part). Everything the provider asks of Windows goes through
//! [`WindowSystem`], in plain values, so the logic is tested on any platform
//! against an in memory double; the one implementation that calls Win32
//! (`win32`, Windows only) holds every `unsafe` block in the product.
//!
//! The platform reports what it read; the provider decides what is published,
//! when, and whether a focus took.

/// A top level window's handle, as the number Win32 gives it. It is the
/// platform window number the provider sends as an anchor. Windows may hand
/// the same number to a later window once this one is destroyed, so the
/// provider never trusts a number alone: a handle whose process changes is a
/// different window.
pub type WindowHandle = u64;

/// An operating system process id.
pub type ProcessIdentifier = u32;

/// A window's styles as `GetWindowLongW` reports them: `GWL_STYLE` and
/// `GWL_EXSTYLE`, both 32 bit values on 64 bit Windows too, kept as the bits
/// Windows gives, which the publishing rule reads through the flags below.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowStyles {
    pub style: u32,
    pub extended_style: u32,
}

/// `WS_CHILD`: a control inside another window, never a top level one.
pub const CHILD_STYLE: u32 = 0x4000_0000;
/// `WS_EX_TOOLWINDOW`: a floating toolbar or palette, left out of the taskbar
/// and Alt+Tab.
pub const TOOL_WINDOW_STYLE: u32 = 0x0000_0080;
/// `WS_EX_APPWINDOW`: shown in the taskbar whatever else it says.
pub const APP_WINDOW_STYLE: u32 = 0x0004_0000;
/// `WS_EX_NOACTIVATE`: a window that never takes the foreground, such as an
/// on screen keyboard.
pub const NO_ACTIVATE_STYLE: u32 = 0x0800_0000;

impl WindowStyles {
    #[must_use]
    pub const fn child(self) -> bool {
        self.style & CHILD_STYLE != 0
    }

    #[must_use]
    pub const fn tool_window(self) -> bool {
        self.extended_style & TOOL_WINDOW_STYLE != 0
    }

    #[must_use]
    pub const fn app_window(self) -> bool {
        self.extended_style & APP_WINDOW_STYLE != 0
    }

    #[must_use]
    pub const fn no_activate(self) -> bool {
        self.extended_style & NO_ACTIVATE_STYLE != 0
    }
}

/// A window's rectangle in screen coordinates, as `GetWindowRect` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRectangle {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// What the Desktop Window Manager says about hiding a window
/// (`DWMWA_CLOAKED`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cloaking {
    NotCloaked,
    /// Cloaked by the shell (`DWM_CLOAKED_SHELL`), as a window on another
    /// virtual desktop is, or a suspended Store application's frame.
    /// `on_current_desktop` is what `IVirtualDesktopManager::
    /// IsWindowOnCurrentVirtualDesktop` answered, absent when it could not
    /// be asked.
    ByShell {
        on_current_desktop: Option<bool>,
    },
    /// Cloaked by its own application or inherited from its owner.
    ByOther,
    /// The attribute could not be read.
    Unreadable,
}

/// One top level window as read now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowReading {
    pub window: WindowHandle,
    /// The process that created the window (`GetWindowThreadProcessId`).
    pub process_id: ProcessIdentifier,
    /// Absent when the window has no caption text.
    pub title: Option<String>,
    /// `IsWindowVisible`.
    pub visible: bool,
    pub styles: WindowStyles,
    /// Whether `GetWindow(GW_OWNER)` names an owner.
    pub owned: bool,
    /// `IsIconic`.
    pub minimised: bool,
    /// Absent when `GetWindowRect` failed.
    pub rectangle: Option<WindowRectangle>,
    pub cloaking: Cloaking,
    /// Present for an `ApplicationFrameWindow`, the frame
    /// `ApplicationFrameHost.exe` draws around a Store application: the
    /// process of the application it hosts, when its core window is inside
    /// the frame. A suspended or minimised Store application's core window
    /// may be elsewhere, and then the hosted process is absent.
    pub frame_host: Option<FrameHost>,
}

/// The Store application an `ApplicationFrameWindow` hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHost {
    pub hosted_process_id: Option<ProcessIdentifier>,
}

/// What the provider shows for a process: its executable's file name and the
/// `FileDescription` its version resource gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessDescription {
    /// The executable's file name, such as `notepad.exe`, from
    /// `QueryFullProcessImageNameW`.
    pub executable_name: String,
    /// The version resource's `FileDescription`, through
    /// `GetFileVersionInfoW` and `VerQueryValueW`; absent when the
    /// executable has none.
    pub file_description: Option<String>,
}

/// Why a process could not be described.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescribeFailure {
    /// `OpenProcess` or `QueryFullProcessImageNameW` refused, as for a
    /// protected process.
    Unreadable,
    /// The process has ended.
    Gone,
}

/// Whether a process runs elevated, read from its token (`TokenElevation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Elevation {
    Elevated,
    NotElevated,
    /// The token could not be read, as when a process without elevation is
    /// refused an elevated process's token.
    Unknown,
}

/// Which window `GetForegroundWindow` names, as it stands to a focus target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InFront {
    /// The target itself.
    Target,
    /// A window the target owns, directly or through its owner's owner, as
    /// a modal dialog the target shows (`GetWindow` with `GW_OWNER`):
    /// section 9 counts the focus as taken.
    OwnedByTarget,
    /// Any other window, or none.
    Other,
}

/// What is in front, read once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForegroundObservation {
    /// The window still exists (`IsWindow`), still in `process_id`.
    pub exists: bool,
    pub process_id: ProcessIdentifier,
    pub in_front: InFront,
    /// `IsIconic`.
    pub minimised: bool,
}

/// Something the platform cannot do now, reported as degraded status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlatformLimitation {
    /// `SetWinEventHook` failed, so changes arrive only at each resync.
    WindowEventsUnavailable,
    /// `IVirtualDesktopManager` could not be created, so a window the shell
    /// cloaks cannot be told apart from one on another virtual desktop, and
    /// every window the shell cloaks is withheld.
    VirtualDesktopsUnknown,
}

/// What the event hook reports, delivered to the session loop over a bounded
/// channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformSignal {
    /// A window was created, destroyed, shown, hidden, renamed, minimised,
    /// restored, cloaked, uncloaked or brought to the foreground.
    WindowChanged(WindowHandle),
    /// Signals were dropped because the channel was full: only a full read
    /// can be trusted now.
    SignalsLost,
}

/// Win32, as the provider needs it.
pub trait WindowSystem {
    /// Every top level window, in `EnumWindows` order, at most `limit` of
    /// them.
    fn top_level_windows(&mut self, limit: usize) -> Vec<WindowHandle>;

    /// One window as it is now, `None` once it no longer exists.
    fn read_window(&mut self, window: WindowHandle) -> Option<WindowReading>;

    /// The executable and its description for one process.
    ///
    /// # Errors
    ///
    /// As [`DescribeFailure`].
    fn describe_process(
        &mut self,
        process_id: ProcessIdentifier,
    ) -> Result<ProcessDescription, DescribeFailure>;

    /// What the platform cannot do now. Asked at the start and at each
    /// resync, so it also retries what failed, such as installing the event
    /// hook.
    fn limitations(&mut self) -> Vec<PlatformLimitation>;

    /// Asks a minimised window to restore (`ShowWindowAsync` with
    /// `SW_RESTORE`), without waiting for its application to act on it.
    fn restore(&mut self, window: WindowHandle);

    /// `SetForegroundWindow`: true when Windows says it brought the window
    /// forward, which the provider still confirms by observing.
    fn bring_to_foreground(&mut self, window: WindowHandle) -> bool;

    /// What is in front now, and the window's own state.
    fn observe(&mut self, window: WindowHandle) -> ForegroundObservation;

    /// Whether a process runs elevated.
    fn elevation(&mut self, process_id: ProcessIdentifier) -> Elevation;
}

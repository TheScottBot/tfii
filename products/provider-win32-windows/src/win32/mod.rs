//! The [`WindowSystem`] over Win32, built on Windows only. It holds every
//! `unsafe` block in this product, each with the reason it is sound.
//!
//! Every function called is documented Win32 or COM (Plan record): window
//! enumeration and attributes from `user32`, the cloak from `dwmapi`, the
//! executable and its version resource from `kernel32` and `version`, the
//! token's elevation from `advapi32`, and `IVirtualDesktopManager` from the
//! shell. None waits on another application: `GetWindowTextW` returns the
//! caption the system keeps for another process's window without sending it
//! a message, and a minimised window is restored with `ShowWindowAsync`,
//! which posts rather than sends.
//!
//! The values the publishing rule reads are held in plain types the
//! portable code declares; the constants that must equal Win32's are checked
//! against `windows-sys` when this module compiles.

mod events;
mod process_facts;
mod virtual_desktop;

use std::ffi::c_void;

use tokio::sync::mpsc::Receiver;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWM_CLOAKED_SHELL, DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SW_RESTORE,
    SetForegroundWindow, ShowWindowAsync, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};
use windows_sys::core::BOOL;

use crate::provider_values::{APPLICATION_FRAME_CLASS, CORE_WINDOW_CLASS, SIGNAL_CHANNEL_BOUND};
use crate::title_reading::read_title;
use crate::window_system::{
    APP_WINDOW_STYLE, CHILD_STYLE, Cloaking, DescribeFailure, Elevation, ForegroundObservation,
    FrameHost, InFront, NO_ACTIVATE_STYLE, PlatformLimitation, PlatformSignal, ProcessDescription,
    ProcessIdentifier, TOOL_WINDOW_STYLE, WindowHandle, WindowReading, WindowRectangle,
    WindowStyles, WindowSystem,
};

use self::events::WindowEvents;
use self::virtual_desktop::VirtualDesktops;

// The portable rule reads styles through its own constants; they must be
// Win32's.
const _: () = assert!(CHILD_STYLE == WS_CHILD);
const _: () = assert!(TOOL_WINDOW_STYLE == WS_EX_TOOLWINDOW);
const _: () = assert!(APP_WINDOW_STYLE == WS_EX_APPWINDOW);
const _: () = assert!(NO_ACTIVATE_STYLE == WS_EX_NOACTIVATE);

/// The most owners followed from the foreground window to find the target:
/// owner chains are a dialog over a dialog over a window, rarely more.
const OWNER_STEPS: usize = 16;

/// Window class names are at most 256 characters (`WNDCLASSW`).
const CLASS_NAME_UNITS: usize = 257;

/// Win32, as the provider needs it.
pub struct Win32WindowSystem {
    events: WindowEvents,
    desktops: Option<VirtualDesktops>,
    /// Whether this thread's COM initialisation is this system's to undo.
    com_initialised: bool,
}

impl Win32WindowSystem {
    /// Joins COM on this thread, creates the virtual desktop manager, and
    /// starts the event hook's thread, whose signals arrive on the receiver
    /// returned. The system must then be used on this thread alone, which its
    /// COM object, a raw pointer, makes the compiler enforce.
    #[must_use]
    pub fn start() -> (Self, Receiver<PlatformSignal>) {
        // SAFETY: called with no reserved pointer and a documented flag; a
        // success, including S_FALSE for a thread already in this apartment,
        // is balanced by `CoUninitialize` in `Drop`, and a failure such as
        // RPC_E_CHANGED_MODE is not.
        let initialised = unsafe {
            CoInitializeEx(
                std::ptr::null(),
                u32::try_from(COINIT_MULTITHREADED).unwrap_or_default(),
            )
        } >= 0;
        let (sender, receiver) = tokio::sync::mpsc::channel(SIGNAL_CHANNEL_BOUND);
        let system = Self {
            events: WindowEvents::start(sender),
            desktops: VirtualDesktops::create(),
            com_initialised: initialised,
        };
        (system, receiver)
    }
}

impl Drop for Win32WindowSystem {
    fn drop(&mut self) {
        // The COM object is released before COM is left.
        self.desktops = None;
        if self.com_initialised {
            // SAFETY: balances the successful `CoInitializeEx` made on this
            // thread in `start`; the system never moves between threads.
            unsafe { CoUninitialize() };
        }
    }
}

/// A window handle as the pointer Win32 takes. Handles are numbers, never
/// dereferenced, so the pointer carries no provenance.
fn as_hwnd(window: WindowHandle) -> HWND {
    std::ptr::without_provenance_mut(usize::try_from(window).unwrap_or_default())
}

/// A window handle as the number the provider keeps.
fn as_number(window: HWND) -> WindowHandle {
    u64::try_from(window.addr()).unwrap_or_default()
}

/// The UTF-16 text in `units` up to its first null.
fn text_from(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// What `EnumWindows` and `EnumChildWindows` fill through their `LPARAM`.
struct Collected {
    windows: Vec<HWND>,
    limit: usize,
}

/// Collects each window enumerated, stopping at the limit.
///
/// # Safety
///
/// `collected` must be the address of a live `Collected` that nothing else
/// uses during the enumeration, as [`enumerate`] passes.
unsafe extern "system" fn collect_window(window: HWND, collected: LPARAM) -> BOOL {
    // SAFETY: `enumerate` passes the exposed address of a `Collected` it
    // holds exclusively for the whole synchronous enumeration.
    let collected = unsafe {
        &mut *std::ptr::with_exposed_provenance_mut::<Collected>(collected.cast_unsigned())
    };
    collected.windows.push(window);
    BOOL::from(collected.windows.len() < collected.limit)
}

/// Every top level window, or every child of `parent`, at most `limit`.
fn enumerate(parent: Option<HWND>, limit: usize) -> Vec<HWND> {
    let mut collected = Collected {
        windows: Vec::new(),
        limit,
    };
    if limit == 0 {
        return collected.windows;
    }
    let address = (&raw mut collected).expose_provenance().cast_signed();
    // SAFETY: the callback is `collect_window`, given the address of
    // `collected`, which lives until both calls return; the enumeration is
    // synchronous, so the callback runs only during the call. Their result
    // only says whether the callback stopped early, which `limit` decides.
    unsafe {
        match parent {
            Some(parent) => {
                let _ = EnumChildWindows(parent, Some(collect_window), address);
            }
            None => {
                let _ = EnumWindows(Some(collect_window), address);
            }
        }
    }
    collected.windows
}

/// The process that created a window, or `None` once it is gone.
fn window_process(window: HWND) -> Option<ProcessIdentifier> {
    let mut process_id = 0;
    // SAFETY: `process_id` is a valid place for the id; a handle that no
    // longer names a window makes the call return zero.
    let thread = unsafe { GetWindowThreadProcessId(window, &raw mut process_id) };
    (thread != 0).then_some(process_id)
}

fn class_name(window: HWND) -> String {
    let mut units = [0_u16; CLASS_NAME_UNITS];
    // SAFETY: the buffer holds `CLASS_NAME_UNITS` units, the length passed.
    let copied = unsafe {
        GetClassNameW(
            window,
            units.as_mut_ptr(),
            i32::try_from(units.len()).unwrap_or_default(),
        )
    };
    text_from(&units[..usize::try_from(copied).unwrap_or_default()])
}

/// The window's title, by [`read_title`]'s rule, from Win32's two reads.
fn title(window: HWND) -> Option<String> {
    read_title(
        || {
            // SAFETY: reads the length of the caption the system keeps.
            let length = unsafe { GetWindowTextLengthW(window) };
            usize::try_from(length).unwrap_or_default()
        },
        |units| {
            // SAFETY: the buffer holds `units.len()` units, the count
            // passed, and the call writes at most that many, its
            // terminating null included.
            let copied = unsafe {
                GetWindowTextW(
                    window,
                    units.as_mut_ptr(),
                    i32::try_from(units.len()).unwrap_or(i32::MAX),
                )
            };
            usize::try_from(copied).unwrap_or_default()
        },
    )
}

/// One of `GetWindowLongW`'s 32 bit values, as the bits it holds.
fn style_bits(window: HWND, index: i32) -> u32 {
    // SAFETY: a documented index; an invalid window gives zero.
    let value = unsafe { GetWindowLongW(window, index) };
    u32::from_ne_bytes(value.to_ne_bytes())
}

impl Win32WindowSystem {
    fn cloaking(&self, window: HWND) -> Cloaking {
        let mut cloaked: u32 = 0;
        // SAFETY: `cloaked` is a `u32`, the size passed, which is what the
        // documentation says `DWMWA_CLOAKED` writes.
        let result = unsafe {
            DwmGetWindowAttribute(
                window,
                u32::try_from(DWMWA_CLOAKED).unwrap_or_default(),
                (&raw mut cloaked).cast::<c_void>(),
                u32::try_from(size_of::<u32>()).unwrap_or_default(),
            )
        };
        if result < 0 {
            return Cloaking::Unreadable;
        }
        match cloaked {
            0 => Cloaking::NotCloaked,
            DWM_CLOAKED_SHELL => Cloaking::ByShell {
                on_current_desktop: self
                    .desktops
                    .as_ref()
                    .and_then(|desktops| desktops.on_current_desktop(window)),
            },
            _ => Cloaking::ByOther,
        }
    }

    /// For a Store application's frame, the process of the core window
    /// inside it, if one is.
    fn frame_host(window: HWND, frame_process: ProcessIdentifier) -> Option<FrameHost> {
        if class_name(window) != APPLICATION_FRAME_CLASS {
            return None;
        }
        // A frame holds a handful of children; sixty four is ample.
        let hosted_process_id = enumerate(Some(window), 64).into_iter().find_map(|child| {
            let process_id = window_process(child)?;
            (process_id != frame_process && class_name(child) == CORE_WINDOW_CLASS)
                .then_some(process_id)
        });
        Some(FrameHost { hosted_process_id })
    }
}

/// How the foreground window stands to the target: the target, a window it
/// owns through at most [`OWNER_STEPS`] owners, or another.
fn in_front(foreground: HWND, target: HWND) -> InFront {
    if foreground.is_null() {
        return InFront::Other;
    }
    if foreground == target {
        return InFront::Target;
    }
    let mut current = foreground;
    for _ in 0..OWNER_STEPS {
        // SAFETY: takes only a handle, and returns null when there is no
        // owner or the handle no longer names a window.
        current = unsafe { GetWindow(current, GW_OWNER) };
        if current.is_null() {
            break;
        }
        if current == target {
            return InFront::OwnedByTarget;
        }
    }
    InFront::Other
}

impl WindowSystem for Win32WindowSystem {
    fn top_level_windows(&mut self, limit: usize) -> Vec<WindowHandle> {
        enumerate(None, limit).into_iter().map(as_number).collect()
    }

    fn read_window(&mut self, window: WindowHandle) -> Option<WindowReading> {
        let hwnd = as_hwnd(window);
        // SAFETY: `IsWindow` accepts any value and says whether it names a
        // window.
        if unsafe { IsWindow(hwnd) } == 0 {
            return None;
        }
        let process_id = window_process(hwnd)?;
        let mut rectangle = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: `rectangle` is a valid `RECT` to write; the rest take only
        // the handle, and return a failure value for one no longer valid.
        let (visible, owned, minimised, rectangle_read) = unsafe {
            (
                IsWindowVisible(hwnd) != 0,
                !GetWindow(hwnd, GW_OWNER).is_null(),
                IsIconic(hwnd) != 0,
                GetWindowRect(hwnd, &raw mut rectangle) != 0,
            )
        };
        Some(WindowReading {
            window,
            process_id,
            title: title(hwnd),
            visible,
            styles: WindowStyles {
                style: style_bits(hwnd, GWL_STYLE),
                extended_style: style_bits(hwnd, GWL_EXSTYLE),
            },
            owned,
            minimised,
            rectangle: rectangle_read.then_some(WindowRectangle {
                left: rectangle.left,
                top: rectangle.top,
                right: rectangle.right,
                bottom: rectangle.bottom,
            }),
            cloaking: self.cloaking(hwnd),
            frame_host: Self::frame_host(hwnd, process_id),
        })
    }

    fn describe_process(
        &mut self,
        process_id: ProcessIdentifier,
    ) -> Result<ProcessDescription, DescribeFailure> {
        process_facts::describe(process_id)
    }

    fn limitations(&mut self) -> Vec<PlatformLimitation> {
        let mut limitations = Vec::new();
        if !self.events.ensure_running() {
            limitations.push(PlatformLimitation::WindowEventsUnavailable);
        }
        if self.desktops.is_none() {
            self.desktops = VirtualDesktops::create();
        }
        if self.desktops.is_none() {
            limitations.push(PlatformLimitation::VirtualDesktopsUnknown);
        }
        limitations
    }

    fn restore(&mut self, window: WindowHandle) {
        // SAFETY: takes only the handle; posting to a window gone does
        // nothing, and its result is confirmed by observing.
        let _ = unsafe { ShowWindowAsync(as_hwnd(window), SW_RESTORE) };
    }

    fn bring_to_foreground(&mut self, window: WindowHandle) -> bool {
        // SAFETY: takes only the handle, and returns zero when refused.
        unsafe { SetForegroundWindow(as_hwnd(window)) != 0 }
    }

    fn observe(&mut self, window: WindowHandle) -> ForegroundObservation {
        let hwnd = as_hwnd(window);
        // SAFETY: each takes only the handle, or nothing, and answers for a
        // window that no longer exists with a failure value.
        let (exists, foreground, minimised) = unsafe {
            (
                IsWindow(hwnd) != 0,
                GetForegroundWindow(),
                IsIconic(hwnd) != 0,
            )
        };
        ForegroundObservation {
            exists,
            process_id: window_process(hwnd).unwrap_or_default(),
            in_front: in_front(foreground, hwnd),
            minimised,
        }
    }

    fn elevation(&mut self, process_id: ProcessIdentifier) -> Elevation {
        process_facts::elevation(process_id)
    }
}

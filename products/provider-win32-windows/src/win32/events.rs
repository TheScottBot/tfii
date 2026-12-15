//! The out of context event hook (`SetWinEventHook` with
//! `WINEVENT_OUTOFCONTEXT`), on a thread of its own: Windows calls an out of
//! context hook on the thread that set it, while that thread waits for
//! messages, so the thread does nothing else. It reports top level windows
//! created, destroyed, shown, hidden, renamed, minimised, restored, cloaked,
//! uncloaked and brought to the foreground, by handle only, through a
//! bounded channel the session loop reads. Nothing is injected into any
//! other process, and the provider's own windows, of which it has none, are
//! skipped.
//!
//! The thread is told to stop through an event it shares with its owner,
//! never through its thread id, which Windows may give to another thread
//! once this one ends. Starting it never blocks the session loop: only the
//! provider's start waits, briefly, to learn whether the hooks were set;
//! a restart is spawned and its answer collected at a later resync.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::thread::JoinHandle;
use std::time::Duration;

use tokio::sync::mpsc::Sender;
use tokio::sync::mpsc::error::TrySendError;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_CREATE,
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_UNCLOAKED,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, GA_ROOT,
    GetAncestor, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, OBJID_WINDOW, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
};

use crate::window_system::PlatformSignal;

/// The event ranges hooked, each first and last included: the foreground,
/// minimise start and end, create to hide (create, destroy, show, hide), the
/// name, and cloaked to uncloaked.
const HOOKED_RANGES: [(u32, u32); 5] = [
    (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
    (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
    (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
];

/// How long the provider's start, before any session, waits for the hook's
/// thread to say whether its hooks are set. A thread slower than this is
/// kept, not abandoned, and its answer collected at a later resync.
const START_WAIT: Duration = Duration::from_secs(2);

/// The hook's end of the channel, held by the hook's thread.
struct HookSender {
    sender: Sender<PlatformSignal>,
    /// A signal was dropped and the loss is not yet reported.
    lost: bool,
}

impl HookSender {
    fn signal(&mut self, signal: PlatformSignal) {
        if self.lost {
            match self.sender.try_send(PlatformSignal::SignalsLost) {
                Ok(()) => self.lost = false,
                Err(TrySendError::Full(_) | TrySendError::Closed(_)) => return,
            }
        }
        if let Err(TrySendError::Full(_)) = self.sender.try_send(signal) {
            self.lost = true;
        }
    }
}

thread_local! {
    /// Where the hook callback sends, set on the hook's thread before its
    /// hooks are, and only ever read there.
    static HOOK_SENDER: RefCell<Option<HookSender>> = const { RefCell::new(None) };
}

/// The hook callback. Windows calls it on the hook's thread, while it
/// dispatches messages.
unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if window.is_null() || object != OBJID_WINDOW || u32::try_from(child) != Ok(CHILDID_SELF) {
        return;
    }
    // Only top level windows, which are their own root, are reported. A
    // destroyed window whose handle still resolves is judged the same way;
    // one that no longer resolves cannot be told from a top level window,
    // so it is kept, and costs one read that finds it gone.
    // SAFETY: `GetAncestor` takes any handle and returns null for one that
    // is not a window.
    let root = unsafe { GetAncestor(window, GA_ROOT) };
    let top_level = root == window || (event == EVENT_OBJECT_DESTROY && root.is_null());
    if !top_level {
        return;
    }
    let number = u64::try_from(window.addr()).unwrap_or_default();
    HOOK_SENDER.with(|cell| {
        if let Some(hook) = cell.borrow_mut().as_mut() {
            hook.signal(PlatformSignal::WindowChanged(number));
        }
    });
}

/// The event that tells the hook's thread to stop, closed once both its
/// owner and the thread have let it go.
struct StopEvent(HANDLE);

// SAFETY: an event handle is a kernel object reference, usable from any
// thread; `SetEvent` and the waits on it are thread safe.
unsafe impl Send for StopEvent {}
// SAFETY: as above; the handle is only waited on and set, never changed.
unsafe impl Sync for StopEvent {}

impl StopEvent {
    fn create() -> Option<Self> {
        // SAFETY: an unnamed manual reset event, not yet set, with default
        // security; null is a failure.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        (!event.is_null()).then_some(Self(event))
    }
}

impl Drop for StopEvent {
    fn drop(&mut self) {
        // SAFETY: the handle was created in `create` and is closed once,
        // here, after every holder has let it go.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The hook's thread, running or starting.
struct HookThread {
    stop: Arc<StopEvent>,
    thread: Option<JoinHandle<()>>,
    /// Whether its hooks were set, until the thread has said.
    ready: Option<Receiver<bool>>,
}

impl Drop for HookThread {
    fn drop(&mut self) {
        // SAFETY: sets an event this value holds a reference to.
        let _ = unsafe { SetEvent(self.stop.0) };
        // The thread only waits on the event and dispatches hook calls, so
        // it ends at once; joining it means its hooks are removed before the
        // system goes on.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Where the hook stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookState {
    Running,
    Starting,
    Failed,
}

impl HookThread {
    fn spawn(sender: Sender<PlatformSignal>) -> Option<Self> {
        let stop = Arc::new(StopEvent::create()?);
        let (ready_sender, ready) = std::sync::mpsc::channel::<bool>();
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("window-event-hook".to_owned())
            .spawn(move || serve_hooks(sender, &ready_sender, &thread_stop))
            .ok()?;
        Some(Self {
            stop,
            thread: Some(thread),
            ready: Some(ready),
        })
    }

    /// Where the hook stands, collecting the thread's answer if it has
    /// given one, waiting for it at most `wait`.
    fn state(&mut self, wait: Duration) -> HookState {
        if let Some(ready) = &self.ready {
            let answer = if wait.is_zero() {
                ready.try_recv().map_err(|error| match error {
                    TryRecvError::Empty => RecvTimeoutError::Timeout,
                    TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
                })
            } else {
                ready.recv_timeout(wait)
            };
            match answer {
                Ok(true) => self.ready = None,
                Ok(false) | Err(RecvTimeoutError::Disconnected) => return HookState::Failed,
                Err(RecvTimeoutError::Timeout) => return HookState::Starting,
            }
        }
        if self
            .thread
            .as_ref()
            .is_none_or(std::thread::JoinHandle::is_finished)
        {
            HookState::Failed
        } else {
            HookState::Running
        }
    }
}

/// The event hook, restarted when asked if it is not running.
pub struct WindowEvents {
    sender: Sender<PlatformSignal>,
    hook: Option<HookThread>,
}

impl WindowEvents {
    /// Starts the hook, waiting briefly to learn whether it was set. Called
    /// before any session, so the wait holds nothing back.
    pub fn start(sender: Sender<PlatformSignal>) -> Self {
        let hook = HookThread::spawn(sender.clone());
        let mut events = Self { sender, hook };
        if let Some(hook) = &mut events.hook
            && hook.state(START_WAIT) == HookState::Failed
        {
            events.hook = None;
        }
        events
    }

    /// Whether the hook is running. One that has failed is ended and a new
    /// one spawned, without waiting: its answer is collected at the next
    /// call, so the session loop is never held.
    pub fn ensure_running(&mut self) -> bool {
        let state = self
            .hook
            .as_mut()
            .map_or(HookState::Failed, |hook| hook.state(Duration::ZERO));
        match state {
            HookState::Running => true,
            HookState::Starting => false,
            HookState::Failed => {
                // Dropping the failed thread stops and joins it, which is
                // immediate: it has ended or is about to.
                self.hook = None;
                self.hook = HookThread::spawn(self.sender.clone());
                false
            }
        }
    }
}

/// The hook's thread: set the hooks, say whether they were, then dispatch
/// their calls until the stop event is set, and unhook.
fn serve_hooks(
    sender: Sender<PlatformSignal>,
    ready: &std::sync::mpsc::Sender<bool>,
    stop: &StopEvent,
) {
    HOOK_SENDER.with(|cell| {
        *cell.borrow_mut() = Some(HookSender {
            sender,
            lost: false,
        });
    });
    let hooks: Vec<HWINEVENTHOOK> = HOOKED_RANGES
        .iter()
        .map(|(first, last)| {
            // SAFETY: an out of context hook needs no module; the callback
            // has the documented `WINEVENTPROC` signature and lives for the
            // program; every process and thread is watched but this one.
            unsafe {
                SetWinEventHook(
                    *first,
                    *last,
                    std::ptr::null_mut(),
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            }
        })
        .collect();
    let unhook = |hooks: &[HWINEVENTHOOK]| {
        for hook in hooks.iter().filter(|hook| !hook.is_null()) {
            // SAFETY: each hook was set on this thread and is removed once.
            let _ = unsafe { UnhookWinEvent(*hook) };
        }
    };
    if hooks.iter().any(|hook| hook.is_null()) {
        unhook(&hooks);
        let _ = ready.send(false);
        return;
    }
    let _ = ready.send(true);
    // SAFETY: `MSG` is plain data, for which all zeros is a valid value.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    'serving: loop {
        // SAFETY: waits on one valid event handle, which `stop` keeps open,
        // or for any message to this thread.
        let woken = unsafe {
            MsgWaitForMultipleObjectsEx(
                1,
                &raw const stop.0,
                INFINITE,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if woken != WAIT_OBJECT_0 + 1 {
            // The stop event, or a failed wait: either way, stop.
            break;
        }
        // SAFETY: `message` is a valid `MSG` for each call to fill; the hook
        // callbacks run inside `DispatchMessageW`.
        while unsafe { PeekMessageW(&raw mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0
        {
            if message.message == WM_QUIT {
                break 'serving;
            }
            // SAFETY: dispatches the message just retrieved.
            let _ = unsafe { DispatchMessageW(&raw const message) };
        }
    }
    unhook(&hooks);
}

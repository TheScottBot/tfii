//! The macOS [`WindowSystem`]: the Accessibility API for windows, the
//! workspace for running applications, and the main run loop for both their
//! notifications (section 9). Every `unsafe` block of the product is in this
//! module (section 3), each with the reason it holds.
//!
//! Window names come only from Accessibility, never from the window list, so
//! the provider needs no Screen Recording permission. Without the
//! Accessibility permission every application answers that the API is
//! disabled, and the provider reports degraded status; System Settings is
//! where the person grants it. Only [`WindowSystem::ask_for_permission`] asks
//! macOS for it, and only the installed `LaunchAgent` has that called.
//!
//! From macOS 27.3 the person may allow some applications and not others.
//! What asks about one application is looked up at run time
//! ([`ApplicationTargets`]), since the oldest macOS supported has none of it.
//!
//! Everything here belongs to the main thread. Notifications are delivered by
//! the main run loop while [`WindowSystem::wait_for_signals`] runs it, and
//! the workspace keeps its list of running applications current only while
//! the main run loop turns.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, c_void};
use std::ptr::{self, NonNull};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
    NSWorkspace, NSWorkspaceDidLaunchApplicationNotification,
    NSWorkspaceDidTerminateApplicationNotification,
};
use objc2_application_services::{
    AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXObserver, AXUIElement, AXValue,
    AXValueType, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFRetained, CFRunLoop, CFRunLoopRunResult, CFRunLoopSource,
    CFRunLoopSourceContext, CFString, CFType, CGPoint, CGSize, kCFBooleanFalse, kCFBooleanTrue,
    kCFRunLoopDefaultMode,
};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSOperationQueue};

use crate::observability::category;
use crate::provider_values::ProviderTimings;
use crate::window_system::{
    PlatformSignal, ProcessIdentifier, ProviderWaker, ReadFailure, RunningApplication, StepFailure,
    WindowFrame, WindowReading, WindowSystem,
};

/// The longest single turn of the run loop. Notifications end a turn at once;
/// this only bounds how long a turn can outlast a delivery the run loop does
/// not count as a source handled.
const LONGEST_RUN_LOOP_TURN: Duration = Duration::from_millis(250);

/// How often activation is checked while waiting for it.
const ACTIVATION_CHECK_INTERVAL: Duration = Duration::from_millis(20);

/// Attribute, action and notification names, from the SDK's `AXAttributeConstants.h`,
/// `AXActionConstants.h`, `AXRoleConstants.h` and `AXNotificationConstants.h`;
/// the bindings carry the names only as documentation.
struct AccessibilityNames {
    windows: CFRetained<CFString>,
    title: CFRetained<CFString>,
    subrole: CFRetained<CFString>,
    minimised: CFRetained<CFString>,
    position: CFRetained<CFString>,
    size: CFRetained<CFString>,
    main: CFRetained<CFString>,
    raise: CFRetained<CFString>,
    /// The notifications watched on each application's element: a window
    /// opened, the application went, or a window was retitled, focused,
    /// minimised or restored (experiment 1). A closed window is noticed by
    /// the focus change that follows it, and otherwise by the resync.
    notifications: Vec<CFRetained<CFString>>,
}

impl AccessibilityNames {
    fn new() -> Self {
        Self {
            windows: CFString::from_static_str("AXWindows"),
            title: CFString::from_static_str("AXTitle"),
            subrole: CFString::from_static_str("AXSubrole"),
            minimised: CFString::from_static_str("AXMinimized"),
            position: CFString::from_static_str("AXPosition"),
            size: CFString::from_static_str("AXSize"),
            main: CFString::from_static_str("AXMain"),
            raise: CFString::from_static_str("AXRaise"),
            notifications: [
                "AXWindowCreated",
                "AXUIElementDestroyed",
                "AXTitleChanged",
                "AXFocusedWindowChanged",
                "AXMainWindowChanged",
                "AXWindowMiniaturized",
                "AXWindowDeminiaturized",
            ]
            .into_iter()
            .map(CFString::from_static_str)
            .collect(),
        }
    }
}

/// What the notifications reported since the logic last asked. Bounded by
/// the applications watched, each recorded at most once.
#[derive(Debug, Default)]
struct SignalQueue {
    applications_changed: bool,
    windows_changed: BTreeSet<ProcessIdentifier>,
}

impl SignalQueue {
    fn drain(&mut self) -> Vec<PlatformSignal> {
        let mut signals = Vec::with_capacity(self.windows_changed.len() + 1);
        if std::mem::take(&mut self.applications_changed) {
            signals.push(PlatformSignal::ApplicationsChanged);
        }
        signals.extend(
            std::mem::take(&mut self.windows_changed)
                .into_iter()
                .map(PlatformSignal::WindowsChanged),
        );
        signals
    }

    fn is_empty(&self) -> bool {
        !self.applications_changed && self.windows_changed.is_empty()
    }
}

/// Where one application's observer records its notifications. Its address is
/// the observer's reference constant: it is made with `Box::into_raw`, so the
/// platform holds the only pointer while the observer may call back, and it is
/// freed with `Box::from_raw` only after the observer's source has left the
/// run loop.
struct ObserverTarget {
    process_id: ProcessIdentifier,
    queue: Rc<RefCell<SignalQueue>>,
}

/// One application being watched.
struct WatchedApplication {
    observer: CFRetained<AXObserver>,
    source: CFRetained<CFRunLoopSource>,
    /// Freed only after the source has left the run loop.
    target: *mut ObserverTarget,
}

/// A window, as its Accessibility element. Two elements are the same window
/// when the platform says they are equal.
#[derive(Clone)]
pub struct AccessibilityWindow(CFRetained<AXUIElement>);

impl PartialEq for AccessibilityWindow {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

/// A geometry type an `AXValue` can hold, tied to its value kind.
///
/// # Safety
///
/// `KIND` must be the `AXValueType` whose value is exactly a `Self`, so
/// `AXValueGetValue` with `KIND` writes a whole, valid `Self`.
unsafe trait AccessibilityGeometry: Sized {
    const KIND: AXValueType;
    fn zero() -> Self;
}

// SAFETY: `kAXValueTypeCGPoint` holds a `CGPoint` (`AXValue.h`).
unsafe impl AccessibilityGeometry for CGPoint {
    const KIND: AXValueType = AXValueType::CGPoint;
    fn zero() -> Self {
        Self::new(0.0, 0.0)
    }
}

// SAFETY: `kAXValueTypeCGSize` holds a `CGSize` (`AXValue.h`).
unsafe impl AccessibilityGeometry for CGSize {
    const KIND: AXValueType = AXValueType::CGSize;
    fn zero() -> Self {
        Self::new(0.0, 0.0)
    }
}

/// One window's read.
enum WindowRead {
    Read(WindowReading<AccessibilityWindow>),
    /// It closed while being read.
    Closed,
    /// Given up for a waiting focus.
    Interrupted,
}

/// The attributes of one window that the publishing rule reads.
struct WindowAttributes {
    title: Option<String>,
    subrole: Option<String>,
    minimised: bool,
    frame: Option<WindowFrame>,
}

/// Wakes the main run loop from the session's thread.
struct RunLoopWaker {
    source: CFRetained<CFRunLoopSource>,
    run_loop: CFRetained<CFRunLoop>,
}

// SAFETY: the waker only signals its source and wakes the run loop.
// `CFRunLoopSourceSignal` and `CFRunLoopWakeUp` are the documented way to wake
// a run loop from another thread, and Core Foundation's retain and release are
// thread safe, so sharing these two references across threads is sound.
unsafe impl Send for RunLoopWaker {}
// SAFETY: as for `Send`: both calls the waker makes are safe from any thread.
unsafe impl Sync for RunLoopWaker {}

impl ProviderWaker for RunLoopWaker {
    fn wake(&self) {
        self.source.signal();
        self.run_loop.wake_up();
    }
}

/// The constants of `AXUIElement.h` that ask about named applications, new in
/// macOS 27.3.
#[derive(Clone, Copy)]
struct ApplicationTargets {
    /// `kAXTrustedCheckOptionTargetBundleIdentifier`
    option: &'static CFString,
    /// `kAXTrustedCheckTargetAllApplications`
    every_application: &'static CFString,
}

impl ApplicationTargets {
    /// `None` before macOS 27.3, where the permission is for every
    /// application or for none.
    fn find() -> Option<Self> {
        Some(Self {
            option: string_constant(c"kAXTrustedCheckOptionTargetBundleIdentifier")?,
            every_application: string_constant(c"kAXTrustedCheckTargetAllApplications")?,
        })
    }
}

/// A framework's string constant, if this macOS has it. For names of
/// `CFStringRef` constants only.
fn string_constant(name: &CStr) -> Option<&'static CFString> {
    // SAFETY: the name is a valid C string, and looking a symbol up in the
    // images already loaded has no other precondition.
    let symbol = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
    let constant = NonNull::new(symbol.cast::<*const CFString>())?;
    // SAFETY: the symbol is the address of a `CFStringRef` the framework set
    // before `main` and never changes or frees; the framework is linked, so it
    // is never unloaded.
    unsafe { constant.as_ref().as_ref() }
}

/// The options of one trust check: whether to ask the person, and what about,
/// if not the process as a whole.
fn trust_options(
    prompt: bool,
    target: Option<(&CFString, &CFType)>,
) -> CFRetained<CFDictionary<CFString, CFType>> {
    // SAFETY: reading an immutable constant of the framework.
    let prompt_option = unsafe { kAXTrustedCheckOptionPrompt };
    let mut keys = vec![prompt_option];
    let mut values: Vec<&CFType> = vec![CFBoolean::new(prompt)];
    if let Some((option, asked_about)) = target {
        keys.push(option);
        values.push(asked_about);
    }
    CFDictionary::from_slices(&keys, &values)
}

fn trusted_with(options: &CFDictionary<CFString, CFType>) -> bool {
    // SAFETY: the options are the documented keys, each with a value of its
    // documented type, as `trust_options` makes them.
    unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) }
}

/// Whether this process is a trusted Accessibility client now. Never prompts.
fn process_trusted() -> bool {
    // SAFETY: the function has no preconditions; it only reads whether this
    // process is trusted, and never prompts.
    unsafe { AXIsProcessTrusted() }
}

/// Frees an observer target made in `watch_application`.
fn release_target(target: *mut ObserverTarget) {
    // SAFETY: the target was made by `Box::into_raw` in `watch_application` and
    // is freed exactly once, here, after its observer can no longer call back
    // and so no other pointer to it is in use.
    drop(unsafe { Box::from_raw(target) });
}

/// The wake source's perform callback. Signalling the source is enough to
/// end the run loop's turn, so there is nothing to do.
unsafe extern "C-unwind" fn woken(_info: *mut c_void) {}

/// An observer's callback: records which application reported a change.
unsafe extern "C-unwind" fn window_notification(
    _observer: NonNull<AXObserver>,
    _element: NonNull<AXUIElement>,
    _notification: NonNull<CFString>,
    reference: *mut c_void,
) {
    // SAFETY: the reference constant is the address of the application's
    // boxed `ObserverTarget`, registered in `watch_application`. The box is
    // dropped only after the observer's source has left the run loop, and the
    // run loop calls this only on the main thread that owns the target.
    let Some(target) = (unsafe { reference.cast::<ObserverTarget>().as_ref() }) else {
        return;
    };
    // The queue is borrowed only between turns of the run loop, never while a
    // callback can run; if it ever were, the resync still finds the change.
    if let Ok(mut queue) = target.queue.try_borrow_mut() {
        queue.windows_changed.insert(target.process_id);
    }
}

/// The macOS window system. It lives on the main thread.
pub struct AccessibilityWindowSystem {
    names: AccessibilityNames,
    messaging_timeout: Duration,
    /// Whether the timeout is in force. It is set once trusted, and tried
    /// again at each trust check until it is.
    messaging_timeout_applied: bool,
    /// Failure categories waiting to be counted, each at most once.
    failures: Vec<&'static str>,
    run_loop: CFRetained<CFRunLoop>,
    wake_source: CFRetained<CFRunLoopSource>,
    waker: Arc<RunLoopWaker>,
    queue: Rc<RefCell<SignalQueue>>,
    watched: BTreeMap<ProcessIdentifier, WatchedApplication>,
    /// Absent before macOS 27.3.
    application_targets: Option<ApplicationTargets>,
    workspace_observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    notification_center: Retained<NSNotificationCenter>,
}

/// Why the window system could not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartFailure {
    /// The main run loop could not be found.
    NoRunLoop,
    /// The wake source could not be created.
    NoWakeSource,
}

impl StartFailure {
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::NoRunLoop => "no_run_loop",
            Self::NoWakeSource => "no_wake_source",
        }
    }
}

impl AccessibilityWindowSystem {
    /// Sets up the wake source, the workspace notifications and the
    /// messaging timeout. Needs the main thread, which the marker proves.
    ///
    /// # Errors
    ///
    /// When the run loop or its wake source cannot be had.
    pub fn new(
        _main_thread: MainThreadMarker,
        timings: &ProviderTimings,
    ) -> Result<Self, StartFailure> {
        let run_loop = CFRunLoop::main().ok_or(StartFailure::NoRunLoop)?;
        let mut context = CFRunLoopSourceContext {
            version: 0,
            info: ptr::null_mut(),
            retain: None,
            release: None,
            copyDescription: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(woken),
        };
        // SAFETY: the context is a valid version 0 context whose only callback
        // ignores its null info pointer; Core Foundation copies the context
        // before this returns, so the local may go out of scope.
        let wake_source = unsafe { CFRunLoopSource::new(None, 0, &raw mut context) }
            .ok_or(StartFailure::NoWakeSource)?;
        // SAFETY: reading an immutable Core Foundation constant.
        let default_mode = unsafe { kCFRunLoopDefaultMode };
        run_loop.add_source(Some(&wake_source), default_mode);
        let queue = Rc::new(RefCell::new(SignalQueue::default()));
        let notification_center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: reading immutable AppKit constants.
        let workspace_names = unsafe {
            [
                NSWorkspaceDidLaunchApplicationNotification,
                NSWorkspaceDidTerminateApplicationNotification,
            ]
        };
        let main_queue = NSOperationQueue::mainQueue();
        let workspace_observers = workspace_names
            .into_iter()
            .map(|name| {
                let applications_queue = Rc::clone(&queue);
                let block = RcBlock::new(move |_notification: NonNull<NSNotification>| {
                    autoreleasepool(|_pool| {
                        if let Ok(mut pending) = applications_queue.try_borrow_mut() {
                            pending.applications_changed = true;
                        }
                    });
                });
                // SAFETY: no object filter is given, so its type does not
                // matter. The block captures state that belongs to the main
                // thread, and it runs only there: it is queued on the main
                // operation queue, which runs on the main thread.
                unsafe {
                    notification_center.addObserverForName_object_queue_usingBlock(
                        Some(name),
                        None,
                        Some(&main_queue),
                        &block,
                    )
                }
            })
            .collect();
        let waker = Arc::new(RunLoopWaker {
            source: wake_source.clone(),
            run_loop: run_loop.clone(),
        });
        Ok(Self {
            names: AccessibilityNames::new(),
            messaging_timeout: timings.messaging_timeout,
            messaging_timeout_applied: false,
            failures: Vec::new(),
            run_loop,
            wake_source,
            waker,
            queue,
            watched: BTreeMap::new(),
            application_targets: ApplicationTargets::find(),
            workspace_observers,
            notification_center,
        })
    }

    /// Sets the messaging timeout for every element of this process, which
    /// setting it on the system wide element does (`AXUIElement.h`).
    fn apply_messaging_timeout(&self) -> bool {
        // SAFETY: creating the system wide element has no preconditions.
        let system_wide = unsafe { AXUIElement::new_system_wide() };
        // SAFETY: the element is valid for the call.
        let error =
            unsafe { system_wide.set_messaging_timeout(self.messaging_timeout.as_secs_f32()) };
        error == AXError::Success
    }

    /// Runs the main run loop for at most `within`, returning early when a
    /// source was handled.
    fn turn_run_loop(within: Duration) -> CFRunLoopRunResult {
        // SAFETY: reading an immutable Core Foundation constant.
        let default_mode = unsafe { kCFRunLoopDefaultMode };
        CFRunLoop::run_in_mode(default_mode, within.as_secs_f64(), true)
    }

    fn application_element(process_id: ProcessIdentifier) -> Option<CFRetained<AXUIElement>> {
        let process_id = i32::try_from(process_id).ok()?;
        // SAFETY: creating an application element has no preconditions; an
        // identifier with no process behind it yields an element whose every
        // request fails.
        Some(unsafe { AXUIElement::new_application(process_id) })
    }

    fn running_application(
        process_id: ProcessIdentifier,
    ) -> Option<Retained<NSRunningApplication>> {
        let process_id = i32::try_from(process_id).ok()?;
        NSRunningApplication::runningApplicationWithProcessIdentifier(process_id)
    }

    /// Whether the person allows this process the application with this
    /// bundle identifier, or `None` before macOS 27.3. Never prompts, and
    /// never remembered, as the SDK's header asks: it can change at any time.
    fn trusted_for(&self, bundle_identifier: &str) -> Option<bool> {
        let targets = self.application_targets?;
        let identifier = CFString::from_str(bundle_identifier);
        Some(trusted_with(&trust_options(
            false,
            Some((targets.option, &identifier)),
        )))
    }

    /// Whether this process may read the application, as far as macOS can
    /// say. Asked when a call fails for a reason other than the API being
    /// disabled: a message that is not allowed can also come back as the
    /// messaging timeout on a busy machine, and the cause is then the
    /// permission, not the application.
    fn trusted_for_process(&self, process_id: Option<ProcessIdentifier>) -> bool {
        process_id
            .and_then(Self::running_application)
            .and_then(|running| running.bundleIdentifier())
            .and_then(|identifier| self.trusted_for(&identifier.to_string()))
            .unwrap_or_else(process_trusted)
    }

    /// As [`Self::trusted_for_process`], for a window's application.
    fn trusted_for_window(&self, window: &AccessibilityWindow) -> bool {
        let mut process_id: libc::pid_t = 0;
        // SAFETY: the element is valid and the out pointer is a valid local.
        // The element holds its process id, so no message is sent.
        let error = unsafe { window.0.pid(NonNull::from(&mut process_id)) };
        self.trusted_for_process(
            (error == AXError::Success)
                .then(|| ProcessIdentifier::try_from(process_id).ok())
                .flatten(),
        )
    }

    /// Reads one attribute. `Ok(None)` when the element has no such value.
    fn attribute(
        element: &AXUIElement,
        attribute: &CFString,
    ) -> Result<Option<CFRetained<CFType>>, AXError> {
        let mut value: *const CFType = ptr::null();
        // SAFETY: the out pointer is a valid local. On success the function
        // stores a reference the caller owns, which `from_raw` takes over.
        let error = unsafe { element.copy_attribute_value(attribute, NonNull::from(&mut value)) };
        if error == AXError::NoValue || error == AXError::AttributeUnsupported {
            return Ok(None);
        }
        if error != AXError::Success {
            return Err(error);
        }
        // SAFETY: the pointer came from a successful copy, so it is a valid
        // reference this function owns.
        Ok(NonNull::new(value.cast_mut()).map(|pointer| unsafe { CFRetained::from_raw(pointer) }))
    }

    fn text_attribute(
        element: &AXUIElement,
        attribute: &CFString,
    ) -> Result<Option<String>, AXError> {
        Ok(Self::attribute(element, attribute)?
            .and_then(|value| value.downcast::<CFString>().ok())
            .map(|text| text.to_string()))
    }

    /// Reads a geometry attribute held in an `AXValue`, as the type whose
    /// value kind the type itself names.
    fn geometry_attribute<Geometry: AccessibilityGeometry>(
        element: &AXUIElement,
        attribute: &CFString,
    ) -> Result<Option<Geometry>, AXError> {
        let mut geometry = Geometry::zero();
        let Some(value) =
            Self::attribute(element, attribute)?.and_then(|value| value.downcast::<AXValue>().ok())
        else {
            return Ok(None);
        };
        // SAFETY: the out pointer is a valid `Geometry`, and
        // `AccessibilityGeometry` guarantees `Geometry::KIND` is the value kind
        // whose bytes are a `Geometry`; the call fails rather than writing
        // when the value holds another kind.
        let read = unsafe { value.value(Geometry::KIND, NonNull::from(&mut geometry).cast()) };
        Ok(read.then_some(geometry))
    }

    /// Reads one window, giving up between one message and the next when
    /// `interrupted` says a focus waits.
    fn read_window(
        &self,
        window: CFRetained<AXUIElement>,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Result<WindowRead, AXError> {
        match Self::window_attributes(&self.names, &window, interrupted) {
            Ok(Some(attributes)) => Ok(WindowRead::Read(WindowReading {
                window: AccessibilityWindow(window),
                title: attributes.title,
                subrole: attributes.subrole,
                minimised: attributes.minimised,
                frame: attributes.frame,
            })),
            Ok(None) => Ok(WindowRead::Interrupted),
            Err(error) if error == AXError::InvalidUIElement => Ok(WindowRead::Closed),
            Err(error) => Err(error),
        }
    }

    /// One message per attribute, asking `interrupted` before each after the
    /// first. `Ok(None)` when given up.
    fn window_attributes(
        names: &AccessibilityNames,
        window: &AXUIElement,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Result<Option<WindowAttributes>, AXError> {
        let title = Self::text_attribute(window, &names.title)?;
        if interrupted() {
            return Ok(None);
        }
        let subrole = Self::text_attribute(window, &names.subrole)?;
        if interrupted() {
            return Ok(None);
        }
        let minimised = Self::attribute(window, &names.minimised)?
            .and_then(|value| value.downcast::<CFBoolean>().ok())
            .is_some_and(|flag| flag.value());
        if interrupted() {
            return Ok(None);
        }
        let position = Self::geometry_attribute::<CGPoint>(window, &names.position)?;
        if interrupted() {
            return Ok(None);
        }
        let size = Self::geometry_attribute::<CGSize>(window, &names.size)?;
        let frame = position.zip(size).map(|(origin, extent)| WindowFrame {
            left: origin.x,
            top: origin.y,
            width: extent.width,
            height: extent.height,
        });
        Ok(Some(WindowAttributes {
            title,
            subrole,
            minimised,
            frame,
        }))
    }

    /// What a failed read means. Any failure but the API disabled or the
    /// element gone asks `trusted`, since an untrusted process's message can
    /// come back as the messaging timeout on a busy machine: the permission
    /// is then the cause, reported at once, not an application taken for
    /// unresponsive.
    fn read_failure(error: AXError, trusted: impl FnOnce() -> bool) -> ReadFailure {
        if error == AXError::APIDisabled {
            ReadFailure::PermissionMissing
        } else if error == AXError::InvalidUIElement {
            ReadFailure::ApplicationGone
        } else if !trusted() {
            ReadFailure::PermissionMissing
        } else if error == AXError::CannotComplete {
            ReadFailure::ApplicationUnresponsive
        } else {
            ReadFailure::Other
        }
    }

    /// What a failed focus step means, asking `trusted` as
    /// [`Self::read_failure`] does.
    fn step_failure(error: AXError, trusted: impl FnOnce() -> bool) -> StepFailure {
        if error == AXError::APIDisabled {
            StepFailure::PermissionMissing
        } else if error == AXError::InvalidUIElement {
            StepFailure::WindowGone
        } else if !trusted() {
            StepFailure::PermissionMissing
        } else {
            StepFailure::Refused
        }
    }

    fn set_flag(element: &AXUIElement, attribute: &CFString, flag: bool) -> AXError {
        // SAFETY: reading immutable Core Foundation constants.
        let constant = unsafe {
            if flag {
                kCFBooleanTrue
            } else {
                kCFBooleanFalse
            }
        };
        let Some(value) = constant else {
            return AXError::Failure;
        };
        // SAFETY: both references are valid for the call.
        unsafe { element.set_attribute_value(attribute, value) }
    }

    /// Takes an application's observer source off the run loop. The target
    /// box is dropped after, with the rest of the watch.
    fn unwatch(&self, watch: WatchedApplication) {
        // SAFETY: reading an immutable Core Foundation constant.
        let default_mode = unsafe { kCFRunLoopDefaultMode };
        self.run_loop
            .remove_source(Some(&watch.source), default_mode);
        watch.source.invalidate();
        drop(watch.observer);
        release_target(watch.target);
    }
}

/// A process's launch identity: its start time as the kernel records it, in
/// microseconds since 1970. A later process given the same process id starts
/// later, so it never shares the identity. Taken from the kernel rather than
/// the workspace's launch date, which is absent for an application that Launch
/// Services did not start (two of fourteen regular applications on the
/// development machine), and needs no permission. Zero when there is no such
/// process.
#[must_use]
pub fn process_launch_identity(process_id: ProcessIdentifier) -> u64 {
    let Ok(process_id) = i32::try_from(process_id) else {
        return 0;
    };
    let mut information = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let Ok(size) = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()) else {
        return 0;
    };
    // SAFETY: the buffer is a valid, writable `proc_bsdinfo` of `size` bytes,
    // which is what `PROC_PIDTBSDINFO` writes; the call writes nothing past
    // the size it is given.
    let written = unsafe {
        libc::proc_pidinfo(
            process_id,
            libc::PROC_PIDTBSDINFO,
            0,
            information.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return 0;
    }
    // SAFETY: the structure is plain integers and byte arrays, for which the
    // zeroed bytes it started with are already valid, and the kernel filled
    // all of it.
    let information = unsafe { information.assume_init() };
    information
        .pbi_start_tvsec
        .saturating_mul(1_000_000)
        .saturating_add(information.pbi_start_tvusec)
}

/// The platform calls themselves. Each runs inside an autorelease pool, in
/// the trait implementation below, so nothing the frameworks autorelease
/// outlives the call: the main thread never drains a pool of its
/// own, so without these memory grows with every pass.
impl AccessibilityWindowSystem {
    fn unpooled_accessibility_trusted(&mut self) -> bool {
        // SAFETY: the function has no preconditions; it only reads whether
        // this process is trusted, and never prompts.
        let trusted = unsafe { AXIsProcessTrusted() };
        if trusted && !self.messaging_timeout_applied {
            self.messaging_timeout_applied = self.apply_messaging_timeout();
            if !self.messaging_timeout_applied
                && !self.failures.contains(&category::MESSAGING_TIMEOUT_UNSET)
            {
                self.failures.push(category::MESSAGING_TIMEOUT_UNSET);
            }
        }
        trusted
    }

    fn unpooled_application_allowed(&self, application: &RunningApplication) -> bool {
        application
            .bundle_identifier
            .as_deref()
            .and_then(|identifier| self.trusted_for(identifier))
            .unwrap_or(true)
    }

    /// For every application where that can be said, as a person who chooses
    /// applications is still free to. On macOS 27.3.1 this shows no dialog,
    /// but lists this program under Recently Requested in System Settings.
    fn unpooled_ask_for_permission(&self) {
        let options = self.application_targets.map_or_else(
            || trust_options(true, None),
            |targets| {
                let asked_about = CFArray::from_objects(&[targets.every_application]);
                trust_options(true, Some((targets.option, asked_about.as_opaque())))
            },
        );
        // The answer is only whether it is trusted already.
        let _ = trusted_with(&options);
    }

    fn unpooled_regular_applications() -> Vec<RunningApplication> {
        NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .filter(|running| {
                running.activationPolicy() == NSApplicationActivationPolicy::Regular
                    && !running.isTerminated()
            })
            .filter_map(|running| {
                let process_id = u32::try_from(running.processIdentifier()).ok()?;
                Some(RunningApplication {
                    process_id,
                    bundle_identifier: running.bundleIdentifier().map(|text| text.to_string()),
                    display_name: running.localizedName().map(|text| text.to_string()),
                    launch_identity: process_launch_identity(process_id),
                })
            })
            .collect()
    }

    /// One application's windows: a message for the list, then one per
    /// attribute of each window, asking `interrupted` between them. `None`
    /// when given up, with nothing of the read kept.
    fn unpooled_windows_of(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Option<Result<Vec<WindowReading<AccessibilityWindow>>, ReadFailure>> {
        let Some(element) = Self::application_element(process_id) else {
            return Some(Err(ReadFailure::ApplicationGone));
        };
        let list = match Self::attribute(&element, &self.names.windows) {
            Ok(list) => list,
            Err(error) => {
                return Some(Err(Self::read_failure(error, || {
                    self.trusted_for_process(Some(process_id))
                })));
            }
        };
        let Some(list) = list.and_then(|value| value.downcast::<CFArray>().ok()) else {
            return Some(Ok(Vec::new()));
        };
        // SAFETY: the array's elements are Core Foundation objects, which is
        // all `CFType` asks; each is checked to be an element before use.
        let list = unsafe { CFRetained::cast_unchecked::<CFArray<CFType>>(list) };
        let mut readings = Vec::with_capacity(list.len().min(limit));
        for value in list.iter().take(limit) {
            let Ok(window) = value.downcast::<AXUIElement>() else {
                continue;
            };
            if interrupted() {
                return None;
            }
            match self.read_window(window, interrupted) {
                Ok(WindowRead::Read(reading)) => readings.push(reading),
                Ok(WindowRead::Closed) => {}
                Ok(WindowRead::Interrupted) => return None,
                Err(error) => {
                    return Some(Err(Self::read_failure(error, || {
                        self.trusted_for_process(Some(process_id))
                    })));
                }
            }
        }
        Some(Ok(readings))
    }

    fn unpooled_watch_application(
        &mut self,
        process_id: ProcessIdentifier,
    ) -> Result<(), ReadFailure> {
        if self.watched.contains_key(&process_id) {
            return Ok(());
        }
        let signed_id = i32::try_from(process_id).map_err(|_| ReadFailure::ApplicationGone)?;
        let element = Self::application_element(process_id).ok_or(ReadFailure::ApplicationGone)?;
        let mut created: *mut AXObserver = ptr::null_mut();
        // SAFETY: the callback matches the observer callback type and only
        // reads its reference constant as documented there; the out pointer is
        // a valid local.
        let error = unsafe {
            AXObserver::create(
                signed_id,
                Some(window_notification),
                NonNull::from(&mut created),
            )
        };
        if error != AXError::Success {
            return Err(Self::read_failure(error, || {
                self.trusted_for_process(Some(process_id))
            }));
        }
        // SAFETY: a successful create stores an observer the caller owns.
        let observer = NonNull::new(created)
            .map(|pointer| unsafe { CFRetained::from_raw(pointer) })
            .ok_or(ReadFailure::Other)?;
        let target = Box::into_raw(Box::new(ObserverTarget {
            process_id,
            queue: Rc::clone(&self.queue),
        }));
        let reference = target.cast::<c_void>();
        for notification in &self.names.notifications {
            // SAFETY: the observer, element and name are valid; the reference
            // constant is the target, which stays allocated until the
            // observer's source has left the run loop (see `unwatch`).
            let error = unsafe { observer.add_notification(&element, notification, reference) };
            let tolerated = error == AXError::Success
                || error == AXError::NotificationUnsupported
                || error == AXError::NotificationAlreadyRegistered;
            if !tolerated {
                // The observer's source was never added to a run loop, so
                // it cannot call back: the observer goes, then the target.
                drop(observer);
                release_target(target);
                return Err(Self::read_failure(error, || {
                    self.trusted_for_process(Some(process_id))
                }));
            }
        }
        // SAFETY: the observer is valid.
        let source = unsafe { observer.run_loop_source() };
        // SAFETY: reading an immutable Core Foundation constant.
        let default_mode = unsafe { kCFRunLoopDefaultMode };
        self.run_loop.add_source(Some(&source), default_mode);
        self.watched.insert(
            process_id,
            WatchedApplication {
                observer,
                source,
                target,
            },
        );
        Ok(())
    }

    fn unpooled_forget_application(&mut self, process_id: ProcessIdentifier) {
        if let Some(watch) = self.watched.remove(&process_id) {
            self.unwatch(watch);
        }
        if let Ok(mut queue) = self.queue.try_borrow_mut() {
            queue.windows_changed.remove(&process_id);
        }
    }

    fn unpooled_unminimise(&mut self, window: &AccessibilityWindow) -> Result<(), StepFailure> {
        let error = Self::set_flag(&window.0, &self.names.minimised, false);
        if error == AXError::Success {
            Ok(())
        } else {
            Err(Self::step_failure(error, || {
                self.trusted_for_window(window)
            }))
        }
    }

    fn unpooled_activate(process_id: ProcessIdentifier) -> bool {
        Self::running_application(process_id).is_some_and(|running| {
            running.activateWithOptions(NSApplicationActivationOptions::empty())
        })
    }

    fn unpooled_raise(&mut self, window: &AccessibilityWindow) -> Result<(), StepFailure> {
        // SAFETY: the element and action name are valid for the call.
        let error = unsafe { window.0.perform_action(&self.names.raise) };
        if error != AXError::Success {
            return Err(Self::step_failure(error, || {
                self.trusted_for_window(window)
            }));
        }
        // Making the window main moves keyboard focus to it within its
        // application (experiment 2). An application with no such attribute
        // has nothing more to do once raised.
        let error = Self::set_flag(&window.0, &self.names.main, true);
        let absent = error == AXError::AttributeUnsupported || error == AXError::NoValue;
        if error == AXError::Success || absent {
            Ok(())
        } else {
            Err(Self::step_failure(error, || {
                self.trusted_for_window(window)
            }))
        }
    }

    fn unpooled_wait_until_active(process_id: ProcessIdentifier, within: Duration) -> bool {
        let Some(running) = Self::running_application(process_id) else {
            return false;
        };
        let deadline = Instant::now() + within;
        loop {
            if running.isActive() {
                return true;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            // The run loop delivers the activation that `isActive` reports.
            Self::turn_run_loop(remaining.min(ACTIVATION_CHECK_INTERVAL));
        }
    }

    fn unpooled_wait_for_signals(&mut self, timeout: Duration) -> Vec<PlatformSignal> {
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let result = Self::turn_run_loop(remaining.min(LONGEST_RUN_LOOP_TURN));
            let pending = self.queue.try_borrow().is_ok_and(|queue| !queue.is_empty());
            // A source handled with nothing queued was the wake source: the
            // session has a focus request or has ended.
            if pending || result == CFRunLoopRunResult::HandledSource || remaining.is_zero() {
                break;
            }
            if result == CFRunLoopRunResult::Finished {
                // No source at all: cannot happen while the wake source is
                // added, and would otherwise spin.
                std::thread::sleep(remaining.min(LONGEST_RUN_LOOP_TURN));
            }
        }
        self.queue
            .try_borrow_mut()
            .map_or_else(|_| Vec::new(), |mut queue| queue.drain())
    }
}

impl WindowSystem for AccessibilityWindowSystem {
    type Window = AccessibilityWindow;

    fn accessibility_trusted(&mut self) -> bool {
        autoreleasepool(|_pool| self.unpooled_accessibility_trusted())
    }

    fn permission_is_per_application(&self) -> bool {
        self.application_targets.is_some()
    }

    fn application_allowed(&mut self, application: &RunningApplication) -> bool {
        autoreleasepool(|_pool| self.unpooled_application_allowed(application))
    }

    fn ask_for_permission(&mut self) {
        autoreleasepool(|_pool| self.unpooled_ask_for_permission());
    }

    fn regular_applications(&mut self) -> Vec<RunningApplication> {
        autoreleasepool(|_pool| Self::unpooled_regular_applications())
    }

    fn windows_of(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
    ) -> Result<Vec<WindowReading<AccessibilityWindow>>, ReadFailure> {
        autoreleasepool(|_pool| self.unpooled_windows_of(process_id, limit, &mut || false))
            .unwrap_or(Err(ReadFailure::Other))
    }

    fn windows_of_until(
        &mut self,
        process_id: ProcessIdentifier,
        limit: usize,
        interrupted: &mut dyn FnMut() -> bool,
    ) -> Option<Result<Vec<WindowReading<AccessibilityWindow>>, ReadFailure>> {
        autoreleasepool(|_pool| self.unpooled_windows_of(process_id, limit, interrupted))
    }

    fn watch_application(&mut self, process_id: ProcessIdentifier) -> Result<(), ReadFailure> {
        autoreleasepool(|_pool| self.unpooled_watch_application(process_id))
    }

    fn forget_application(&mut self, process_id: ProcessIdentifier) {
        autoreleasepool(|_pool| self.unpooled_forget_application(process_id));
    }

    fn unminimise(&mut self, window: &AccessibilityWindow) -> Result<(), StepFailure> {
        autoreleasepool(|_pool| self.unpooled_unminimise(window))
    }

    fn activate(&mut self, process_id: ProcessIdentifier) -> bool {
        autoreleasepool(|_pool| Self::unpooled_activate(process_id))
    }

    fn raise(&mut self, window: &AccessibilityWindow) -> Result<(), StepFailure> {
        autoreleasepool(|_pool| self.unpooled_raise(window))
    }

    fn wait_until_active(&mut self, process_id: ProcessIdentifier, within: Duration) -> bool {
        autoreleasepool(|_pool| Self::unpooled_wait_until_active(process_id, within))
    }

    fn wait_for_signals(&mut self, timeout: Duration) -> Vec<PlatformSignal> {
        autoreleasepool(|_pool| self.unpooled_wait_for_signals(timeout))
    }

    fn waker(&self) -> Arc<dyn ProviderWaker> {
        self.waker.clone()
    }

    fn drain_failures(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.failures)
    }
}

impl Drop for AccessibilityWindowSystem {
    fn drop(&mut self) {
        for watch in std::mem::take(&mut self.watched).into_values() {
            self.unwatch(watch);
        }
        for observer in self.workspace_observers.drain(..) {
            // SAFETY: the observer was returned by this centre's
            // `addObserverForName`, as removal requires.
            unsafe { self.notification_center.removeObserver(observer.as_ref()) };
        }
        // SAFETY: reading an immutable Core Foundation constant.
        let default_mode = unsafe { kCFRunLoopDefaultMode };
        self.run_loop
            .remove_source(Some(&self.wake_source), default_mode);
        self.wake_source.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNTRUSTED: fn() -> bool = || false;
    const TRUSTED: fn() -> bool = || true;

    // These build and look up what the trust checks take, and never call one.

    #[test]
    fn a_constant_this_macos_has_is_found_by_name_and_one_it_lacks_is_not() {
        let found = string_constant(c"kAXTrustedCheckOptionPrompt").expect("in every macOS");
        // SAFETY: reading an immutable constant of the framework.
        assert_eq!(found, unsafe { kAXTrustedCheckOptionPrompt });
        assert!(string_constant(c"kAXTrustedCheckOptionThatNeverWas").is_none());
    }

    #[test]
    fn a_trust_check_asks_the_person_only_when_told_and_names_its_target() {
        // SAFETY: reading an immutable constant of the framework.
        let prompt = unsafe { kAXTrustedCheckOptionPrompt };
        let quiet = trust_options(false, None);
        assert_eq!(quiet.len(), 1);
        assert_eq!(quiet.get(prompt).as_deref(), Some(&**CFBoolean::new(false)));
        let option = CFString::from_static_str("the target option");
        let target = CFString::from_static_str("org.example.editor");
        let asking = trust_options(true, Some((&option, &target)));
        assert_eq!(asking.len(), 2);
        assert_eq!(asking.get(prompt).as_deref(), Some(&**CFBoolean::new(true)));
        assert_eq!(asking.get(&option).as_deref(), Some(&**target));
    }

    #[test]
    fn a_read_timing_out_in_an_untrusted_process_is_the_permission_missing() {
        assert_eq!(
            AccessibilityWindowSystem::read_failure(AXError::CannotComplete, UNTRUSTED),
            ReadFailure::PermissionMissing
        );
        assert_eq!(
            AccessibilityWindowSystem::read_failure(AXError::Failure, UNTRUSTED),
            ReadFailure::PermissionMissing
        );
    }

    #[test]
    fn a_read_timing_out_in_a_trusted_process_is_the_application_unresponsive() {
        assert_eq!(
            AccessibilityWindowSystem::read_failure(AXError::CannotComplete, TRUSTED),
            ReadFailure::ApplicationUnresponsive
        );
        assert_eq!(
            AccessibilityWindowSystem::read_failure(AXError::Failure, TRUSTED),
            ReadFailure::Other
        );
    }

    #[test]
    fn a_disabled_api_or_a_gone_element_needs_no_trust_check() {
        let asked = || -> bool { panic!("the trust check was asked") };
        assert_eq!(
            AccessibilityWindowSystem::read_failure(AXError::APIDisabled, asked),
            ReadFailure::PermissionMissing
        );
        assert_eq!(
            AccessibilityWindowSystem::read_failure(AXError::InvalidUIElement, asked),
            ReadFailure::ApplicationGone
        );
        assert_eq!(
            AccessibilityWindowSystem::step_failure(AXError::InvalidUIElement, asked),
            StepFailure::WindowGone
        );
    }

    #[test]
    fn a_focus_step_failing_in_an_untrusted_process_is_the_permission_missing() {
        assert_eq!(
            AccessibilityWindowSystem::step_failure(AXError::CannotComplete, UNTRUSTED),
            StepFailure::PermissionMissing
        );
        assert_eq!(
            AccessibilityWindowSystem::step_failure(AXError::CannotComplete, TRUSTED),
            StepFailure::Refused
        );
    }
}

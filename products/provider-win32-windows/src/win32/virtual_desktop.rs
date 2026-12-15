//! `IVirtualDesktopManager`, the documented shell interface that says
//! whether a window is on the current virtual desktop (`shobjidl_core.h`).
//! It is the one COM interface the provider uses, so it is called through
//! its documented vtable here rather than by adding the `windows` crate.
//! Only `IsWindowOnCurrentVirtualDesktop` is called; the interface's other
//! methods, including the one that moves windows between desktops, are not.

use std::ffi::c_void;
use std::ptr::NonNull;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows_sys::core::{BOOL, GUID, HRESULT};

/// `CLSID_VirtualDesktopManager`.
const VIRTUAL_DESKTOP_MANAGER_CLASS: GUID =
    GUID::from_u128(0xaa50_9086_5ca9_4c25_8f95_589d_3c07_b48a);

/// `IID_IVirtualDesktopManager`.
const VIRTUAL_DESKTOP_MANAGER_INTERFACE: GUID =
    GUID::from_u128(0xa5cd_92ff_29be_454c_8d04_d828_79fb_3f1b);

/// The start of the interface's vtable, in its declared order: the three
/// `IUnknown` methods, then `IsWindowOnCurrentVirtualDesktop`. The entries
/// after it are never read, so they are not declared.
#[repr(C)]
struct ManagerVtable {
    _query_interface: usize,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut ManagerObject) -> u32,
    is_window_on_current_virtual_desktop:
        unsafe extern "system" fn(*mut ManagerObject, HWND, *mut BOOL) -> HRESULT,
}

/// A COM object: a pointer to its vtable first.
#[repr(C)]
struct ManagerObject {
    vtable: *const ManagerVtable,
}

/// A held reference to the shell's virtual desktop manager, released when
/// dropped. Not `Send`: it is used on the thread that created it.
pub struct VirtualDesktops {
    manager: NonNull<ManagerObject>,
}

impl VirtualDesktops {
    /// The manager, or `None` when the shell does not provide it, as with no
    /// Explorer running. COM must already be initialised on this thread.
    pub fn create() -> Option<Self> {
        let mut created: *mut c_void = std::ptr::null_mut();
        // SAFETY: documented class and interface ids, and a valid place for
        // the interface pointer, which is written only on success.
        let result = unsafe {
            CoCreateInstance(
                &VIRTUAL_DESKTOP_MANAGER_CLASS,
                std::ptr::null_mut(),
                CLSCTX_ALL,
                &VIRTUAL_DESKTOP_MANAGER_INTERFACE,
                &raw mut created,
            )
        };
        if result < 0 {
            return None;
        }
        NonNull::new(created.cast::<ManagerObject>()).map(|manager| Self { manager })
    }

    /// Whether the window is on the current virtual desktop, or `None` when
    /// the manager cannot say.
    pub fn on_current_desktop(&self, window: HWND) -> Option<bool> {
        let mut on_current: BOOL = 0;
        // SAFETY: `manager` is a live `IVirtualDesktopManager` this value
        // holds a reference to, so its vtable is the interface's, whose
        // fourth entry is `IsWindowOnCurrentVirtualDesktop` with this
        // signature; `on_current` is a valid place for the answer.
        let result = unsafe {
            let object = self.manager.as_ptr();
            ((*(*object).vtable).is_window_on_current_virtual_desktop)(
                object,
                window,
                &raw mut on_current,
            )
        };
        (result >= 0).then_some(on_current != 0)
    }
}

impl Drop for VirtualDesktops {
    fn drop(&mut self) {
        // SAFETY: releases the one reference `create` obtained, once.
        unsafe {
            let object = self.manager.as_ptr();
            ((*(*object).vtable).release)(object);
        }
    }
}

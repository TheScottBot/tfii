//! Win32 calls the Windows transport tests make and the daemon never does:
//! opening the pipe as a client under another token, reading the pipe's
//! security descriptor back, and reading the level a client let the server
//! impersonate it at. Every `unsafe` block of the tests is here, each with
//! the reason it is sound; every function called is documented Win32.
#![allow(unsafe_code)]

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use tfii_client::win32::{LocalMemory, current_process_user};
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSidToSidW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    CreateRestrictedToken, DACL_SECURITY_INFORMATION, DuplicateTokenEx, GetTokenInformation,
    ImpersonateAnonymousToken, ImpersonateLoggedOnUser, PSECURITY_DESCRIPTOR, RevertToSelf,
    SID_AND_ATTRIBUTES, SecurityImpersonation, SetTokenInformation, TOKEN_ADJUST_DEFAULT,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_ELEVATION, TOKEN_IMPERSONATE,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenElevation, TokenImpersonation,
    TokenImpersonationLevel, TokenIntegrityLevel,
};
use windows_sys::Win32::System::Pipes::ImpersonateNamedPipeClient;
use windows_sys::Win32::System::SystemServices::SE_GROUP_INTEGRITY;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, OpenProcessToken, OpenThreadToken,
};

/// A client token the descriptor is expected to refuse.
#[derive(Debug, Clone, Copy)]
pub enum RefusedToken {
    /// The anonymous logon's token.
    Anonymous,
    /// The user's own token with the user's identifier made deny only, as
    /// experiment 11 stood in for another user.
    DenyOnlyUser,
    /// The user's own token at low integrity.
    LowIntegrity,
}

/// The low mandatory level, `S-1-16-4096`, in its binary form.
const LOW_INTEGRITY: [u8; 12] = [1, 1, 0, 0, 0, 0, 0, 16, 0x00, 0x10, 0, 0];

fn failed_if_zero(succeeded: i32) -> std::io::Result<()> {
    if succeeded == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

fn owned(opened: HANDLE) -> OwnedHandle {
    // SAFETY: a handle a call made just now opened for this caller alone.
    unsafe { OwnedHandle::from_raw_handle(opened) }
}

/// This process's token, opened for `access`.
fn own_token(access: u32) -> std::io::Result<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo handle of this process is always valid, and `token`
    // is a valid place for the opened handle.
    failed_if_zero(unsafe { OpenProcessToken(GetCurrentProcess(), access, &raw mut token) })?;
    Ok(owned(token))
}

/// Makes this thread act as `token`'s client until [`RevertToSelf`].
fn impersonate(token: RefusedToken) -> std::io::Result<()> {
    match token {
        RefusedToken::Anonymous => {
            // SAFETY: the pseudo handle of this thread is always valid.
            failed_if_zero(unsafe { ImpersonateAnonymousToken(GetCurrentThread()) })
        }
        RefusedToken::DenyOnlyUser => {
            let source = own_token(TOKEN_DUPLICATE | TOKEN_QUERY)?;
            let mut user = current_process_user()?.as_bytes().to_vec();
            let deny_only = SID_AND_ATTRIBUTES {
                Sid: user.as_mut_ptr().cast(),
                Attributes: 0,
            };
            let mut restricted: HANDLE = std::ptr::null_mut();
            // SAFETY: `source` is open for duplication, `deny_only` names one
            // identifier, which `user` keeps alive for the call, and
            // `restricted` is a valid place for the new token.
            failed_if_zero(unsafe {
                CreateRestrictedToken(
                    source.as_raw_handle(),
                    0,
                    1,
                    &raw const deny_only,
                    0,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    &raw mut restricted,
                )
            })?;
            let restricted = owned(restricted);
            // SAFETY: a token just made, open with every access.
            failed_if_zero(unsafe { ImpersonateLoggedOnUser(restricted.as_raw_handle()) })
        }
        RefusedToken::LowIntegrity => {
            let source = own_token(TOKEN_DUPLICATE | TOKEN_QUERY)?;
            let mut duplicate: HANDLE = std::ptr::null_mut();
            // SAFETY: `source` is open for duplication, and `duplicate` is a
            // valid place for the new token.
            failed_if_zero(unsafe {
                DuplicateTokenEx(
                    source.as_raw_handle(),
                    TOKEN_ADJUST_DEFAULT
                        | TOKEN_QUERY
                        | TOKEN_DUPLICATE
                        | TOKEN_IMPERSONATE
                        | TOKEN_ASSIGN_PRIMARY,
                    std::ptr::null(),
                    SecurityImpersonation,
                    TokenImpersonation,
                    &raw mut duplicate,
                )
            })?;
            let duplicate = owned(duplicate);
            let mut low = LOW_INTEGRITY;
            let label = TOKEN_MANDATORY_LABEL {
                Label: SID_AND_ATTRIBUTES {
                    Sid: low.as_mut_ptr().cast(),
                    Attributes: SE_GROUP_INTEGRITY.cast_unsigned(),
                },
            };
            let label_bytes = size_of::<TOKEN_MANDATORY_LABEL>() + LOW_INTEGRITY.len();
            // SAFETY: `label` points at the low level's identifier, which
            // `low` keeps alive for the call; the length counts both.
            failed_if_zero(unsafe {
                SetTokenInformation(
                    duplicate.as_raw_handle(),
                    TokenIntegrityLevel,
                    (&raw const label).cast(),
                    u32::try_from(label_bytes).unwrap_or(u32::MAX),
                )
            })?;
            // SAFETY: a token just made, open for impersonation.
            failed_if_zero(unsafe { ImpersonateLoggedOnUser(duplicate.as_raw_handle()) })
        }
    }
}

/// Opens `pipe_name` as a client under `token`, on a thread of its own so no
/// other code runs under it, and returns how the open ended.
pub fn open_as(token: RefusedToken, pipe_name: &str) -> std::io::Result<()> {
    let pipe_name = pipe_name.to_owned();
    std::thread::spawn(move || {
        impersonate(token)?;
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pipe_name)
            .map(drop);
        // SAFETY: ends this thread's impersonation; it takes no arguments.
        failed_if_zero(unsafe { RevertToSelf() })?;
        opened
    })
    .join()
    .unwrap_or_else(|_| Err(std::io::Error::other("the client thread panicked")))
}

/// The discretionary access control list of the pipe `server` is an
/// instance of, in the security descriptor definition language.
pub fn access_list_of(server: &impl AsRawHandle) -> std::io::Result<String> {
    let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `server` is an open pipe handle for the borrow's length; only
    // the descriptor is asked for, and `descriptor` is a valid place for it.
    let read = unsafe {
        GetSecurityInfo(
            server.as_raw_handle(),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut descriptor,
        )
    };
    if read != 0 {
        return Err(std::io::Error::from_raw_os_error(
            i32::try_from(read).unwrap_or(i32::MAX),
        ));
    }
    // SAFETY: allocated by `LocalAlloc` for the caller to free.
    let descriptor = unsafe { LocalMemory::from_local_alloc(descriptor) };
    let mut written: *mut u16 = std::ptr::null_mut();
    // SAFETY: a descriptor Windows just returned, and `written` is a valid
    // place for the string Windows allocates; its length is not asked for.
    failed_if_zero(unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor.as_ptr(),
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &raw mut written,
            std::ptr::null_mut(),
        )
    })?;
    // SAFETY: Windows just wrote `written`, allocated by `LocalAlloc`.
    unsafe { owned_wide_string(written) }
}

/// The full string form of a security identifier given in any form the
/// descriptor language accepts, such as `LA`, the alias Windows writes back
/// for the built in administrator.
pub fn full_sid_string(given: &str) -> std::io::Result<String> {
    let wide: Vec<u16> = given.encode_utf16().chain(std::iter::once(0)).collect();
    let mut sid: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: `wide` is null terminated and outlives the call; `sid` is a
    // valid place for the identifier Windows allocates.
    failed_if_zero(unsafe { ConvertStringSidToSidW(wide.as_ptr(), &raw mut sid) })?;
    // SAFETY: allocated by `LocalAlloc` for the caller to free.
    let sid = unsafe { LocalMemory::from_local_alloc(sid) };
    let mut written: *mut u16 = std::ptr::null_mut();
    // SAFETY: `sid` is the valid identifier Windows just made and is kept
    // alive by `sid`; `written` is a valid place for the string.
    failed_if_zero(unsafe { ConvertSidToStringSidW(sid.as_ptr(), &raw mut written) })?;
    // SAFETY: Windows just wrote `written`, allocated by `LocalAlloc`.
    unsafe { owned_wide_string(written) }
}

/// Reads and frees a null terminated wide string Windows allocated.
///
/// # Safety
///
/// `written` must be a null terminated string allocated by `LocalAlloc`,
/// owned by nothing else.
unsafe fn owned_wide_string(written: *mut u16) -> std::io::Result<String> {
    // SAFETY: allocated by `LocalAlloc` for the caller to free.
    let text = unsafe { LocalMemory::from_local_alloc(written.cast()) };
    let mut units = Vec::new();
    // SAFETY: a null terminated string Windows wrote, read up to its
    // terminator while `text` keeps it alive.
    unsafe {
        let mut next = text.as_ptr().cast::<u16>();
        while *next != 0 {
            units.push(*next);
            next = next.add(1);
        }
    }
    String::from_utf16(&units).map_err(std::io::Error::other)
}

/// The impersonation level the client of `server` allowed, read by
/// impersonating it on a thread of its own. The client must have written
/// to the pipe first.
pub fn client_impersonation_level(server: &impl AsRawHandle) -> std::io::Result<i32> {
    let pipe = server.as_raw_handle() as usize;
    std::thread::spawn(move || {
        // SAFETY: the pipe stays open while the caller waits on this thread.
        failed_if_zero(unsafe { ImpersonateNamedPipeClient(pipe as HANDLE) })?;
        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: this thread's pseudo handle is valid; the token is opened
        // as the process, not the client, and `token` is a valid place.
        let opened = failed_if_zero(unsafe {
            OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &raw mut token)
        });
        // SAFETY: ends this thread's impersonation; it takes no arguments.
        failed_if_zero(unsafe { RevertToSelf() })?;
        opened?;
        let token = owned(token);
        let mut level = 0_i32;
        let mut written = 0_u32;
        // SAFETY: `level` is the `SECURITY_IMPERSONATION_LEVEL` the class
        // asks for, and its length is the one passed.
        failed_if_zero(unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenImpersonationLevel,
                (&raw mut level).cast(),
                u32::try_from(size_of::<i32>()).unwrap_or(u32::MAX),
                &raw mut written,
            )
        })?;
        Ok(level)
    })
    .join()
    .unwrap_or_else(|_| Err(std::io::Error::other("the impersonating thread panicked")))
}

/// Whether this process's token is elevated.
pub fn elevated() -> std::io::Result<bool> {
    let token = own_token(TOKEN_QUERY)?;
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut written = 0_u32;
    // SAFETY: `elevation` is the `TOKEN_ELEVATION` the class asks for, and
    // its length is the one passed.
    failed_if_zero(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenElevation,
            (&raw mut elevation).cast(),
            u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or(u32::MAX),
            &raw mut written,
        )
    })?;
    Ok(elevation.TokenIsElevated != 0)
}

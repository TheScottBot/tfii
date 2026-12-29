//! The Win32 layer of the Windows transport, built on Windows only. It holds
//! every `unsafe` block in this crate, each with the reason it is sound, and
//! decides nothing: what each value means is decided in
//! [`crate::named_pipe`], which is tested on every platform.
//!
//! Every function called is documented Win32 (TRANSPORT.md, section 1,
//! Windows; Plan record): a process's token and its user from `advapi32`,
//! the session of a process and a pipe's server process from `kernel32`,
//! and the pipe itself through the runtime's named pipe client, opened at
//! the identification level. The daemon's side reuses the token reading
//! here rather than repeating it.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND, ERROR_NO_DATA, ERROR_PIPE_BUSY,
    ERROR_PIPE_NOT_CONNECTED, HANDLE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows_sys::Win32::Security::{
    GetLengthSid, GetTokenInformation, IsValidSid, OWNER_SECURITY_INFORMATION, PSID,
    SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::named_pipe::{self, SecurityIdentifier, check_server_user};
use crate::transport::ConnectError;

// The portable rules read Win32 errors through their own constants; they
// must be Win32's.
const _: () = assert!(named_pipe::ERROR_FILE_NOT_FOUND == ERROR_FILE_NOT_FOUND.cast_signed());
const _: () = assert!(named_pipe::ERROR_ACCESS_DENIED == ERROR_ACCESS_DENIED.cast_signed());
const _: () = assert!(named_pipe::ERROR_BROKEN_PIPE == ERROR_BROKEN_PIPE.cast_signed());
const _: () = assert!(named_pipe::ERROR_PIPE_BUSY == ERROR_PIPE_BUSY.cast_signed());
const _: () = assert!(named_pipe::ERROR_NO_DATA == ERROR_NO_DATA.cast_signed());
const _: () =
    assert!(named_pipe::ERROR_PIPE_NOT_CONNECTED == ERROR_PIPE_NOT_CONNECTED.cast_signed());
const _: () = assert!(SecurityIdentifier::MAXIMUM_BYTES == SECURITY_MAX_SID_SIZE as usize);

/// Words enough for a `TOKEN_USER` and the largest identifier, which
/// `GetTokenInformation` writes after it in the same buffer. Words, so the
/// buffer is aligned for the pointer `TOKEN_USER` starts with.
const TOKEN_USER_WORDS: usize =
    (size_of::<TOKEN_USER>() + SECURITY_MAX_SID_SIZE as usize).div_ceil(size_of::<usize>());

/// Memory Windows allocated for the caller with `LocalAlloc`, freed once,
/// when dropped.
pub struct LocalMemory(*mut c_void);

impl LocalMemory {
    /// Takes ownership of memory a Win32 call returned for the caller to free
    /// with `LocalFree`.
    ///
    /// # Safety
    ///
    /// `pointer` is null, or was allocated by `LocalAlloc` and is freed by
    /// nothing else.
    #[must_use]
    pub unsafe fn from_local_alloc(pointer: *mut c_void) -> Self {
        Self(pointer)
    }

    #[must_use]
    pub fn as_ptr(&self) -> *mut c_void {
        self.0
    }
}

// SAFETY: the memory is owned by this value alone and is only read through
// it or freed by it, which any thread may do: `LocalFree` is not bound to the
// allocating thread.
unsafe impl Send for LocalMemory {}

impl Drop for LocalMemory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: allocated by `LocalAlloc`, owned here alone, freed once.
            unsafe { LocalFree(self.0) };
        }
    }
}

/// `text` as a null terminated UTF-16 string, as the wide Win32 calls take.
#[must_use]
pub fn wide_null_terminated(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Takes ownership of a handle a Win32 call opened, or reads why it failed.
fn owned_handle(opened: HANDLE) -> std::io::Result<OwnedHandle> {
    if opened.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a handle the caller opened just now, owned by nothing else, so
    // it is closed once, when the `OwnedHandle` is dropped.
    Ok(unsafe { OwnedHandle::from_raw_handle(opened) })
}

/// The process's token, opened for query only.
fn process_token(opened_process: HANDLE) -> std::io::Result<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `opened_process` is a process handle the caller holds open, and
    // `token` is a valid place for the opened handle.
    if unsafe { OpenProcessToken(opened_process, TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    owned_handle(token)
}

/// The user's security identifier from an open token.
fn token_user(token: &OwnedHandle) -> std::io::Result<SecurityIdentifier> {
    let mut buffer = [0_usize; TOKEN_USER_WORDS];
    let buffer_bytes = u32::try_from(size_of_val(&buffer)).unwrap_or(u32::MAX);
    let mut written = 0_u32;
    // SAFETY: `buffer` holds `buffer_bytes` bytes, the length passed, and is
    // aligned for `TOKEN_USER`, the class asked for; `written` is a valid
    // place for the length.
    let read = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            buffer_bytes,
            &raw mut written,
        )
    };
    if read == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so the buffer starts with a `TOKEN_USER`,
    // which the buffer's alignment suits.
    let token_user = unsafe { buffer.as_ptr().cast::<TOKEN_USER>().read() };
    // SAFETY: the identifier points into `buffer`, still alive, where
    // Windows wrote it.
    unsafe { copied_identifier(token_user.User.Sid) }
}

/// A copy of an identifier Windows wrote.
///
/// # Safety
///
/// `identifier` is null, or points at memory Windows wrote an identifier to,
/// alive for the call.
unsafe fn copied_identifier(identifier: PSID) -> std::io::Result<SecurityIdentifier> {
    // SAFETY: as the caller promises; it is checked valid before its length
    // is read.
    if identifier.is_null() || unsafe { IsValidSid(identifier) } == 0 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    // SAFETY: a valid identifier, as just checked.
    let length = usize::try_from(unsafe { GetLengthSid(identifier) })
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
    if length > SecurityIdentifier::MAXIMUM_BYTES {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    // SAFETY: `length` bytes of a valid identifier, at most the largest one,
    // which the caller keeps alive for the call.
    let bytes = unsafe { std::slice::from_raw_parts(identifier.cast::<u8>(), length) };
    SecurityIdentifier::from_bytes(bytes).map_err(std::io::Error::other)
}

/// This process's user, from its own token.
///
/// # Errors
///
/// When the token or its user cannot be read.
pub fn current_process_user() -> std::io::Result<SecurityIdentifier> {
    // SAFETY: returns the pseudo handle of this process, which needs no
    // closing and is always valid.
    let this_process = unsafe { GetCurrentProcess() };
    token_user(&process_token(this_process)?)
}

/// Another process's user, from its token, opened for limited query only.
///
/// # Errors
///
/// When the process cannot be opened, as when it has ended, or its token or
/// user cannot be read.
pub fn process_user(process_id: u32) -> std::io::Result<SecurityIdentifier> {
    // SAFETY: documented access and flags; a null result is a failure, read
    // by `owned_handle`.
    let opened_process =
        owned_handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) })?;
    token_user(&process_token(opened_process.as_raw_handle())?)
}

/// The Remote Desktop Services session this process runs in.
///
/// # Errors
///
/// When the session cannot be read.
pub fn current_session_id() -> std::io::Result<u32> {
    let mut session_id = 0_u32;
    // SAFETY: `session_id` is a valid place for the result.
    if unsafe { ProcessIdToSessionId(std::process::id(), &raw mut session_id) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(session_id)
}

/// The process id of the server end of a connected pipe client.
///
/// # Errors
///
/// When the pipe's server process cannot be read.
pub fn server_process_id(pipe: &impl AsRawHandle) -> std::io::Result<u32> {
    let mut process_id = 0_u32;
    // SAFETY: `pipe` is an open pipe handle for the borrow's length, and
    // `process_id` a valid place for the result.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &raw mut process_id) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(process_id)
}

/// The owner of the pipe itself, which only its creator could set, and only
/// to an identity of its own. Unlike the server's process id it cannot come
/// to mean another process once the server has ended.
///
/// # Errors
///
/// When the pipe's owner cannot be read.
pub fn pipe_owner(pipe: &impl AsRawHandle) -> std::io::Result<SecurityIdentifier> {
    let mut owner: PSID = std::ptr::null_mut();
    let mut descriptor: *mut c_void = std::ptr::null_mut();
    // SAFETY: `pipe` is an open pipe handle for the borrow's length, `owner`
    // and `descriptor` are valid places for the results, and nothing else is
    // asked for.
    let status = unsafe {
        GetSecurityInfo(
            pipe.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &raw mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut descriptor,
        )
    };
    if status != 0 {
        return Err(std::io::Error::from_raw_os_error(status.cast_signed()));
    }
    // SAFETY: Windows allocated the descriptor with `LocalAlloc` for the
    // caller to free.
    let _descriptor = unsafe { LocalMemory::from_local_alloc(descriptor) };
    // SAFETY: the owner points into the descriptor, alive until the end of
    // this function.
    unsafe { copied_identifier(owner) }
}

/// Opens the pipe at the identification level, so whatever process holds
/// the instance reached can learn who the client is but never act as it,
/// then checks the pipe is owned by the client's own user, and that process
/// runs as it, before anything is written (TRANSPORT.md, section 1, Windows,
/// steps 2 and 3).
pub(crate) fn connect_checked(pipe_name: &str) -> Result<NamedPipeClient, ConnectError> {
    let client = ClientOptions::new()
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(pipe_name)
        .map_err(ConnectError::Io)?;
    let server_user = server_process_id(&client).and_then(process_user);
    for found in [pipe_owner(&client), server_user] {
        check_server_user(current_process_user(), found)
            .map_err(ConnectError::ServerUserMismatch)?;
    }
    Ok(client)
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;

    use super::{LocalMemory, current_process_user, process_user};
    use crate::named_pipe::SecurityIdentifier;

    /// Windows' own string form of an identifier.
    fn windows_string_form(identifier: &SecurityIdentifier) -> String {
        let mut bytes = identifier.as_bytes().to_vec();
        let mut written: *mut u16 = std::ptr::null_mut();
        // SAFETY: `bytes` holds a well formed identifier for the call, and
        // `written` is a valid place for the string Windows allocates.
        let converted =
            unsafe { ConvertSidToStringSidW(bytes.as_mut_ptr().cast(), &raw mut written) };
        assert_ne!(converted, 0, "{}", std::io::Error::last_os_error());
        // SAFETY: Windows allocated the string with `LocalAlloc` for the
        // caller to free.
        let owned = unsafe { LocalMemory::from_local_alloc(written.cast()) };
        let mut units = Vec::new();
        // SAFETY: a null terminated string Windows wrote, read up to its
        // terminator while `owned` keeps it alive.
        unsafe {
            let mut next = owned.as_ptr().cast::<u16>();
            while *next != 0 {
                units.push(*next);
                next = next.add(1);
            }
        }
        String::from_utf16(&units).expect("Windows writes valid UTF-16")
    }

    #[test]
    fn the_portable_string_form_is_the_one_windows_writes() {
        let own = current_process_user().expect("this process's user");
        assert_eq!(own.to_string(), windows_string_form(&own));
        for bytes in [
            // S-1-0x123456789ABC-1: an authority with its high bytes set.
            vec![1, 1, 0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 1, 0, 0, 0],
            // S-1-4294967295: the largest decimal authority.
            vec![1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF],
            // S-1-5-18, the local system.
            vec![1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0],
        ] {
            let identifier = SecurityIdentifier::from_bytes(&bytes).expect("well formed");
            assert_eq!(identifier.to_string(), windows_string_form(&identifier));
        }
    }

    #[test]
    fn this_processs_user_read_by_its_id_is_its_own() {
        assert_eq!(
            process_user(std::process::id()).expect("this process"),
            current_process_user().expect("this process's user")
        );
    }
}

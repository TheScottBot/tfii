//! The Win32 layer of the daemon's named pipe, built on Windows only. It
//! holds every `unsafe` block in this crate, each with the reason it is
//! sound, and decides nothing: what a client or a held name means is decided
//! in [`crate::transport`], which is tested on every platform. Reading a
//! process's token user is shared with the client library rather than
//! repeated here.
//!
//! Every function called is documented Win32 (TRANSPORT.md, sections 1 and
//! 2, Windows; Plan record): the security descriptor from its definition
//! language and the pipe client's process id from `advapi32` and `kernel32`,
//! and the pipe instances through the runtime's named pipe server, which
//! passes the security attributes to `CreateNamedPipeW`.
#![allow(unsafe_code)]

use std::os::windows::io::AsRawHandle;

use tfii_client::named_pipe::{SecurityIdentifier, security_descriptor_for};
use tfii_client::win32::{LocalMemory, wide_null_terminated};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::System::Pipes::GetNamedPipeClientProcessId;

/// The pipe's security descriptor, `O:<user SID>D:P(A;;GA;;;<user SID>)`, made
/// once and given to every instance.
pub struct PipeSecurity {
    descriptor: LocalMemory,
}

impl PipeSecurity {
    /// The descriptor that admits only `user`, protected so nothing is
    /// inherited.
    ///
    /// # Errors
    ///
    /// When Windows refuses the descriptor's definition.
    pub fn for_user(user: &SecurityIdentifier) -> std::io::Result<Self> {
        let definition = wide_null_terminated(&security_descriptor_for(user));
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `definition` is null terminated, `descriptor` is a valid
        // place for the pointer Windows allocates, and the size is not asked
        // for.
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                definition.as_ptr(),
                SDDL_REVISION_1,
                &raw mut descriptor,
                std::ptr::null_mut(),
            )
        };
        if converted == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self {
            // SAFETY: Windows allocated the descriptor with `LocalAlloc` for
            // the caller to free, and nothing else frees it.
            descriptor: unsafe { LocalMemory::from_local_alloc(descriptor) },
        })
    }
}

/// Whether an instance is the pipe's first, which must find the name free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstInstance {
    Yes,
    No,
}

/// Creates one instance of the pipe, under `security`, refusing remote
/// clients, with `FILE_FLAG_FIRST_PIPE_INSTANCE` for the first.
///
/// # Errors
///
/// As `CreateNamedPipeW`: for the first instance, `ERROR_ACCESS_DENIED`
/// when the name is already held.
pub fn create_instance(
    pipe_name: &str,
    security: &PipeSecurity,
    first: FirstInstance,
) -> std::io::Result<NamedPipeServer> {
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).unwrap_or(u32::MAX),
        lpSecurityDescriptor: security.descriptor.as_ptr(),
        bInheritHandle: 0,
    };
    // SAFETY: `attributes` is a valid `SECURITY_ATTRIBUTES` whose descriptor
    // `security` keeps alive for the call; Windows copies it into the pipe.
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first == FirstInstance::Yes)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(pipe_name, (&raw mut attributes).cast())
    }
}

/// The process id of the client connected to an instance.
///
/// # Errors
///
/// When it cannot be read, as when the client has already gone.
pub fn client_process_id(server: &NamedPipeServer) -> std::io::Result<u32> {
    let mut process_id = 0_u32;
    // SAFETY: `server` is an open pipe instance for the borrow's length, and
    // `process_id` a valid place for the result.
    if unsafe { GetNamedPipeClientProcessId(server.as_raw_handle(), &raw mut process_id) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(process_id)
}

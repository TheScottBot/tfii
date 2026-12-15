//! A process's executable, its `FileDescription`, and its elevation, each
//! read through documented calls with the least access that reads them:
//! `PROCESS_QUERY_LIMITED_INFORMATION`, which a process without elevation is
//! granted even for most elevated processes, and `TOKEN_QUERY`.

use std::ffi::c_void;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, GetLastError, HANDLE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};

use crate::window_system::{DescribeFailure, Elevation, ProcessDescription, ProcessIdentifier};

/// The longest path `QueryFullProcessImageNameW` can return, in UTF-16 units.
const IMAGE_PATH_UNITS: usize = 32_768;

/// The language and code page tried when an executable lists none, or none
/// that has a `FileDescription`: United States English in Unicode, then in
/// the Windows Latin code page, the two Microsoft's own executables use.
const FALLBACK_TRANSLATIONS: [(u16, u16); 2] = [(0x0409, 0x04B0), (0x0409, 0x04E4)];

/// A handle closed when dropped.
struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this module, is closed once, here.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn open_process(process_id: ProcessIdentifier) -> Result<OwnedHandle, DescribeFailure> {
    // SAFETY: documented access and flags; a null result is a failure.
    let opened = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if opened.is_null() {
        // SAFETY: reads this thread's last error, set by the call above.
        let error = unsafe { GetLastError() };
        return Err(if error == ERROR_INVALID_PARAMETER {
            DescribeFailure::Gone
        } else {
            DescribeFailure::Unreadable
        });
    }
    Ok(OwnedHandle(opened))
}

/// The executable's full path, as UTF-16 with a terminating null.
fn image_path(opened: &OwnedHandle) -> Option<Vec<u16>> {
    let mut units = vec![0_u16; IMAGE_PATH_UNITS];
    let mut length = u32::try_from(units.len()).unwrap_or_default();
    // SAFETY: the buffer holds `length` units, which the call is told, and
    // it writes back how many it used, not counting the null it adds.
    let read = unsafe {
        QueryFullProcessImageNameW(
            opened.0,
            PROCESS_NAME_WIN32,
            units.as_mut_ptr(),
            &raw mut length,
        )
    };
    if read == 0 {
        return None;
    }
    units.truncate(
        usize::try_from(length)
            .unwrap_or_default()
            .min(IMAGE_PATH_UNITS - 1),
    );
    units.push(0);
    Some(units)
}

pub fn describe(process_id: ProcessIdentifier) -> Result<ProcessDescription, DescribeFailure> {
    let opened = open_process(process_id)?;
    let path = image_path(&opened).ok_or(DescribeFailure::Unreadable)?;
    let path_text = String::from_utf16_lossy(&path[..path.len() - 1]);
    let executable_name = Path::new(&path_text)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or(DescribeFailure::Unreadable)?;
    Ok(ProcessDescription {
        executable_name,
        file_description: file_description(&path),
    })
}

/// The `FileDescription` in an executable's version resource, through
/// `GetFileVersionInfoW` and `VerQueryValueW` as Microsoft's documentation of
/// `VerQueryValueW` reads one: the first translation listed, then the
/// fallbacks.
fn file_description(path: &[u16]) -> Option<String> {
    // SAFETY: `path` is null terminated; no handle is asked for.
    let size = unsafe { GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    let mut block = vec![0_u8; usize::try_from(size).ok()?];
    // SAFETY: `block` holds `size` bytes, the length passed.
    let read = unsafe { GetFileVersionInfoW(path.as_ptr(), 0, size, block.as_mut_ptr().cast()) };
    if read == 0 {
        return None;
    }
    let listed = query(&block, "\\VarFileInfo\\Translation", LengthIn::Bytes).and_then(|units| {
        let pair = units.get(..2)?;
        Some((pair[0], pair[1]))
    });
    listed
        .into_iter()
        .chain(FALLBACK_TRANSLATIONS)
        .find_map(|(language, code_page)| {
            let units = query(
                &block,
                &format!("\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription"),
                LengthIn::Units,
            )?;
            let end = units
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(units.len());
            Some(String::from_utf16_lossy(&units[..end]))
        })
}

/// What `VerQueryValueW`'s length counts: bytes for the translation table,
/// UTF-16 units for a string.
#[derive(Clone, Copy)]
enum LengthIn {
    Bytes,
    Units,
}

/// The value at `name` in a version resource, as UTF-16 units, copied out
/// only when it lies wholly inside the block.
fn query(block: &[u8], name: &str, length_in: LengthIn) -> Option<Vec<u16>> {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let mut value: *mut c_void = std::ptr::null_mut();
    let mut length: u32 = 0;
    // SAFETY: `block` is a version resource `GetFileVersionInfoW` filled,
    // `name` is null terminated, and the out parameters are valid places.
    let found = unsafe {
        VerQueryValueW(
            block.as_ptr().cast(),
            name.as_ptr(),
            &raw mut value,
            &raw mut length,
        )
    };
    if found == 0 || value.is_null() {
        return None;
    }
    let length = usize::try_from(length).ok()?;
    let bytes = match length_in {
        LengthIn::Bytes => length,
        LengthIn::Units => length.checked_mul(2)?,
    };
    let start = value.addr().checked_sub(block.as_ptr().addr())?;
    if start.checked_add(bytes)? > block.len() || start % 2 != 0 {
        return None;
    }
    let inside = &block[start..start + bytes];
    Some(
        inside
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_ne_bytes(*pair))
            .collect(),
    )
}

pub fn elevation(process_id: ProcessIdentifier) -> Elevation {
    let Ok(opened) = open_process(process_id) else {
        return Elevation::Unknown;
    };
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `token` is a valid place for the handle, closed below.
    if unsafe { OpenProcessToken(opened.0, TOKEN_QUERY, &raw mut token) } == 0 {
        return Elevation::Unknown;
    }
    let token = OwnedHandle(token);
    let mut elevated = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut written: u32 = 0;
    // SAFETY: `elevated` is a `TOKEN_ELEVATION`, the class asked for, and
    // its size is the length passed.
    let read = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            (&raw mut elevated).cast::<c_void>(),
            u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or_default(),
            &raw mut written,
        )
    };
    match (read, elevated.TokenIsElevated) {
        (0, _) => Elevation::Unknown,
        (_, 0) => Elevation::NotElevated,
        _ => Elevation::Elevated,
    }
}

//! The calls no safe interface offers. Each gives plain values, and nothing
//! outside this file is unsafe.
#![allow(unsafe_code)]

use std::ffi::{c_int, c_void};
use std::mem::MaybeUninit;

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, TCFType};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::string::{CFString, CFStringRef};
use security_framework::certificate::SecCertificate;
use security_framework::os::macos::code_signing::SecCode;

use crate::{CertificateHash, OwnSignatureUnreadable};

/// `kSecCSSigningInformation`: the certificates are wanted too.
const WITH_SIGNING_INFORMATION: u32 = 1 << 1;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecCodeInfoCertificates: CFStringRef;

    fn SecCodeCopySigningInformation(
        code: *const c_void,
        flags: u32,
        information: *mut CFDictionaryRef,
    ) -> i32;
}

unsafe extern "C" {
    fn CC_SHA1(bytes: *const c_void, length: u32, digest: *mut u8) -> *mut u8;

    /// The kernel's record of a process's signature, as Security.framework
    /// itself reads it.
    fn csops(process_id: c_int, operation: u32, answer: *mut c_void, length: usize) -> c_int;
}

/// The certificate `code` was signed with, `None` when it was signed ad hoc
/// or not at all.
pub(super) fn signing_certificate(
    code: &SecCode,
) -> Result<Option<CertificateHash>, OwnSignatureUnreadable> {
    let mut information: CFDictionaryRef = std::ptr::null();
    // SAFETY: the documentation allows a running code where a static one is
    // taken; `code` is alive for the call, and `information` is a valid
    // place for the one pointer written.
    let status = unsafe {
        SecCodeCopySigningInformation(
            code.as_CFTypeRef(),
            WITH_SIGNING_INFORMATION,
            &raw mut information,
        )
    };
    if status != 0 || information.is_null() {
        return Err(OwnSignatureUnreadable);
    }
    // SAFETY: a successful call gives a dictionary this owns, whose keys are
    // strings and whose values are Core Foundation objects.
    let information: CFDictionary<CFString, CFType> =
        unsafe { CFDictionary::wrap_under_create_rule(information) };
    // SAFETY: a constant string of the framework, alive as long as the
    // process.
    let certificates_key = unsafe { CFString::wrap_under_get_rule(kSecCodeInfoCertificates) };
    let Some(certificates) = information.find(&certificates_key) else {
        return Ok(None);
    };
    if !certificates.instance_of::<CFArray>() {
        return Err(OwnSignatureUnreadable);
    }
    // SAFETY: just seen to be an array, and the framework documents its
    // elements as certificates; the dictionary keeps it alive for the call,
    // and wrapping it holds it.
    let certificates: CFArray<SecCertificate> =
        unsafe { CFArray::wrap_under_get_rule(certificates.as_CFTypeRef() as CFArrayRef) };
    // The signing certificate is first, before those that vouch for it.
    let Some(leaf) = certificates.get(0) else {
        return Ok(None);
    };
    sha1_of(&leaf.to_der())
        .map(|hash| Some(CertificateHash(hash)))
        .ok_or(OwnSignatureUnreadable)
}

fn sha1_of(bytes: &[u8]) -> Option<[u8; 20]> {
    let length = u32::try_from(bytes.len()).ok()?;
    let mut digest = [0; 20];
    // SAFETY: `bytes` is valid for `length` bytes, and SHA-1 writes exactly
    // 20 bytes.
    unsafe { CC_SHA1(bytes.as_ptr().cast(), length, digest.as_mut_ptr()) };
    Some(digest)
}

/// `PROC_PIDUNIQIDENTIFIERINFO`.
const PROCESS_NUMBERS: c_int = 17;

/// `struct proc_uniqidentifierinfo`, which the kernel's source marks as an
/// interface that is kept.
#[repr(C)]
struct ProcessNumbers {
    executable_uuid: [u8; 16],
    process_number: u64,
    parent_number: u64,
    program_version: i32,
    starter_program_version: i32,
    reserved: [u64; 2],
}

/// The numbers the kernel gives the programs processes run, a new one at each
/// start and each `exec`.
pub(super) struct ProgramNumbers {
    pub(super) own: i32,
    /// The parent's when it started this process. It does not change.
    pub(super) starter: i32,
}

pub(super) fn program_numbers(process_id: u32) -> Option<ProgramNumbers> {
    let process_id = c_int::try_from(process_id).ok()?;
    let length = c_int::try_from(size_of::<ProcessNumbers>()).ok()?;
    let mut numbers = MaybeUninit::<ProcessNumbers>::uninit();
    // SAFETY: `numbers` is valid for writes of `length` bytes.
    let written = unsafe {
        libc::proc_pidinfo(
            process_id,
            PROCESS_NUMBERS,
            0,
            numbers.as_mut_ptr().cast(),
            length,
        )
    };
    if written != length {
        return None;
    }
    // SAFETY: the kernel wrote the whole of it, and any bytes are valid
    // integers.
    let numbers = unsafe { numbers.assume_init() };
    Some(ProgramNumbers {
        own: numbers.program_version,
        starter: numbers.starter_program_version,
    })
}

/// What the kernel keeps of a running program's signature.
pub(super) struct KernelSignature {
    /// Its code is unchanged since it was checked, and no debugger may have
    /// changed it.
    pub(super) is_intact: bool,
    /// macOS found a Developer ID certificate when it checked it.
    pub(super) is_developer_id: bool,
    pub(super) identifier: String,
    pub(super) team: String,
}

/// `CS_OPS_STATUS`, `CS_OPS_IDENTITY`, `CS_OPS_TEAMID` and
/// `CS_OPS_VALIDATION_CATEGORY`.
const STATUS: u32 = 0;
const IDENTIFIER: u32 = 11;
const TEAM: u32 = 14;
const VALIDATION_CATEGORY: u32 = 17;

/// `CS_VALID` and `CS_DEBUGGED`.
const VALID: u32 = 0x1;
const DEBUGGED: u32 = 0x1000_0000;
/// `CS_VALIDATION_CATEGORY_DEVELOPER_ID`.
const DEVELOPER_ID: u32 = 6;

pub(super) fn kernel_signature(process_id: u32) -> Option<KernelSignature> {
    let process_id = c_int::try_from(process_id).ok()?;
    let status = kernel_number(process_id, STATUS)?;
    Some(KernelSignature {
        is_intact: status & VALID != 0 && status & DEBUGGED == 0,
        is_developer_id: kernel_number(process_id, VALIDATION_CATEGORY)? == DEVELOPER_ID,
        identifier: kernel_text(process_id, IDENTIFIER)?,
        team: kernel_text(process_id, TEAM)?,
    })
}

fn kernel_answer(process_id: c_int, operation: u32, answer: &mut [u8]) -> Option<()> {
    // SAFETY: `answer` is valid for writes of its length, which is given.
    let failed = unsafe {
        csops(
            process_id,
            operation,
            answer.as_mut_ptr().cast(),
            answer.len(),
        )
    };
    (failed == 0).then_some(())
}

fn kernel_number(process_id: c_int, operation: u32) -> Option<u32> {
    let mut answer = [0; 4];
    kernel_answer(process_id, operation, &mut answer)?;
    Some(u32::from_ne_bytes(answer))
}

/// The kernel gives a text after eight bytes of header, ended by a zero byte.
/// One too long for the space is refused by the kernel.
fn kernel_text(process_id: c_int, operation: u32) -> Option<String> {
    let mut answer = [0; 512];
    kernel_answer(process_id, operation, &mut answer)?;
    let text = std::ffi::CStr::from_bytes_until_nul(answer.get(8..)?).ok()?;
    text.to_str().ok().map(str::to_owned)
}

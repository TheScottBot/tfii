//! What macOS says of a program: Security.framework's checks of a running
//! process, and the few facts the kernel holds that no safe interface gives.
//! The calls themselves are in [`calls`], this crate's only unsafe code
//! (section 3's allowlist).

mod calls;

use core_foundation::base::TCFType;
use core_foundation::data::CFData;
use security_framework::os::macos::code_signing::{
    Flags, GuestAttributes, SecCode, SecRequirement,
};

use calls::KernelSignature;

use crate::starter::ProcessFacts;
use crate::{CertificateHash, OwnSignature, OwnSignatureUnreadable, ProgramDoubt, VendorPrograms};

/// `errSecCSStaticCodeChanged`: the running program is not the one now in
/// its file.
const FILE_HOLDS_ANOTHER_PROGRAM: i32 = -67034;
/// `errSecCSNoSuchCode`: no process of that audit token.
const NO_SUCH_PROCESS: i32 = -67065;
/// Security.framework gives a kernel error as 100000 and its number.
const FILE_NOT_FOUND: i32 = 100_000 + libc::ENOENT;
const PROCESS_NOT_FOUND: i32 = 100_000 + libc::ESRCH;

/// A connected process as the kernel names it: its process id and the number
/// of the program it runs, so neither a reused id nor a process that has
/// become another program passes for it. Opaque to everything here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditToken(pub [u32; 8]);

impl AuditToken {
    fn bytes(self) -> Vec<u8> {
        self.0.iter().flat_map(|word| word.to_ne_bytes()).collect()
    }
}

/// A check never waits for the network, which macOS might otherwise ask
/// whether a certificate has been withdrawn.
const CHECK: Flags = Flags::NO_NETWORK_ACCESS;

/// How this program is signed.
///
/// # Errors
///
/// When its signature cannot be read, or its file no longer holds the
/// program that is running.
pub fn own_signature() -> Result<OwnSignature, OwnSignatureUnreadable> {
    let own_code = SecCode::for_self(Flags::NONE).map_err(|_| OwnSignatureUnreadable)?;
    let Some(certificate) = calls::signing_certificate(&own_code)? else {
        return Ok(OwnSignature::WithoutCertificate);
    };
    // The certificate was read from the file. This holds the running program
    // to it, so a file replaced meanwhile does not choose whom to trust.
    let requirement = requirement(&format!("certificate leaf = H\"{certificate}\""))
        .ok_or(OwnSignatureUnreadable)?;
    own_code
        .check_validity(CHECK, &requirement)
        .map_err(|_| OwnSignatureUnreadable)?;
    Ok(OwnSignature::Certificate(certificate))
}

/// Checks that a connected process runs the program signed as `identifier`
/// with `certificate`. It reads the program's file, so it blocks for a few
/// milliseconds.
///
/// # Errors
///
/// As [`ProgramDoubt`].
pub fn check_connected_program(
    token: AuditToken,
    identifier: &str,
    certificate: CertificateHash,
) -> Result<(), ProgramDoubt> {
    let requirement = requirement(&format!(
        "identifier \"{identifier}\" and certificate leaf = H\"{certificate}\""
    ))
    .ok_or(ProgramDoubt::AnotherProgram)?;
    let token_bytes = CFData::from_buffer(&token.bytes());
    let mut attributes = GuestAttributes::new();
    attributes.set_audit_token(token_bytes.as_concrete_TypeRef());
    SecCode::copy_guest_with_attribues(None, &attributes, Flags::NONE)
        .and_then(|code| code.check_validity(CHECK, &requirement))
        .map_err(|refusal| doubt_of(refusal.code()))
}

const fn doubt_of(status: i32) -> ProgramDoubt {
    match status {
        NO_SUCH_PROCESS | PROCESS_NOT_FOUND => ProgramDoubt::Gone,
        FILE_HOLDS_ANOTHER_PROGRAM | FILE_NOT_FOUND => ProgramDoubt::Replaced,
        _ => ProgramDoubt::AnotherProgram,
    }
}

fn requirement(text: &str) -> Option<SecRequirement> {
    text.parse().ok()
}

/// The requirement a vendor's programs meet: a Developer ID certificate that
/// Apple issued to the vendor's team, and one of the identifiers.
fn vendor_requirement(programs: &VendorPrograms<'_>) -> String {
    let identifiers: Vec<String> = programs
        .identifiers
        .iter()
        .map(|identifier| format!("identifier \"{identifier}\""))
        .collect();
    format!(
        "anchor apple generic \
         and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
         and certificate leaf[field.1.2.840.113635.100.6.1.13] exists \
         and certificate leaf[subject.OU] = \"{}\" and ({})",
        programs.team,
        identifiers.join(" or ")
    )
}

/// The processes of this Mac.
#[derive(Debug, Default, Clone, Copy)]
pub struct RunningProcesses;

impl ProcessFacts for RunningProcesses {
    fn parent_id(&self) -> u32 {
        std::os::unix::process::parent_id()
    }

    fn version_of_starter(&self) -> Option<i32> {
        calls::program_numbers(std::process::id()).map(|numbers| numbers.starter)
    }

    fn version_of(&self, process_id: u32) -> Option<i32> {
        calls::program_numbers(process_id).map(|numbers| numbers.own)
    }

    fn runs_one_of(&self, process_id: u32, programs: &VendorPrograms<'_>) -> bool {
        file_and_process_match(process_id, programs) || kernel_vouches_for(process_id, programs)
    }
}

/// Security.framework's check, which reads the program's file.
fn file_and_process_match(process_id: u32, programs: &VendorPrograms<'_>) -> bool {
    let (Ok(process_id), Some(requirement)) = (
        i32::try_from(process_id),
        requirement(&vendor_requirement(programs)),
    ) else {
        return false;
    };
    code_of(process_id).is_ok_and(|code| code.check_validity(CHECK, &requirement).is_ok())
}

fn code_of(process_id: i32) -> security_framework::base::Result<SecCode> {
    let mut attributes = GuestAttributes::new();
    attributes.set_pid(process_id);
    SecCode::copy_guest_with_attribues(None, &attributes, Flags::NONE)
}

/// What the kernel itself holds of the running program, for a browser whose
/// files an update has replaced under it: the check above then fails, though
/// the browser is as genuine as when it was started. macOS checked its
/// signature before it ran, and the kernel keeps what it found: that a
/// Developer ID certificate signed it, the team and the identifier.
fn kernel_vouches_for(process_id: u32, programs: &VendorPrograms<'_>) -> bool {
    calls::kernel_signature(process_id).is_some_and(|signature| is_one_of(&signature, programs))
}

fn is_one_of(signature: &KernelSignature, programs: &VendorPrograms<'_>) -> bool {
    signature.is_intact
        && signature.is_developer_id
        && signature.team == programs.team
        && programs
            .identifiers
            .contains(&signature.identifier.as_str())
}

#[cfg(test)]
mod tests;

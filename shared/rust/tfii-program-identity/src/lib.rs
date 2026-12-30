//! Which program a process is (section 11, WD6): the daemon asks it of a
//! provider that says hello, and the browser bridge's native host of the
//! browser that started it.
//!
//! What is asked, and what the answers mean, is here and builds on every
//! platform. The answers come from macOS alone, in [`macos`]; on Windows
//! nothing asks yet (T80).
//!
//! A program built without a certificate, as every development build and test
//! is, has nothing to compare another program with. It decides so from its
//! own signature alone ([`OwnSignature`]), never from the other's, so nothing
//! that connects can ask to be let off.

pub mod starter;

#[cfg(target_os = "macos")]
pub mod macos;

/// The SHA-1 of a signing certificate, which is how macOS's requirement
/// language names one. Nothing is made safe by the hash alone: a certificate
/// that shared it would have to be made to match this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CertificateHash(pub [u8; 20]);

impl std::fmt::Display for CertificateHash {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

/// How this very program is signed, which alone decides whether it checks
/// others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnSignature {
    /// With this certificate: others are held to it.
    Certificate(CertificateHash),
    /// Ad hoc or not at all: there is nothing to hold others to.
    WithoutCertificate,
}

/// The program's own signature could not be read, or no longer matches its
/// file. Never taken for [`OwnSignature::WithoutCertificate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnSignatureUnreadable;

/// Why a process is not taken for the program it should be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramDoubt {
    /// It has ended, or has become another program since.
    Gone,
    /// The file it was started from has been replaced or removed since, so
    /// macOS can no longer say what it is.
    Replaced,
    /// It is another program, or one signed by someone else or by no one.
    AnotherProgram,
}

/// Programs one vendor signs with its Developer ID certificate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VendorPrograms<'names> {
    /// The vendor's team identifier, which Apple gives and its certificate
    /// holds.
    pub team: &'names str,
    /// The signing identifiers, exactly. A team alone is too wide: some
    /// vendors also sign programs that run whatever they are given.
    pub identifiers: &'names [&'names str],
}

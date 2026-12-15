//! Lending the foreground before a focus on Windows (section 9, WD23).
//!
//! Windows lets a process set the foreground window only if it holds the
//! foreground, was started by the process that does, or was allowed by it.
//! The window provider is a background process, so the consumer in front
//! when the user acts (the Windows panel, or the command line the foreground
//! terminal started) lends it the right with `AllowSetForegroundWindow` just
//! before it sends `focus`, naming the provider's process alone: the process
//! id of the live session of the Thing's own provider in the `providers`
//! result (protocol 0.2). It never lends to every process (`ASFW_ANY`), nor
//! to process 0. A consumer whose lending fails, or that finds no process
//! id, still sends `focus`, and the focus result reports any refusal.
//!
//! The decision is here, portable and tested on every platform; the one
//! Win32 call is in [`win32`], built only on Windows. The command line uses
//! this crate, and the Windows panel is to use it too. On macOS there is no
//! lender, and a consumer lends nothing.

use tfii_protocol::generated::{ProviderId, ProviderSummary};

#[cfg(windows)]
pub mod win32;

/// `ASFW_ANY`: the argument that lets every process take the foreground. The
/// `ProcessId` bound reaches it, so a session could carry it; it is never
/// lent.
pub const EVERY_PROCESS: u32 = u32::MAX;

/// Process 0, the system idle process on Windows: never a provider, and
/// never lent to.
pub const IDLE_PROCESS: u32 = 0;

/// Windows did not let this process lend the foreground, most often because
/// it does not hold the foreground itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LendingRefused;

/// Something that can lend the foreground: on Windows the system itself.
pub trait ForegroundLender {
    /// Lets `process_id` set the foreground window until the next input,
    /// as `AllowSetForegroundWindow` does.
    ///
    /// # Errors
    ///
    /// When the right could not be lent.
    fn allow_set_foreground_window(&self, process_id: u32) -> Result<(), LendingRefused>;
}

/// What lending before a focus came to. Whatever it is, `focus` is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lending {
    /// The right was lent to this process.
    Lent { process_id: u32 },
    /// Lending to this process was refused.
    Refused { process_id: u32 },
    /// No process id is known for the Thing's provider, so nothing was lent.
    NoProcessKnown,
}

/// The process to lend the foreground to before focusing a Thing of
/// `provider`: the process id of that provider's live session. `None` when
/// the provider is not listed, has no live session, has more than one (the
/// listing does not say which holds the Thing, and lending to each would
/// open the foreground wider than needed), or its session carries no
/// process id, process 0, or the value meaning every process.
#[must_use]
pub fn process_to_lend(provider: &ProviderId, providers: &[ProviderSummary]) -> Option<u32> {
    let summary = providers
        .iter()
        .find(|summary| &summary.provider_id == provider)?;
    let [only_session] = summary.sessions.as_slice() else {
        return None;
    };
    let process_id = u32::try_from(only_session.process_id?.get()).ok()?;
    (process_id != EVERY_PROCESS && process_id != IDLE_PROCESS).then_some(process_id)
}

/// Lends the foreground to the process of `provider`'s live session, if one
/// is known, and says what came of it. The caller sends `focus` whatever
/// this returns.
pub fn lend_foreground(
    lender: &(impl ForegroundLender + ?Sized),
    provider: &ProviderId,
    providers: &[ProviderSummary],
) -> Lending {
    match process_to_lend(provider, providers) {
        None => Lending::NoProcessKnown,
        Some(process_id) => match lender.allow_set_foreground_window(process_id) {
            Ok(()) => Lending::Lent { process_id },
            Err(LendingRefused) => Lending::Refused { process_id },
        },
    }
}

/// The lender of a platform with no foreground lock to lend through: there
/// is never one.
#[derive(Debug)]
pub enum NoLender {}

impl ForegroundLender for NoLender {
    fn allow_set_foreground_window(&self, _process_id: u32) -> Result<(), LendingRefused> {
        match *self {}
    }
}

/// This platform's lender.
#[cfg(windows)]
pub type PlatformLender = win32::Win32Lender;

/// This platform's lender.
#[cfg(not(windows))]
pub type PlatformLender = NoLender;

/// This platform's lender: the system's on Windows, and none on macOS, where
/// a consumer lends nothing and asks the daemon nothing more before a focus.
#[must_use]
pub fn platform_lender() -> Option<PlatformLender> {
    #[cfg(windows)]
    {
        Some(win32::Win32Lender)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

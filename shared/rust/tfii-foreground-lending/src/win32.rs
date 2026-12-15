//! The one Win32 call: `AllowSetForegroundWindow`, with the process id the
//! portable decision chose. Nothing here decides which process; that is
//! `process_to_lend`, tested on every platform.
#![allow(unsafe_code)]

use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

use crate::{ForegroundLender, LendingRefused};

/// The system's own lender.
#[derive(Debug, Clone, Copy)]
pub struct Win32Lender;

impl ForegroundLender for Win32Lender {
    fn allow_set_foreground_window(&self, process_id: u32) -> Result<(), LendingRefused> {
        // SAFETY: AllowSetForegroundWindow takes the process id by value and
        // reads and writes no memory of this process; any value is defined
        // behaviour, an unknown process failing the call.
        let allowed = unsafe { AllowSetForegroundWindow(process_id) };
        if allowed == 0 {
            Err(LendingRefused)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::WindowsAndMessaging::ASFW_ANY;

    #[test]
    fn the_every_process_value_is_asfw_any() {
        assert_eq!(crate::EVERY_PROCESS, ASFW_ANY);
    }
}

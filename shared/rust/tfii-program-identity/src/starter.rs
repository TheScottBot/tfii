//! Which program started this one (section 10: only a browser starts the
//! native host).
//!
//! The parent's process id alone is not enough. A process can start this one
//! and then become a genuine browser in place (`exec`), keeping its id, while
//! the pipes it gave lead elsewhere. The kernel numbers each program a
//! process runs, and writes down in a new process the number its parent had
//! at that moment. So the parent is the one that started this process only
//! while the two are the same.

use crate::VendorPrograms;

/// What the kernel and the system's signature checks say of processes.
pub trait ProcessFacts {
    /// This process's parent now; 1 once the one that started it has ended.
    fn parent_id(&self) -> u32;
    /// The number of the program that started this process, as the kernel
    /// wrote it down then.
    fn version_of_starter(&self) -> Option<i32>;
    /// The number of the program a process runs now.
    fn version_of(&self, process_id: u32) -> Option<i32>;
    /// Whether a process runs one of these programs.
    fn runs_one_of(&self, process_id: u32, programs: &VendorPrograms<'_>) -> bool;
}

/// Why the program that started this one is not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StarterDoubt {
    /// It has ended.
    Gone,
    /// The parent is no longer the program that started this one, or the
    /// kernel would not say.
    Changed,
    /// It is none of the programs asked for.
    NotOneOfThese,
}

/// The process id of the program that started this one, when it is one of
/// `accepted` and still runs.
///
/// A process id cannot be given to another process while this one's parent
/// holds it, so finding the same parent after the check as before it shows
/// the check was of that parent.
///
/// # Errors
///
/// As [`StarterDoubt`].
pub fn check_starter(
    facts: &impl ProcessFacts,
    accepted: &[VendorPrograms<'_>],
) -> Result<u32, StarterDoubt> {
    let parent = facts.parent_id();
    if parent <= 1 {
        return Err(StarterDoubt::Gone);
    }
    let started_by = facts.version_of_starter().ok_or(StarterDoubt::Changed)?;
    let is_accepted = accepted
        .iter()
        .any(|programs| facts.runs_one_of(parent, programs));
    // Looked at after the check, so a parent that changed during it is seen.
    let version_now = facts.version_of(parent);
    if facts.parent_id() != parent {
        return Err(StarterDoubt::Gone);
    }
    if version_now != Some(started_by) {
        return Err(StarterDoubt::Changed);
    }
    if is_accepted {
        Ok(parent)
    } else {
        Err(StarterDoubt::NotOneOfThese)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::{ProcessFacts, StarterDoubt, check_starter};
    use crate::VendorPrograms;

    const BROWSERS: [VendorPrograms; 2] = [
        VendorPrograms {
            team: "FIRSTTEAM1",
            identifiers: &["example.first"],
        },
        VendorPrograms {
            team: "SECONDTEAM",
            identifiers: &["example.second"],
        },
    ];

    const PARENT: u32 = 40;
    const STARTED_BY: i32 = 700;

    /// A parent that may change while it is checked: each state is (parent,
    /// its version), the first before the check and the second after it.
    struct Scripted {
        before: (u32, Option<i32>),
        after: (u32, Option<i32>),
        version_of_starter: Option<i32>,
        team: &'static str,
        checked: RefCell<bool>,
    }

    impl Scripted {
        fn steady(team: &'static str) -> Self {
            Self {
                before: (PARENT, Some(STARTED_BY)),
                after: (PARENT, Some(STARTED_BY)),
                version_of_starter: Some(STARTED_BY),
                team,
                checked: RefCell::new(false),
            }
        }

        fn now(&self) -> (u32, Option<i32>) {
            if *self.checked.borrow() {
                self.after
            } else {
                self.before
            }
        }
    }

    impl ProcessFacts for Scripted {
        fn parent_id(&self) -> u32 {
            self.now().0
        }

        fn version_of_starter(&self) -> Option<i32> {
            self.version_of_starter
        }

        fn version_of(&self, process_id: u32) -> Option<i32> {
            assert_eq!(process_id, PARENT);
            self.now().1
        }

        fn runs_one_of(&self, process_id: u32, programs: &VendorPrograms<'_>) -> bool {
            assert_eq!(process_id, PARENT);
            *self.checked.borrow_mut() = true;
            programs.team == self.team
        }
    }

    #[test]
    fn a_parent_that_is_any_of_the_programs_is_accepted_and_named() {
        for programs in BROWSERS {
            assert_eq!(
                check_starter(&Scripted::steady(programs.team), &BROWSERS),
                Ok(PARENT)
            );
        }
    }

    #[test]
    fn a_parent_that_is_none_of_the_programs_is_refused() {
        let shell = Scripted::steady("");
        assert_eq!(
            check_starter(&shell, &BROWSERS),
            Err(StarterDoubt::NotOneOfThese)
        );
        assert_eq!(
            check_starter(&Scripted::steady(BROWSERS[0].team), &[]),
            Err(StarterDoubt::NotOneOfThese)
        );
    }

    #[test]
    fn a_parent_already_gone_is_refused_unchecked() {
        let mut facts = Scripted::steady(BROWSERS[0].team);
        facts.before = (1, Some(STARTED_BY));
        assert_eq!(check_starter(&facts, &BROWSERS), Err(StarterDoubt::Gone));
        assert!(!*facts.checked.borrow());
    }

    #[test]
    fn a_parent_that_ends_while_it_is_checked_is_refused() {
        let mut facts = Scripted::steady(BROWSERS[0].team);
        facts.after = (1, None);
        assert_eq!(check_starter(&facts, &BROWSERS), Err(StarterDoubt::Gone));
    }

    #[test]
    fn a_parent_that_became_the_browser_after_starting_this_is_refused() {
        let mut facts = Scripted::steady(BROWSERS[0].team);
        facts.version_of_starter = Some(STARTED_BY - 1);
        assert_eq!(check_starter(&facts, &BROWSERS), Err(StarterDoubt::Changed));
    }

    #[test]
    fn a_parent_that_becomes_another_program_while_it_is_checked_is_refused() {
        let mut facts = Scripted::steady(BROWSERS[0].team);
        facts.after = (PARENT, Some(STARTED_BY + 1));
        assert_eq!(check_starter(&facts, &BROWSERS), Err(StarterDoubt::Changed));
    }

    #[test]
    fn a_parent_the_kernel_says_nothing_of_is_refused() {
        let mut facts = Scripted::steady(BROWSERS[0].team);
        facts.version_of_starter = None;
        assert_eq!(check_starter(&facts, &BROWSERS), Err(StarterDoubt::Changed));
        let mut facts = Scripted::steady(BROWSERS[0].team);
        facts.after = (PARENT, None);
        assert_eq!(check_starter(&facts, &BROWSERS), Err(StarterDoubt::Changed));
    }
}

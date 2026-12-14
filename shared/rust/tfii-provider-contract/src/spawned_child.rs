//! A child process a test starts, stopped and reaped when it is dropped
//! (T21). A test that starts a process and stops it only at its end leaves
//! the process running when an assertion fails or anything panics first:
//! a daemon started that way was found hours later with no parent but
//! launchd. Holding the child in a [`SpawnedChild`] stops it on every path
//! out of the test, a panic included, because unwinding drops it.
//!
//! A child run to completion with `Command::output` or `Command::status`
//! needs none: the call returns only once the child has ended and been
//! reaped.

use std::ops::{Deref, DerefMut};
use std::process::{Child, Command, Output};

/// A started child process, killed and waited for when dropped unless it
/// was already waited for. It dereferences to the [`Child`], so a test
/// signals it, reads its pipes and waits for it as it would the child.
#[derive(Debug)]
pub struct SpawnedChild {
    /// Always set until `wait_with_output` takes it.
    child: Option<Child>,
}

impl SpawnedChild {
    /// Starts the command.
    ///
    /// # Panics
    ///
    /// When the command cannot start, which no test can recover from.
    #[must_use]
    pub fn spawn(command: &mut Command) -> Self {
        let child = command
            .spawn()
            .unwrap_or_else(|error| panic!("cannot start {command:?}: {error}"));
        Self { child: Some(child) }
    }

    /// Waits for the child to end by itself and collects what it wrote, as
    /// [`Child::wait_with_output`] does.
    ///
    /// # Errors
    ///
    /// When waiting or reading the child's pipes fails.
    ///
    /// # Panics
    ///
    /// Never: the child is held until this call, which consumes the guard.
    pub fn wait_with_output(mut self) -> std::io::Result<Output> {
        self.child
            .take()
            .expect("set until this call takes it")
            .wait_with_output()
    }
}

impl Deref for SpawnedChild {
    type Target = Child;

    fn deref(&self) -> &Child {
        self.child.as_ref().expect("set until wait_with_output")
    }
}

impl DerefMut for SpawnedChild {
    fn deref_mut(&mut self) -> &mut Child {
        self.child.as_mut().expect("set until wait_with_output")
    }
}

impl Drop for SpawnedChild {
    fn drop(&mut self) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        // Killing a child that has ended, or was waited for already, does
        // nothing; waiting reaps it, so not even a zombie is left. Both are
        // best effort, since a drop cannot fail the test.
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Whether any process, a zombie not yet reaped included, has the
/// identifier, as `kill -0` judges it. For tests that check a child they
/// started is gone.
///
/// # Panics
///
/// When `kill` cannot be run.
#[cfg(unix)]
#[must_use]
pub fn exists_with_identifier(identifier: u32) -> bool {
    Command::new("/bin/kill")
        .args(["-0", &identifier.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .expect("kill runs")
        .success()
}

/// Kills whatever has the identifier, so a test that finds a child left
/// running does not leave it running itself.
#[cfg(unix)]
pub fn kill_by_identifier(identifier: u32) {
    let _ = Command::new("/bin/kill")
        .args(["-KILL", &identifier.to_string()])
        .stderr(std::process::Stdio::null())
        .status();
}

/// Runs `body`, which records the identifier of a child it starts and then
/// panics while the child runs, and returns whether that child is still
/// there afterwards, a zombie included. A child found there is killed, so
/// the check itself leaves nothing behind when it fails.
///
/// # Panics
///
/// When `body` does not panic or records no identifier.
#[cfg(unix)]
#[must_use]
pub fn left_running_after_a_panic(body: impl FnOnce(&mut Option<u32>)) -> bool {
    let mut identifier = None;
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(&mut identifier)));
    assert!(outcome.is_err(), "the body panics");
    let identifier = identifier.expect("the child started before the panic");
    let left_running = exists_with_identifier(identifier);
    if left_running {
        kill_by_identifier(identifier);
    }
    left_running
}

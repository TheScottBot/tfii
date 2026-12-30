//! A child process a test starts, stopped and reaped when it is dropped
//! (T21). A test that starts a process and stops it only at its end leaves
//! the process running when an assertion fails or anything panics first:
//! a daemon started that way was found hours later with no parent but
//! launchd. Holding the child in a [`SpawnedChild`] stops it on every path
//! out of the test, a panic included, because unwinding drops it.
//!
//! A child run to completion with `Command::output` or `Command::status`
//! needs none: the call returns only once the child has ended and been
//! reaped. Where the child might never end, [`output_within_backstop`] ends
//! it.

use std::ops::{Deref, DerefMut};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;

use crate::waits::BACKSTOP;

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

/// Runs the command to its end and collects what it wrote, as
/// `Command::output` does, but stops it at the [`BACKSTOP`].
///
/// # Panics
///
/// When the command cannot start, or has not ended within the [`BACKSTOP`],
/// naming `awaited`. It is stopped first, with any process it started that
/// is still in its group; on Windows, it alone.
#[must_use]
pub fn output_within_backstop(awaited: &str, command: &mut Command) -> Output {
    let child = SpawnedChild::spawn(
        in_a_group_of_its_own(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    let identifier = child.id();
    let (send_output, output) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send_output.send(child.wait_with_output());
    });
    match output.recv_timeout(BACKSTOP) {
        Ok(output) => output.expect("the child is waited for and its pipes read"),
        Err(why) => {
            // Not reaped yet, so the identifier is still its own.
            kill_group(identifier);
            panic!("waiting for {awaited}: {why}");
        }
    }
}

fn in_a_group_of_its_own(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    command
}

/// Kills a child started [`in_a_group_of_its_own`] and what it started.
fn kill_group(leader: u32) {
    #[cfg(unix)]
    let mut kill = Command::new("/bin/kill");
    #[cfg(unix)]
    kill.args(["-KILL", &format!("-{leader}")]);
    #[cfg(not(unix))]
    let mut kill = Command::new("taskkill");
    #[cfg(not(unix))]
    kill.args(["/F", "/PID", &leader.to_string()]);
    let _ = kill.stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Kills every child of this program, for a program about to end without
/// dropping what holds them. Asked by parent, so no other process that has
/// since been given a child's identifier can be hit.
#[cfg(unix)]
pub(crate) fn stop_every_child() {
    let _ = Command::new("/usr/bin/pkill")
        .args(["-KILL", "-P", &std::process::id().to_string()])
        .status();
}

/// Ends this program at once, whatever its threads are doing. macOS files a
/// crash report of a program that aborts, and none of one that is killed.
/// Returns only when the signal could not be sent.
#[cfg(unix)]
pub(crate) fn kill_this_program() {
    let sent = Command::new("/bin/kill")
        .args(["-KILL", &std::process::id().to_string()])
        .status();
    // `kill` can end before its signal has ended this program, so what
    // follows the call would run. Nothing can hold the signal back.
    while sent.as_ref().is_ok_and(std::process::ExitStatus::success) {
        std::thread::park();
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

#[cfg(all(test, unix))]
mod tests {
    use std::io::Read;

    use super::*;

    /// The shell and the program it starts both hold the pipe, so it ends
    /// only once both have been stopped.
    #[test]
    fn a_child_is_killed_with_what_it_started() {
        let mut shell = SpawnedChild::spawn(
            in_a_group_of_its_own(&mut Command::new("/bin/sh"))
                .args(["-c", "/bin/sleep 3600 & echo started; wait"])
                .stdout(Stdio::piped()),
        );
        let mut written = shell.stdout.take().expect("piped");
        written.read_exact(&mut [0; 8]).expect("it starts another");
        kill_group(shell.id());
        let (ended, end) = mpsc::channel();
        std::thread::spawn(move || ended.send(written.read_to_end(&mut Vec::new())));
        crate::waits::receive_within_backstop("both to be stopped", &end).expect("the end");
    }
}

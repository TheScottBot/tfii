//! A child held in a `SpawnedChild` is stopped and reaped however its test
//! ends, a panic included (T21).
#![cfg(unix)]

use std::process::{Command, Stdio};

use tfii_provider_contract::spawned_child::{
    SpawnedChild, exists_with_identifier, left_running_after_a_panic,
};

#[test]
fn a_child_held_when_its_test_panics_is_stopped_and_reaped() {
    let left_running = left_running_after_a_panic(|identifier| {
        let child = SpawnedChild::spawn(Command::new("/bin/sleep").arg("60"));
        *identifier = Some(child.id());
        panic!("an assertion fails while the child runs");
    });
    assert!(!left_running, "the child outlived the panic");
}

#[test]
fn a_child_whose_pipe_was_taken_is_stopped_and_reaped_on_a_panic() {
    let left_running = left_running_after_a_panic(|identifier| {
        let mut child =
            SpawnedChild::spawn(Command::new("/bin/sleep").arg("60").stdout(Stdio::piped()));
        *identifier = Some(child.id());
        let _output = child.stdout.take().expect("piped");
        panic!("an assertion fails while the child runs");
    });
    assert!(!left_running, "the child outlived the panic");
}

#[test]
fn a_child_that_ended_by_itself_is_dropped_quietly() {
    let mut child = SpawnedChild::spawn(&mut Command::new("/usr/bin/true"));
    let identifier = child.id();
    assert!(child.wait().expect("ends").success());
    drop(child);
    assert!(!exists_with_identifier(identifier));
}

#[test]
fn waiting_for_the_output_collects_what_the_child_wrote() {
    let output = SpawnedChild::spawn(
        Command::new("/bin/echo")
            .arg("written")
            .stdout(Stdio::piped()),
    )
    .wait_with_output()
    .expect("ends");
    assert!(output.status.success());
    assert_eq!(output.stdout, b"written\n");
}

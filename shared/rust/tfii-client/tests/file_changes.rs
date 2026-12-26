//! What ends a watch on a file (T48): every way a file at a path comes to
//! hold something else, whatever program made the change and however it
//! saves. Each change is made once the watch stands, so only the watch can
//! end the wait.
#![cfg(target_os = "macos")]

use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use tfii_client::directory_watch::next_file_change;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::within_backstop;

/// Watches the file at `path`, then makes `change`, which must be told.
async fn assert_told(path: &Path, what: &str, change: impl FnOnce()) {
    within_backstop(&format!("a change to be told: {what}"), async {
        let changed = next_file_change(path);
        change();
        changed.await;
    })
    .await;
}

/// Saves as many editors do: under another name, then renamed over the file.
fn replace(path: &Path, contents: &str) {
    let other = path.with_extension("saving");
    fs::write(&other, contents).expect("written");
    fs::rename(&other, path).expect("renamed");
}

/// Writes over the first bytes of a file, whose length stays the same.
fn write_in_place(path: &Path, contents: &str) {
    let mut file = fs::File::options()
        .write(true)
        .open(path)
        .expect("the file is there");
    file.write_all(contents.as_bytes()).expect("written");
}

#[tokio::test]
async fn an_edit_in_place_is_told_each_time() {
    let scratch = ScratchDirectory::new();
    let file = scratch.path().join("file");
    fs::write(&file, "one").expect("written");
    assert_told(&file, "the same length", || write_in_place(&file, "two")).await;
    assert_told(&file, "another length", || {
        fs::write(&file, "three").expect("written");
    })
    .await;
}

#[tokio::test]
async fn a_file_replaced_by_a_rename_is_told_and_so_is_an_edit_of_the_new_one() {
    let scratch = ScratchDirectory::new();
    let file = scratch.path().join("file");
    fs::write(&file, "one").expect("written");
    assert_told(&file, "a rename over it", || replace(&file, "two")).await;
    assert_told(&file, "an edit", || write_in_place(&file, "six")).await;
}

#[tokio::test]
async fn a_file_removed_and_made_again_is_told_both_times() {
    let scratch = ScratchDirectory::new();
    let file = scratch.path().join("file");
    fs::write(&file, "one").expect("written");
    assert_told(&file, "removed", || {
        fs::remove_file(&file).expect("removed");
    })
    .await;
    assert_told(&file, "made", || {
        fs::write(&file, "two").expect("written");
    })
    .await;
}

#[tokio::test]
async fn folders_made_one_by_one_are_followed_to_the_file() {
    let scratch = ScratchDirectory::new();
    let first = scratch.path().join("one");
    let second = first.join("two");
    let file = second.join("file");
    assert_told(&file, "the first folder", || {
        fs::create_dir(&first).expect("made");
    })
    .await;
    assert_told(&file, "the second folder", || {
        fs::create_dir(&second).expect("made");
    })
    .await;
    assert_told(&file, "the file", || {
        fs::write(&file, "one").expect("written");
    })
    .await;
}

/// The file is kept elsewhere, two links away, the second link relative.
#[tokio::test]
async fn a_change_behind_links_is_told_and_so_is_a_link_pointed_elsewhere() {
    let scratch = ScratchDirectory::new();
    let kept = scratch.path().join("kept");
    let between = scratch.path().join("between");
    let folder = scratch.path().join("folder");
    for made in [&kept, &between, &folder] {
        fs::create_dir(made).expect("made");
    }
    let target = kept.join("target");
    let link = folder.join("file");
    symlink("../kept/target", between.join("second")).expect("linked");
    symlink(between.join("second"), &link).expect("linked");
    assert_told(&link, "the missing target made", || {
        fs::write(&target, "one").expect("written");
    })
    .await;
    assert_told(&link, "the target edited", || {
        write_in_place(&target, "two");
    })
    .await;
    assert_told(&link, "the target replaced", || replace(&target, "three")).await;
    assert_told(&link, "the second link pointed elsewhere", || {
        fs::remove_file(between.join("second")).expect("removed");
    })
    .await;
    assert_told(&link, "the first link replaced by a file", || {
        replace(&link, "four");
    })
    .await;
}

#[tokio::test]
async fn permissions_changed_are_told() {
    let scratch = ScratchDirectory::new();
    let file = scratch.path().join("file");
    fs::write(&file, "one").expect("written");
    assert_told(&file, "unreadable", || {
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).expect("set");
    })
    .await;
}

/// A folder that may be entered but not listed cannot be watched. The link to
/// it and the file in it still can.
#[tokio::test]
async fn a_linked_folder_that_may_not_be_listed_leaves_the_rest_watched() {
    let scratch = ScratchDirectory::new();
    let folder = scratch.path().join("folder");
    let kept = scratch.path().join("kept");
    fs::create_dir(&folder).expect("made");
    fs::create_dir(&kept).expect("made");
    let target = kept.join("target");
    let link = folder.join("file");
    fs::write(&target, "one").expect("written");
    symlink(&target, &link).expect("linked");
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o300)).expect("set");
    assert_told(&link, "the target edited", || {
        write_in_place(&target, "two");
    })
    .await;
    assert_told(&link, "the link replaced", || replace(&link, "three")).await;
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o700)).expect("set");
}

/// The caller reads the file after each change, so reading must not look
/// like one, or it would never rest. The other file's change is made after
/// the read and told through the same runtime, so by then a read that was
/// told would have been.
#[tokio::test]
async fn reading_the_file_is_not_told() {
    let scratch = ScratchDirectory::new();
    let read = scratch.path().join("folder/read");
    let other = scratch.path().join("other");
    fs::create_dir(scratch.path().join("folder")).expect("made");
    fs::write(&read, "one").expect("written");
    fs::write(&other, "one").expect("written");
    let read_changed = next_file_change(&read);
    let other_changed = next_file_change(&other);
    assert_eq!(fs::read_to_string(&read).expect("read"), "one");
    write_in_place(&other, "two");
    within_backstop("the other file's change", async {
        tokio::select! {
            biased;
            () = read_changed => panic!("reading the file was told as a change"),
            () = other_changed => {}
        }
    })
    .await;
}

/// Opening one for reading waits for a writer, unless told not to.
#[tokio::test]
async fn a_pipe_at_the_path_does_not_hold_the_watch_up() {
    let scratch = ScratchDirectory::new();
    let file = scratch.path().join("file");
    let made = std::process::Command::new("/usr/bin/mkfifo")
        .arg(&file)
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    assert_told(&file, "a file in place of the pipe", || {
        replace(&file, "one");
    })
    .await;
}

//! A watch on a file closes every descriptor it opened, whether it ended or
//! was dropped. The only test in its file, so nothing else in the process
//! opens or closes one meanwhile.
#![cfg(target_os = "macos")]

use std::fs::Permissions;
use std::os::unix::fs::{PermissionsExt, symlink};

use tfii_client::directory_watch::next_file_change;
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::within_backstop;

fn open_descriptors() -> usize {
    std::fs::read_dir("/dev/fd").expect("listed").count()
}

#[tokio::test]
async fn a_file_watch_that_ends_or_is_dropped_leaves_no_descriptor_open() {
    let scratch = ScratchDirectory::new();
    let target = scratch.path().join("target");
    let link = scratch.path().join("link");
    let missing = scratch.path().join("no/such/file");
    std::fs::write(&target, "one").expect("written");
    symlink(&target, &link).expect("linked");
    // A link into a folder that may be entered but not listed, so one of the
    // directories on the way cannot be watched.
    let unlisted = scratch.path().join("unlisted");
    let link_into_it = scratch.path().join("link into it");
    std::fs::create_dir(&unlisted).expect("made");
    std::fs::write(unlisted.join("target"), "one").expect("written");
    symlink(unlisted.join("target"), &link_into_it).expect("linked");
    std::fs::set_permissions(&unlisted, Permissions::from_mode(0o300)).expect("set");
    // The first wait starts the backstop's own machinery.
    within_backstop("nothing", async {}).await;
    let before = open_descriptors();
    for round in 0..20 {
        for path in [&target, &link, &missing, &link_into_it] {
            let watching = next_file_change(path);
            assert!(open_descriptors() > before, "nothing was watching");
            drop(watching);
            assert_eq!(open_descriptors(), before, "dropped, round {round}");
        }
        let changed = next_file_change(&link);
        std::fs::write(&target, format!("round {round}")).expect("written");
        within_backstop("the change", changed).await;
        assert_eq!(open_descriptors(), before, "ended, round {round}");
    }
    std::fs::set_permissions(&unlisted, Permissions::from_mode(0o700)).expect("set");
}

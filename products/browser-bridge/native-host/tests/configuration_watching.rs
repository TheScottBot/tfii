//! The configuration file watched on the disk (T48): each way it changes
//! reaches the settings. On macOS no slow look falls due within a test's
//! backstop, so only what the disk tells can bring one; elsewhere the slow
//! look is what finds a change.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};
use tfii_browser_native_host::bridge_settings::BridgeSettings;
use tfii_browser_native_host::configuration_watch::{
    ConfigurationWatch, LOOK_TIMES, LookTimes, keep_watching,
};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::waits::within_backstop;
use tokio::sync::watch;

const TIMES: LookTimes = if cfg!(target_os = "macos") {
    LookTimes {
        least_between: Duration::from_millis(10),
        slow_look: Duration::from_secs(3600),
        ..LOOK_TIMES
    }
} else {
    LOOK_TIMES
};

fn file_with(rules: &[&str]) -> String {
    json!({"format_version": 1, "browser": {"excluded_url_hosts": rules}}).to_string()
}

/// A watch that runs, and what it sent and logged.
struct Watching {
    settings: watch::Receiver<BridgeSettings>,
    lines: mpsc::Receiver<Value>,
    running: tokio::task::JoinHandle<()>,
}

impl Watching {
    /// Watches the file at `path`, once its first look has been taken.
    async fn start(path: PathBuf) -> Self {
        Self::start_and_at_the_first_line(path, || {}).await
    }

    /// As [`Watching::start`], calling `then` as the first look is logged:
    /// after the look, and before the wait for the next.
    async fn start_and_at_the_first_line(
        path: PathBuf,
        then: impl FnOnce() + Send + 'static,
    ) -> Self {
        let (sender, settings) = watch::channel(BridgeSettings::none_yet());
        let (send_line, lines) = mpsc::channel();
        let mut then = Some(then);
        let running = tokio::spawn(async move {
            let configuration = ConfigurationWatch::new(path);
            keep_watching(configuration, sender, &TIMES, |line| {
                let line = serde_json::from_str(line).expect("one JSON object");
                let _ = send_line.send(line);
                if let Some(then) = then.take() {
                    then();
                }
            })
            .await;
        });
        let mut watching = Self {
            settings,
            lines,
            running,
        };
        watching.changed("the first look").await;
        watching
    }

    async fn changed(&mut self, awaited: &str) {
        within_backstop(awaited, self.settings.changed())
            .await
            .expect("the watch goes on");
    }

    /// Waits for the settings to hold these rules.
    async fn reaches(&mut self, awaited: &str, rules: &[&str]) {
        within_backstop(
            awaited,
            self.settings.wait_for(|settings| {
                settings
                    .browser
                    .as_ref()
                    .is_some_and(|browser| browser.excluded_url_hosts == rules)
            }),
        )
        .await
        .expect("the watch goes on");
    }

    /// Ends the watch, and gives the event of every line it wrote.
    async fn ended(self) -> Vec<String> {
        drop(self.settings);
        within_backstop("the watch to end once nothing receives", self.running)
            .await
            .expect("no panic");
        self.lines
            .iter()
            .map(|line| line["event"].as_str().expect("an event").to_owned())
            .collect()
    }
}

fn write(path: &Path, rules: &[&str]) {
    std::fs::write(path, file_with(rules)).expect("written");
}

/// A folder of the test's own, with the file in it, excluding one host.
fn folder_with_a_file() -> (ScratchDirectory, PathBuf) {
    let scratch = ScratchDirectory::new();
    let file = scratch.path().join("configuration.json");
    write(&file, &["one.example"]);
    (scratch, file)
}

/// Saves as many editors do: under another name, then renamed over the file.
fn replace(path: &Path, rules: &[&str]) {
    let other = path.with_extension("saving");
    write(&other, rules);
    std::fs::rename(&other, path).expect("renamed");
}

/// Writes over the file in one step, so no look can find it half written.
/// The rules must take as many bytes as those before.
fn write_in_place(path: &Path, rules: &[&str]) {
    let mut file = std::fs::File::options()
        .write(true)
        .open(path)
        .expect("the file is there");
    let contents = file_with(rules);
    let length = file.metadata().expect("its length").len();
    assert_eq!(u64::try_from(contents.len()), Ok(length));
    file.write_all(contents.as_bytes()).expect("written");
}

const APPLIED: &str = "native_host_configuration_applied";
const REFUSED: &str = "native_host_configuration_refused";

#[tokio::test]
async fn each_way_of_saving_is_read_and_logged_once() {
    let (scratch, file) = folder_with_a_file();
    let mut watching = Watching::start(file.clone()).await;
    write_in_place(&file, &["two.example"]);
    watching.reaches("an edit in place", &["two.example"]).await;
    replace(&file, &["three.example"]);
    watching.reaches("a rename", &["three.example"]).await;
    let refused = scratch.path().join("refused");
    std::fs::write(&refused, "{}").expect("written");
    std::fs::rename(&refused, &file).expect("renamed");
    watching.changed("the refusal").await;
    assert!(watching.settings.borrow().configuration_problem.is_some());
    replace(&file, &["four.example"]);
    watching.reaches("a good file", &["four.example"]).await;
    assert_eq!(
        watching.ended().await,
        [APPLIED, APPLIED, APPLIED, REFUSED, APPLIED]
    );
}

#[tokio::test]
async fn a_change_made_between_a_look_and_the_wait_is_not_missed() {
    let (_scratch, file) = folder_with_a_file();
    let between = file.clone();
    let mut watching = Watching::start_and_at_the_first_line(file, move || {
        write(&between, &["two.example"]);
    })
    .await;
    watching
        .reaches("the change between", &["two.example"])
        .await;
}

#[tokio::test]
async fn a_folder_that_is_not_there_yet_is_followed_to_the_file() {
    let scratch = ScratchDirectory::new();
    let file = scratch.path().join("tfii/configuration.json");
    let mut watching = Watching::start(file.clone()).await;
    std::fs::create_dir(scratch.path().join("tfii")).expect("made");
    write(&file, &["one.example"]);
    watching.reaches("the first file", &["one.example"]).await;
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_kept_elsewhere_behind_a_link_is_read_when_it_changes() {
    let scratch = ScratchDirectory::new();
    let kept = scratch.path().join("kept");
    let folder = scratch.path().join("tfii");
    std::fs::create_dir(&kept).expect("made");
    std::fs::create_dir(&folder).expect("made");
    let target = kept.join("mine.json");
    let link = folder.join("configuration.json");
    write(&target, &["one.example"]);
    std::os::unix::fs::symlink(&target, &link).expect("linked");
    let mut watching = Watching::start(link).await;
    write(&target, &["two.example"]);
    watching.reaches("an edit of it", &["two.example"]).await;
    replace(&target, &["three.example"]);
    watching
        .reaches("a rename over it", &["three.example"])
        .await;
}

#[tokio::test]
async fn a_file_removed_for_good_gives_the_defaults() {
    let (_scratch, file) = folder_with_a_file();
    let mut watching = Watching::start(file.clone()).await;
    std::fs::remove_file(&file).expect("removed");
    watching.reaches("the defaults", &[]).await;
    assert_eq!(watching.ended().await, [APPLIED, APPLIED]);
}

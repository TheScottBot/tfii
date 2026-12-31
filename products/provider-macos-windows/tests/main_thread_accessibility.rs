//! The macOS window system on the main thread, where it lives in the
//! executable. Libtest runs tests on other threads, so this file is its own
//! harness (`harness = false` in `Cargo.toml`) and `main` is the test.
//!
//! It runs in an untrusted process, as on a build machine: every read is
//! refused as the API being disabled, and nothing prompts. It never activates
//! or raises anything. It checks that the window system starts, lists
//! applications, refuses reads without the permission, wakes from another
//! thread, and holds its memory flat over thousands of passes, which an
//! autorelease pool missing from any platform pass would not.
//!
//! cargo-nextest asks every test program for its tests with `--list`, so this
//! one names itself, and says that it has none that is ignored.

#[cfg(target_os = "macos")]
use tfii_provider_macos_windows::window_system::{ReadFailure, RunningApplication, WindowSystem};

/// Answers a request for this program's tests. Whether it was one.
fn listed_its_test() -> bool {
    let arguments: Vec<String> = std::env::args().collect();
    let is_given = |name: &str| arguments.iter().any(|argument| argument == name);
    if !is_given("--list") {
        return false;
    }
    if !is_given("--ignored") {
        println!("main_thread_accessibility: test");
    }
    true
}

#[cfg(target_os = "macos")]
fn main() {
    use std::time::{Duration, Instant};

    use tfii_provider_contract::waits::BACKSTOP;

    use objc2::MainThreadMarker;
    use tfii_provider_macos_windows::accessibility::{
        AccessibilityWindowSystem, process_launch_identity,
    };
    use tfii_provider_macos_windows::provider_values::ProviderTimings;

    /// Passes over every call, after a warm up, and the growth allowed over
    /// them. Without the pools, listing applications alone grew about 550
    /// bytes a pass, and with a run loop turn about 7 kilobytes.
    const WARM_UP_PASSES: usize = 200;
    const MEASURED_PASSES: usize = 5_000;
    const GROWTH_ALLOWED_KILOBYTES: i64 = 1_024;

    /// Waits each ended by a wake from another thread.
    const WAKES: usize = 100;

    if listed_its_test() {
        return;
    }
    let main_thread = MainThreadMarker::new().expect("a harness free test runs on the main thread");
    let mut system = AccessibilityWindowSystem::new(main_thread, &ProviderTimings::STANDARD)
        .expect("the window system starts");
    let trusted = system.accessibility_trusted();
    let applications = system.regular_applications();
    println!(
        "main thread accessibility: trusted {trusted}, {} regular applications",
        applications.len()
    );
    assert!(
        applications
            .iter()
            .all(|application| application.launch_identity != 0),
        "every application has a launch identity, with or without a launch date"
    );
    let own = process_launch_identity(std::process::id());
    assert!(
        own != 0 && own == process_launch_identity(std::process::id()),
        "a process's launch identity is its start time, the same each time asked"
    );
    assert_eq!(
        process_launch_identity(u32::MAX),
        0,
        "no process, no identity"
    );
    assert_eq!(
        system.permission_is_per_application(),
        macos_lets_applications_be_chosen(),
        "the constants that ask about one application are found from macOS 27.3"
    );
    if !trusted {
        assert_every_application_is_refused(&mut system, &applications);
    }
    assert_eq!(
        system.windows_of(u32::MAX, 1).map(|windows| windows.len()),
        Err(ReadFailure::ApplicationGone),
        "a process id past the platform's range names no application"
    );

    // A wake from another thread ends a wait. The wait turns the run loop
    // for up to 250 ms at a time and looks for a wake at each turn, so this
    // shows that no wake is lost, not that one ends the turn in progress.
    // Where in the wait each wake falls is left to chance.
    let waker = system.waker();
    let (about_to_wait, told) = std::sync::mpsc::channel::<()>();
    let waking = std::thread::spawn(move || {
        while told.recv().is_ok() {
            waker.wake();
        }
    });
    for round in 0..WAKES {
        about_to_wait.send(()).expect("the waking thread listens");
        let waited = Instant::now();
        let _ = system.wait_for_signals(BACKSTOP);
        assert!(
            waited.elapsed() < BACKSTOP,
            "wake {round} from another thread did not end the wait"
        );
    }
    drop(about_to_wait);
    waking.join().expect("the waking thread ends");

    let pass = |system: &mut AccessibilityWindowSystem| {
        let _ = system.accessibility_trusted();
        for application in system.regular_applications() {
            let _ = system.windows_of(application.process_id, 257);
            let _ = system.windows_of_until(application.process_id, 257, &mut || true);
            let _ = system.watch_application(application.process_id);
            system.forget_application(application.process_id);
        }
        let _ = system.wait_for_signals(Duration::ZERO);
    };
    for _ in 0..WARM_UP_PASSES {
        pass(&mut system);
    }
    let before = resident_kilobytes();
    for _ in 0..MEASURED_PASSES {
        pass(&mut system);
    }
    let growth = resident_kilobytes() - before;
    println!("main thread accessibility: {MEASURED_PASSES} passes grew {growth} kB");
    assert!(
        growth <= GROWTH_ALLOWED_KILOBYTES,
        "{MEASURED_PASSES} passes grew {growth} kB, past {GROWTH_ALLOWED_KILOBYTES} kB"
    );
    drop(system);
    println!("main thread accessibility: ok");
}

/// An untrusted process may read no application, and macOS says so of each.
#[cfg(target_os = "macos")]
fn assert_every_application_is_refused(
    system: &mut impl WindowSystem,
    applications: &[RunningApplication],
) {
    for application in applications {
        assert_eq!(
            system
                .windows_of(application.process_id, 1)
                .map(|windows| windows.len()),
            Err(ReadFailure::PermissionMissing),
            "an untrusted read is refused as the permission missing"
        );
        // Asks macOS without asking the person. What cannot be asked, for
        // want of a name or of macOS 27.3, is left to the read.
        let cannot_be_asked =
            application.bundle_identifier.is_none() || !system.permission_is_per_application();
        assert_eq!(
            system.application_allowed(application),
            cannot_be_asked,
            "no application is allowed to an untrusted process"
        );
    }
}

/// Whether this is macOS 27.3 or later, as `sw_vers` reports it.
#[cfg(target_os = "macos")]
fn macos_lets_applications_be_chosen() -> bool {
    let output = std::process::Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .expect("sw_vers runs");
    let version = String::from_utf8(output.stdout).expect("a version in text");
    let parts: Vec<u32> = version
        .trim()
        .split('.')
        .map(|part| part.parse().expect("a number"))
        .collect();
    parts >= vec![27, 3]
}

/// This process's resident memory, as `ps` reports it.
#[cfg(target_os = "macos")]
fn resident_kilobytes() -> i64 {
    let output = std::process::Command::new("/bin/ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .expect("ps runs");
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .expect("ps prints a number")
}

#[cfg(not(target_os = "macos"))]
fn main() {
    if listed_its_test() {
        return;
    }
    println!("main thread accessibility: macOS only, nothing to check here");
}

//! The browser bridge's native messaging host. A browser starts it when the
//! extension connects, passing the caller's identity as arguments, and stops
//! it by closing standard input (section 15: its lifecycle belongs to the
//! browser). It checks the caller, gives the extension its settings, waits
//! for the daemon if it is not there yet, and relays until either side ends.
//!
//! Run by hand, `register` writes the manifests that let each supported
//! browser present on this machine start it, `unregister` removes them, and
//! `added-browsers` prints the browsers it was built to accept besides those;
//! no browser passes any of these words, since a browser's first argument is an
//! origin or an absolute path.

use std::ffi::OsString;
use std::process::ExitCode;
use std::time::Duration;

use tfii_browser_native_host::added_browsers::ADDED_BROWSERS;
use tfii_browser_native_host::bridge_settings::{BridgeSettings, SettingsChannel};
use tfii_browser_native_host::bridge_values::BridgeValues;
use tfii_browser_native_host::browser_program::{BrowserRefusal, StartedBy};
use tfii_browser_native_host::caller::{BrowserFamily, CallerRefusal, identify_caller};
use tfii_browser_native_host::configuration_watch::{
    ConfigurationWatch, LOOK_TIMES, keep_watching,
};
use tfii_browser_native_host::observability::{
    configuration_unavailable_line, daemon_unreachable_line, ended_line, start_refused_line,
    started_line,
};
use tfii_browser_native_host::registration::{
    ManifestPlacement, RegistrationError, register, unregister,
};
use tfii_browser_native_host::relay::{RelayEnd, RelaySettings, SettingsFeed, relay_to_daemon};
use tfii_client::DaemonEndpoint;

const REGISTER_COMMAND: &str = "register";
const UNREGISTER_COMMAND: &str = "unregister";
const ADDED_BROWSERS_COMMAND: &str = "added-browsers";

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let values = match BridgeValues::built_in() {
        Ok(values) => values,
        Err(values_error) => {
            eprintln!("{}", start_refused_line(values_error.category()));
            return ExitCode::FAILURE;
        }
    };
    match arguments.first().and_then(|first| first.to_str()) {
        Some(REGISTER_COMMAND) if arguments.len() == 1 => register_manifests(&values),
        Some(UNREGISTER_COMMAND) if arguments.len() == 1 => unregister_manifests(&values),
        // For the build, which asks again only when this list changes.
        Some(ADDED_BROWSERS_COMMAND) if arguments.len() == 1 => {
            println!("{ADDED_BROWSERS}");
            ExitCode::SUCCESS
        }
        _ => serve_browser(&arguments, &values),
    }
}

/// The browser's family, from the arguments, and what is known of the browser
/// itself; or the category of the refusal.
fn accept_caller(
    arguments: &[OsString],
    values: &BridgeValues,
) -> Result<(BrowserFamily, StartedBy), &'static str> {
    let family = identify_caller(arguments, values).map_err(CallerRefusal::category)?;
    let started_by = check_what_started_this(family).map_err(BrowserRefusal::category)?;
    Ok((family, started_by))
}

fn serve_browser(arguments: &[OsString], values: &BridgeValues) -> ExitCode {
    let (family, started_by) = match accept_caller(arguments, values) {
        Ok(accepted) => accepted,
        Err(category) => {
            eprintln!("{}", start_refused_line(category));
            return ExitCode::FAILURE;
        }
    };
    let browser_process_id = match started_by {
        StartedBy::CheckedBrowser(process_id) => Some(process_id),
        StartedBy::Unchecked => browser_process_id(),
    };
    eprintln!(
        "{}",
        started_line(family, started_by, browser_process_id.is_some())
    );
    // This fails when `HOME` is not set or makes too long a socket path, and
    // on Windows when this process's own user or session cannot be read.
    let Ok(endpoint) = DaemonEndpoint::for_current_user() else {
        eprintln!("{}", daemon_unreachable_line("endpoint_unknown"));
        return ExitCode::FAILURE;
    };
    let settings = RelaySettings {
        provider_id: values.provider_id.clone(),
        window_kind: values.window_kind.clone(),
        tab_kind: values.tab_kind.clone(),
        maximum_native_message_bytes: values.maximum_native_message_bytes,
        browser_process_id,
        welcome_deadline: Duration::from_millis(values.welcome_deadline_milliseconds),
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
    else {
        eprintln!("{}", start_refused_line("runtime_unavailable"));
        return ExitCode::FAILURE;
    };
    // The configuration file is read before anything is relayed, so the
    // extension has its settings before it can report a tab (section 15).
    let configuration = match tfii_configuration::configuration_path_for_current_user() {
        Ok(path) => {
            let mut configuration = ConfigurationWatch::new(path);
            if let Some(line) = configuration.look(tokio::time::Instant::now()) {
                eprintln!("{line}");
            }
            Some(configuration)
        }
        Err(path_unknown) => {
            eprintln!(
                "{}",
                configuration_unavailable_line(path_unknown.category())
            );
            None
        }
    };
    let initial_settings = configuration
        .as_ref()
        .map_or_else(BridgeSettings::defaults, |configuration| {
            configuration.settings().clone()
        });
    let (settings_sender, settings_receiver) = tokio::sync::watch::channel(initial_settings);
    let feed = SettingsFeed {
        channel: SettingsChannel::from_values(values),
        settings: settings_receiver,
    };
    let relay_end = runtime.block_on(async {
        let relaying = relay_to_daemon(
            tokio::io::stdin(),
            tokio::io::stdout(),
            &endpoint,
            &settings,
            feed,
        );
        let watching = async {
            match configuration {
                Some(configuration) => {
                    keep_watching(configuration, settings_sender, &LOOK_TIMES, |line| {
                        eprintln!("{line}");
                    })
                    .await;
                }
                None => drop(settings_sender),
            }
            std::future::pending().await
        };
        tokio::select! {
            relay_end = relaying => relay_end,
            never = watching => never,
        }
    });
    // Reading standard input blocks a thread that cannot be cancelled, so the
    // runtime is left to end with the process rather than waited for.
    runtime.shutdown_background();
    if let RelayEnd::DaemonUnreachable(category) = relay_end {
        eprintln!("{}", daemon_unreachable_line(category));
        return ExitCode::FAILURE;
    }
    eprintln!(
        "{}",
        ended_line(relay_end.category(), relay_end.is_orderly())
    );
    if relay_end.is_orderly() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Asks macOS whether a browser started the host, before anything is read
/// from it. It takes a few milliseconds.
#[cfg(target_os = "macos")]
fn check_what_started_this(family: BrowserFamily) -> Result<StartedBy, BrowserRefusal> {
    use tfii_program_identity::macos::{RunningProcesses, own_signature};
    tfii_browser_native_host::browser_program::check_browser(
        family,
        own_signature(),
        &RunningProcesses,
        ADDED_BROWSERS,
    )
}

/// Nothing is asked elsewhere yet (T80).
#[cfg(not(target_os = "macos"))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "the same signature as on macOS, where it can refuse"
)]
const fn check_what_started_this(_family: BrowserFamily) -> Result<StartedBy, BrowserRefusal> {
    Ok(StartedBy::Unchecked)
}

/// The browser that started the host is its parent (Plan record, section
/// 6). A parent of 1 means the browser has already gone and the host was
/// handed to `launchd`, so no browser is named.
#[cfg(unix)]
fn browser_process_id() -> Option<u32> {
    Some(std::os::unix::process::parent_id()).filter(|parent| *parent > 1)
}

/// Windows has no safe standard call for a parent's process id; reading it
/// needs a platform call this product is not allowed to make (section 3's
/// unsafe allowlist). Until that is decided, windows from Windows browsers
/// carry no process id, and the associator simply has less to go on.
#[cfg(not(unix))]
fn browser_process_id() -> Option<u32> {
    None
}

fn register_manifests(values: &BridgeValues) -> ExitCode {
    let outcome = placements_for_current_user(values).and_then(|placements| {
        let host_path = std::env::current_exe().map_err(RegistrationError::HostPathUnknown)?;
        register(&placements, values, &host_path)
    });
    report_registration(outcome)
}

fn unregister_manifests(values: &BridgeValues) -> ExitCode {
    report_registration(
        placements_for_current_user(values).and_then(|placements| unregister(&placements)),
    )
}

fn report_registration(
    outcome: Result<
        Vec<(
            tfii_browser_native_host::manifests::SupportedBrowser,
            tfii_browser_native_host::registration::PlacementOutcome,
        )>,
        RegistrationError,
    >,
) -> ExitCode {
    match outcome {
        Ok(outcomes) => {
            for (browser, placement_outcome) in outcomes {
                println!("{}: {placement_outcome:?}", browser.name());
            }
            ExitCode::SUCCESS
        }
        Err(registration_error) => {
            eprintln!("tfii-browser-native-host: {registration_error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_os = "macos")]
fn placements_for_current_user(
    values: &BridgeValues,
) -> Result<Vec<ManifestPlacement>, RegistrationError> {
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .ok_or(RegistrationError::UserFolderUnknown)?;
    Ok(tfii_browser_native_host::registration::macos_placements(
        std::path::Path::new(&home),
        values,
    ))
}

#[cfg(windows)]
fn placements_for_current_user(
    values: &BridgeValues,
) -> Result<Vec<ManifestPlacement>, RegistrationError> {
    let folder = |name: &str| {
        std::env::var_os(name)
            .filter(|folder| !folder.is_empty())
            .ok_or(RegistrationError::UserFolderUnknown)
    };
    let local = folder("LOCALAPPDATA")?;
    let roaming = folder("APPDATA")?;
    Ok(tfii_browser_native_host::registration::windows_placements(
        std::path::Path::new(&local),
        std::path::Path::new(&roaming),
        values,
    ))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn placements_for_current_user(
    values: &BridgeValues,
) -> Result<Vec<ManifestPlacement>, RegistrationError> {
    let _ = values;
    Err(RegistrationError::UnsupportedPlatform)
}

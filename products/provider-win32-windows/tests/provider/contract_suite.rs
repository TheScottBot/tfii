//! The provider passes the shared provider contract suite (sections 5 and 9,
//! WE11) against the daemon double, with the Win32 layer behind the double:
//! the same session code the executable runs, over a real socket.

use tfii_client::DaemonEndpoint;
use tfii_protocol::generated::{Continuity, HelloParams};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::suite::{
    CheckVerdict, ContractReport, ProviderUnderTest, run_provider_contract_suite_in_held_time,
};
use tfii_provider_win32_windows::provider_session::{provider_hello, serve_session_waiting};
use tfii_provider_win32_windows::provider_values::{DAEMON_WAIT, PROVIDER_ID, WINDOW_KIND};
use tfii_provider_win32_windows::window_system::PlatformLimitation;

use crate::double::Win32Double;
use crate::fixtures::{desk_of_three, provider_for};

/// A fresh desk for each scenario the suite starts.
struct OverTheDouble {
    desk: fn() -> Win32Double,
}

impl ProviderUnderTest for OverTheDouble {
    fn start(
        &self,
        endpoint: DaemonEndpoint,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
        let provider = provider_for(&(self.desk)());
        Box::pin(async move {
            // The hook's sender stays open for the whole session, as the
            // executable's does.
            let (_hook, signals) = tokio::sync::mpsc::channel(16);
            let _ = serve_session_waiting(
                &endpoint,
                provider,
                signals,
                std::future::pending(),
                &DAEMON_WAIT,
                |_line| {},
            )
            .await;
        })
    }
}

async fn report_over(desk: fn() -> Win32Double) -> ContractReport {
    let scratch = ScratchDirectory::new();
    // Neither desk falls silent on purpose, so nothing ever tells it so.
    run_provider_contract_suite_in_held_time(
        &OverTheDouble { desk },
        scratch.path(),
        &tokio::sync::Notify::new(),
    )
    .await
}

fn desk_without_window_events() -> Win32Double {
    let double = desk_of_three();
    double.desk().limitations = vec![PlatformLimitation::WindowEventsUnavailable];
    double
}

#[tokio::test(start_paused = true)]
async fn the_provider_passes_every_check_of_the_contract_suite() {
    let report = report_over(desk_of_three).await;
    for result in &report.results {
        assert_eq!(result.verdict, CheckVerdict::Passed, "{}", result.check);
    }
}

#[tokio::test(start_paused = true)]
async fn the_provider_degraded_for_a_platform_limitation_breaches_no_check() {
    let report = report_over(desk_without_window_events).await;
    assert!(report.breaches().is_empty(), "{:?}", report.breaches());
}

#[test]
fn the_hello_names_the_owned_provider_id_and_one_window_kind_with_session_continuity() {
    let hello = provider_hello();
    assert_eq!(hello.provider_id.as_str(), PROVIDER_ID);
    assert!(hello.can_focus);
    let Ok(HelloParams::Provider { kinds, .. }) = hello.params() else {
        panic!("a provider hello");
    };
    let declared: Vec<(&str, Continuity)> = kinds
        .iter()
        .map(|declaration| (declaration.kind.as_str(), declaration.continuity))
        .collect();
    assert_eq!(declared, [(WINDOW_KIND, Continuity::Session)]);
}

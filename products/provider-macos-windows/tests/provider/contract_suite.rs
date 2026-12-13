//! The provider passes the shared provider contract suite (sections 5 and 9,
//! WE7) against the daemon double, with the Accessibility layer behind the
//! window system double: the same session code and driver the executable
//! uses, over a real socket.

use std::future::Future;
use std::pin::Pin;

use tfii_client::DaemonEndpoint;
use tfii_protocol::generated::{Continuity, HelloParams};
use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::suite::{
    CheckVerdict, ContractReport, ProviderUnderTest, run_provider_contract_suite,
};
use tfii_provider_macos_windows::provider_session::provider_hello;
use tfii_provider_macos_windows::provider_values::{PROVIDER_ID, WINDOW_KIND};

use crate::fixtures::{desk_with_three_windows, provider_session};
use crate::window_system_double::{DoublePermission, WindowSystemDouble};

/// The provider over a fresh double for each scenario the suite starts.
struct DoubleBackedProvider {
    make_double: fn() -> WindowSystemDouble,
}

impl ProviderUnderTest for DoubleBackedProvider {
    fn start(&self, endpoint: DaemonEndpoint) -> Pin<Box<dyn Future<Output = ()> + Send>> {
        Box::pin(provider_session((self.make_double)(), endpoint))
    }
}

async fn report_for(make_double: fn() -> WindowSystemDouble) -> ContractReport {
    let scratch = ScratchDirectory::new();
    run_provider_contract_suite(&DoubleBackedProvider { make_double }, scratch.path()).await
}

fn untrusted_desk() -> WindowSystemDouble {
    let double = desk_with_three_windows();
    double.change(|state| state.permission = DoublePermission::Missing);
    double
}

#[tokio::test]
async fn the_provider_passes_every_check_of_the_contract_suite() {
    let report = report_for(desk_with_three_windows).await;
    for result in &report.results {
        assert_eq!(result.verdict, CheckVerdict::Passed, "{}", result.check);
    }
}

#[tokio::test]
async fn the_provider_without_the_permission_breaches_no_check() {
    let report = report_for(untrusted_desk).await;
    assert!(report.breaches().is_empty(), "{:?}", report.breaches());
}

#[test]
fn the_hello_names_the_owned_provider_id_and_the_window_kind_with_session_continuity() {
    let hello = provider_hello();
    assert_eq!(hello.provider_id.as_str(), PROVIDER_ID);
    assert!(hello.can_focus);
    let params = hello.params().expect("one kind fits a hello");
    let HelloParams::Provider { kinds, .. } = params else {
        panic!("a provider hello");
    };
    assert_eq!(kinds.len(), 1);
    assert_eq!(kinds[0].kind.as_str(), WINDOW_KIND);
    assert_eq!(kinds[0].continuity, Continuity::Session);
}

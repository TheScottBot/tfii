//! The provider double passes the contract suite (WE5), which is what lets
//! the daemon's tests trust it as a correct provider.
#![cfg(unix)]

use tfii_provider_contract::fixtures::{ScratchDirectory, provided_thing, provider_hello};
use tfii_provider_contract::provider_double::ProviderDoubleScript;
use tfii_provider_contract::suite::{CheckVerdict, run_provider_contract_suite_in_held_time};

#[tokio::test(start_paused = true)]
async fn the_provider_double_passes_every_check_of_the_contract_suite() {
    let scratch = ScratchDirectory::new();
    let script = ProviderDoubleScript::new(
        provider_hello("contract-double", "Contract"),
        vec![
            provided_thing("thing-1", "First Thing"),
            provided_thing("thing-2", "Second Thing"),
        ],
    );
    let report =
        run_provider_contract_suite_in_held_time(&script, scratch.path(), &script.silent).await;
    for result in &report.results {
        assert_eq!(result.verdict, CheckVerdict::Passed, "{}", result.check);
    }
    assert_eq!(report.results.len(), 13);
}

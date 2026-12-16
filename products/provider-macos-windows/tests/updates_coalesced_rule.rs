//! This provider's `updates_coalesced` rule (T22): every update the shared
//! coalescer publishes nothing for is counted, an update back to what the
//! daemon holds included. The Windows provider counts only updates held back;
//! the two rules differ on purpose and each product pins its own.

#[allow(dead_code)]
#[path = "provider/fixtures.rs"]
mod fixtures;
#[allow(dead_code)]
#[path = "provider/window_system_double.rs"]
mod window_system_double;

use tfii_provider_macos_windows::observability::category;
use tfii_provider_macos_windows::window_provider::WindowProvider;

use crate::fixtures::{
    TestClock, changes_in, desk_with_three_windows, editor_signalled, started_over,
};
use crate::window_system_double::WindowSystemDouble;

/// Retitles the editor's first window, signalled at `at`, and says how many
/// changes the read 100 milliseconds later publishes.
fn changes_after_retitle(
    double: &WindowSystemDouble,
    provider: &mut WindowProvider<WindowSystemDouble>,
    clock: TestClock,
    title: &str,
    at: u64,
) -> usize {
    double.retitle(1, Some(title));
    editor_signalled(provider, clock.at(at));
    changes_in(&provider.due_work(clock.at(at + 100))).len()
}

#[test]
fn an_update_back_to_what_was_published_is_counted_as_coalesced() {
    let double = desk_with_three_windows();
    let (mut provider, clock, _) = started_over(&double);
    let retitle = |provider: &mut WindowProvider<WindowSystemDouble>, title: &str, at: u64| {
        changes_after_retitle(&double, provider, clock, title, at)
    };
    assert_eq!(retitle(&mut provider, "Plan of the month", 5_000), 1);
    let before = provider.counters().count(category::UPDATES_COALESCED);
    // Held: the daemon holds "Plan of the month".
    assert_eq!(retitle(&mut provider, "Plan of the week", 5_200), 0);
    // Back to what the daemon holds: nothing held, still counted here.
    assert_eq!(retitle(&mut provider, "Plan of the month", 5_400), 0);
    assert_eq!(
        provider.counters().count(category::UPDATES_COALESCED) - before,
        2
    );
}

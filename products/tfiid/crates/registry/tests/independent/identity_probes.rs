//! Ids: stale, forged and durable (section 4, identity; WR13).

use tfii_protocol::generated::{Continuity, ThingId};
use tfiid_registry::{FocusRoute, IdentityScope, RefusalCategory, ThingIdentity};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, IDE_KINDS, IDE_PROVIDER, PROJECT_KIND, TAB_KIND, added,
    durable_id, local, new_registry, open, provided, session_id, snapshot,
};
use crate::probe_fixtures::report;

fn thing_id(text: &str) -> ThingId {
    text.try_into().expect("forged text fits the ThingId bound")
}

#[test]
fn every_edit_of_a_live_id_text_resolves_to_nothing() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, vec![provided("17", TAB_KIND, "Tab")]);
    let live = session_id(BROWSER_PROVIDER, epoch, "17");
    let text = live.as_str().to_owned();
    assert_eq!(text, format!("7:browser/s{}/17", epoch.get()));

    let forgeries = [
        format!("07:browser/s{}/17", epoch.get()),
        format!("+7:browser/s{}/17", epoch.get()),
        format!("7:browser/s0{}/17", epoch.get()),
        format!("7:browser/s+{}/17", epoch.get()),
        "7:browser/d/17".to_owned(),
        format!("7:browser/s{}/17 ", epoch.get()),
        format!(" 7:browser/s{}/17", epoch.get()),
        format!("7:browser/s{}/17/", epoch.get()),
        format!("7:Browser/s{}/17", epoch.get()),
        format!("8:browser/s{}/17", epoch.get()),
        format!("7:browser/S{}/17", epoch.get()),
        format!("7:browser/s{}//17", epoch.get()),
        text.to_uppercase(),
    ];
    for forged in forgeries {
        let forged_id = thing_id(&forged);
        assert!(registry.thing(&forged_id).is_none(), "{forged} resolved");
        assert_eq!(registry.route_focus(&forged_id), FocusRoute::NotFound);
    }
    assert!(registry.thing(&live).is_some());
}

#[test]
fn an_id_from_an_ended_session_never_resolves_even_while_its_provider_has_other_sessions() {
    let mut registry = new_registry();
    let first = open(&mut registry, BROWSER_PROVIDER, "Chrome", BROWSER_KINDS);
    let second = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        first,
        vec![provided("1", TAB_KIND, "Chrome tab")],
    );
    snapshot(
        &mut registry,
        second,
        vec![provided("1", TAB_KIND, "Firefox tab")],
    );
    let first_id = session_id(BROWSER_PROVIDER, first, "1");
    registry.end_session(first).expect("the session is live");

    // A third session reuses the same local id; the first id still names
    // nothing, and the second session's id still names its own Thing.
    let third = open(&mut registry, BROWSER_PROVIDER, "Edge", BROWSER_KINDS);
    snapshot(
        &mut registry,
        third,
        vec![provided("1", TAB_KIND, "Edge tab")],
    );
    assert!(registry.thing(&first_id).is_none());
    assert_eq!(registry.route_focus(&first_id), FocusRoute::NotFound);
    let second_thing = registry
        .thing(&session_id(BROWSER_PROVIDER, second, "1"))
        .expect("the second session's Thing is live");
    assert_eq!(second_thing.details.title.as_str(), "Firefox tab");
    assert!(third.get() > second.get() && second.get() > first.get());
}

#[test]
fn a_session_id_never_names_the_same_local_id_under_another_providers_epoch() {
    let mut registry = new_registry();
    let browser = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let other = open(
        &mut registry,
        "other",
        "Other",
        &[(TAB_KIND, Continuity::Session)],
    );
    snapshot(&mut registry, other, vec![provided("1", TAB_KIND, "Other")]);
    // The browser's epoch with the other provider's local id names nothing.
    assert!(
        registry
            .thing(&session_id(BROWSER_PROVIDER, browser, "1"))
            .is_none()
    );
    // The other provider's id under the browser's epoch names nothing either.
    assert!(registry.thing(&session_id("other", browser, "1")).is_none());
    assert!(registry.thing(&session_id("other", other, "1")).is_some());
}

#[test]
fn a_durable_id_is_the_same_across_sessions_and_gone_while_no_session_holds_it() {
    let mut registry = new_registry();
    let project = provided("/Users/fixture/StopBath", PROJECT_KIND, "StopBath");
    let project_id = durable_id(IDE_PROVIDER, "/Users/fixture/StopBath");

    let first = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    snapshot(&mut registry, first, vec![project.clone()]);
    assert!(registry.thing(&project_id).is_some());
    registry.end_session(first).expect("the session is live");
    // WR9: the holder ended, so the durable Thing is gone, not kept waiting.
    assert!(registry.thing(&project_id).is_none());
    assert_eq!(registry.route_focus(&project_id), FocusRoute::NotFound);

    let second = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    snapshot(&mut registry, second, vec![project]);
    assert_eq!(
        registry.route_focus(&project_id),
        FocusRoute::Session {
            epoch: second,
            local_id: local("/Users/fixture/StopBath"),
        }
    );
}

#[test]
fn a_durable_id_of_one_provider_id_never_collides_with_another_providers() {
    let mut registry = new_registry();
    let ide = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    let other = open(
        &mut registry,
        "other",
        "Other",
        &[(PROJECT_KIND, Continuity::Durable)],
    );
    let project = provided("/Users/fixture/StopBath", PROJECT_KIND, "StopBath");
    snapshot(&mut registry, ide, vec![project.clone()]);
    let outcome = report(&mut registry, other, vec![added(project)]);
    assert!(outcome.refusals.is_empty(), "{:?}", outcome.refusals);
    assert!(
        registry
            .thing(&durable_id(IDE_PROVIDER, "/Users/fixture/StopBath"))
            .is_some()
    );
    assert!(
        registry
            .thing(&durable_id("other", "/Users/fixture/StopBath"))
            .is_some()
    );
}

#[test]
fn the_durable_holder_reporting_again_is_not_refused_and_a_third_session_still_is() {
    let mut registry = new_registry();
    let first = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    let second = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    let third = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    let project = provided("/p", PROJECT_KIND, "P");
    snapshot(&mut registry, first, vec![project.clone()]);
    snapshot(&mut registry, first, vec![project.clone()]);
    for session in [second, third] {
        let outcome = report(&mut registry, session, vec![added(project.clone())]);
        assert_eq!(outcome.refusals.len(), 1);
    }
    // The first refused session takes the id once the holder ends; the third
    // is then refused against the new holder.
    registry.end_session(first).expect("the session is live");
    let outcome = report(&mut registry, second, vec![added(project.clone())]);
    assert!(outcome.refusals.is_empty(), "{:?}", outcome.refusals);
    let outcome = report(&mut registry, third, vec![added(project)]);
    assert_eq!(
        outcome.refusals.first().map(|refusal| refusal.category),
        Some(RefusalCategory::DurableIdHeldByAnotherSession)
    );
    assert_eq!(
        registry.route_focus(&durable_id(IDE_PROVIDER, "/p")),
        FocusRoute::Session {
            epoch: second,
            local_id: local("/p"),
        }
    );
}

#[test]
fn decoding_every_live_id_gives_back_its_parts() {
    let mut registry = new_registry();
    let browser = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let ide = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    snapshot(
        &mut registry,
        browser,
        vec![provided("a/b:c", TAB_KIND, "Tab")],
    );
    snapshot(
        &mut registry,
        ide,
        vec![provided("/x/s1/y", PROJECT_KIND, "P")],
    );
    for thing in registry.things() {
        let identity = ThingIdentity::decode(&thing.id).expect("a live id decodes");
        assert_eq!(identity.provider_id, thing.provider);
        assert_eq!(identity.encode().as_ref(), Ok(&thing.id));
        match identity.scope {
            IdentityScope::Session(epoch) => assert_eq!(epoch, browser),
            IdentityScope::Durable => assert_eq!(identity.local_id, local("/x/s1/y")),
        }
    }
}

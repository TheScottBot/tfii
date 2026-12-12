//! Focus routing: a Thing id to its session and local id, or not found,
//! without asking anyone. The stale epoch case is in `acceptance`.

use tfii_protocol::generated::ThingId;
use tfiid_registry::FocusRoute;

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, IDE_KINDS, IDE_PROVIDER, PROJECT_KIND, TAB_KIND, durable_id,
    local, new_registry, open, provided, session_id, snapshot,
};

#[test]
fn a_live_thing_routes_to_its_session_and_local_id() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![provided("t/1:2", TAB_KIND, "Tab")],
    );
    assert_eq!(
        registry.route_focus(&session_id(BROWSER_PROVIDER, epoch, "t/1:2")),
        FocusRoute::Session {
            epoch,
            local_id: local("t/1:2"),
        }
    );
}

#[test]
fn a_durable_thing_routes_to_the_session_holding_it() {
    let mut registry = new_registry();
    let first_epoch = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    let second_epoch = open(&mut registry, IDE_PROVIDER, "IntelliJ IDEA", IDE_KINDS);
    snapshot(
        &mut registry,
        second_epoch,
        vec![provided("/p/StopBath", PROJECT_KIND, "StopBath")],
    );
    let route = registry.route_focus(&durable_id(IDE_PROVIDER, "/p/StopBath"));
    assert_eq!(
        route,
        FocusRoute::Session {
            epoch: second_epoch,
            local_id: local("/p/StopBath"),
        }
    );
    assert_ne!(
        route,
        FocusRoute::Session {
            epoch: first_epoch,
            local_id: local("/p/StopBath"),
        }
    );
}

#[test]
fn text_that_is_no_live_id_routes_to_not_found() {
    let mut registry = new_registry();
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, vec![provided("1", TAB_KIND, "Tab")]);
    for text in [
        "not an id",
        "7:browser/s01/1",
        "7:browser/d/1",
        "6:browse/s1/1",
    ] {
        let id = ThingId::try_from(text).expect("fits the bound");
        assert_eq!(registry.route_focus(&id), FocusRoute::NotFound, "{text}");
    }
}

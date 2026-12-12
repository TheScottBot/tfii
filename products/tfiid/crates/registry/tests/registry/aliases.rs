//! Alias rules: matched by kind and metadata, evaluated rather than stored.

use tfii_protocol::generated::{AliasName, AliasNameList};
use tfiid_registry::{
    AliasRule, AliasRuleError, AliasRuleSet, MAXIMUM_ALIAS_RULES,
    MAXIMUM_CONDITIONS_PER_ALIAS_RULE, MetadataComparison, MetadataCondition, RefusalCategory,
    Registry,
};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, FIXTURE_LIMITS, TAB_KIND, open, provided,
    session_id, snapshot, with_metadata,
};

fn alias(name: &str) -> AliasName {
    name.try_into().expect("fixture alias fits")
}

fn condition(name: &str, comparison: MetadataComparison) -> MetadataCondition {
    MetadataCondition {
        name: name.try_into().expect("fits"),
        comparison,
    }
}

fn starts_with(prefix: &str) -> MetadataComparison {
    MetadataComparison::StartsWith(prefix.try_into().expect("fits"))
}

fn equals(value: &str) -> MetadataComparison {
    MetadataComparison::Equals(value.try_into().expect("fits"))
}

fn ci_rule() -> AliasRule {
    AliasRule {
        alias_name: alias("ci"),
        kind: TAB_KIND.try_into().expect("fits"),
        metadata_conditions: vec![condition("url", starts_with("https://ci.example.org/"))],
    }
}

fn registry_with(rules: Vec<AliasRule>) -> Registry {
    Registry::new(
        FIXTURE_LIMITS,
        AliasRuleSet::new(rules).expect("fixture rules fit"),
    )
}

fn names(aliases: AliasNameList) -> Vec<String> {
    aliases.into_vec().into_iter().map(String::from).collect()
}

fn no_names() -> Vec<String> {
    Vec::new()
}

#[test]
fn a_rule_gives_its_alias_to_things_of_its_kind_whose_metadata_matches() {
    let mut registry = registry_with(vec![ci_rule()]);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![
            with_metadata(
                provided("t1", TAB_KIND, "Build 812"),
                "url",
                "https://ci.example.org/builds/812",
            ),
            with_metadata(
                provided("t2", TAB_KIND, "Elsewhere"),
                "url",
                "https://example.org/ci.example.org/",
            ),
            with_metadata(
                provided("w1", BROWSER_WINDOW_KIND, "Another kind"),
                "url",
                "https://ci.example.org/",
            ),
            with_metadata(
                provided("t3", TAB_KIND, "Path, not url"),
                "path",
                "https://ci.example.org/",
            ),
        ],
    );
    let id_of = |local_id: &str| session_id(BROWSER_PROVIDER, epoch, local_id);
    assert_eq!(names(registry.aliases_of(&id_of("t1"))), vec!["ci"]);
    for unmatched in ["t2", "w1", "t3"] {
        assert!(
            registry.aliases_of(&id_of(unmatched)).is_empty(),
            "{unmatched}"
        );
    }
}

#[test]
fn every_condition_of_a_rule_must_hold() {
    let rule = AliasRule {
        alias_name: alias("prod"),
        kind: TAB_KIND.try_into().expect("fits"),
        metadata_conditions: vec![
            condition("url", starts_with("https://")),
            condition("environment", equals("production")),
        ],
    };
    let mut registry = registry_with(vec![rule]);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let secure = |local_id: &str| {
        with_metadata(
            provided(local_id, TAB_KIND, "Tab"),
            "url",
            "https://example.org",
        )
    };
    snapshot(
        &mut registry,
        epoch,
        vec![
            with_metadata(secure("both"), "environment", "production"),
            secure("one"),
            with_metadata(secure("near"), "environment", "production-like"),
        ],
    );
    let id_of = |local_id: &str| session_id(BROWSER_PROVIDER, epoch, local_id);
    assert_eq!(names(registry.aliases_of(&id_of("both"))), vec!["prod"]);
    assert_eq!(names(registry.aliases_of(&id_of("one"))), no_names());
    assert_eq!(names(registry.aliases_of(&id_of("near"))), no_names());
}

#[test]
fn a_rule_with_no_conditions_matches_by_kind_alone_and_an_alias_is_given_once() {
    let by_kind = |name: &str| AliasRule {
        alias_name: alias(name),
        kind: TAB_KIND.try_into().expect("fits"),
        metadata_conditions: vec![],
    };
    let mut registry = registry_with(vec![by_kind("tab"), by_kind("web"), by_kind("tab")]);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, vec![provided("t1", TAB_KIND, "Tab")]);
    assert_eq!(
        names(registry.aliases_of(&session_id(BROWSER_PROVIDER, epoch, "t1"))),
        vec!["tab", "web"]
    );
}

#[test]
fn aliases_follow_a_rule_reload_without_any_thing_changing() {
    let mut registry = registry_with(vec![]);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(
        &mut registry,
        epoch,
        vec![with_metadata(
            provided("t1", TAB_KIND, "Build 812"),
            "url",
            "https://ci.example.org/builds/812",
        )],
    );
    let tab = session_id(BROWSER_PROVIDER, epoch, "t1");
    let snapshot_before = registry.feed_snapshot().expect("fits").last_sequence;
    assert_eq!(names(registry.aliases_of(&tab)), no_names());

    registry.replace_alias_rules(AliasRuleSet::new(vec![ci_rule()]).expect("fits"));

    assert_eq!(names(registry.aliases_of(&tab)), vec!["ci"]);
    assert_eq!(
        registry.feed_snapshot().expect("fits").last_sequence,
        snapshot_before,
        "a reload publishes no change"
    );
}

#[test]
fn an_unknown_thing_has_no_aliases() {
    let registry = registry_with(vec![ci_rule()]);
    let absent = session_id(
        BROWSER_PROVIDER,
        tfiid_registry::SessionEpoch::new(1).expect("fits"),
        "t1",
    );
    assert_eq!(names(registry.aliases_of(&absent)), no_names());
}

#[test]
fn alias_rule_bounds_are_enforced() {
    assert!(AliasRuleSet::new(vec![ci_rule(); MAXIMUM_ALIAS_RULES]).is_ok());
    assert_eq!(
        AliasRuleSet::new(vec![ci_rule(); MAXIMUM_ALIAS_RULES + 1]),
        Err(AliasRuleError::TooManyRules)
    );

    let mut crowded = ci_rule();
    crowded.metadata_conditions =
        vec![condition("url", starts_with("https://")); MAXIMUM_CONDITIONS_PER_ALIAS_RULE + 1];
    assert_eq!(
        AliasRuleSet::new(vec![crowded]),
        Err(AliasRuleError::TooManyConditions)
    );
}

/// How many names an alias list holds, found by trying, so the test follows
/// the generated bound rather than repeating it.
fn alias_list_capacity() -> usize {
    let mut count = 0;
    while AliasNameList::new(vec![alias("a"); count + 1]).is_some() {
        count += 1;
    }
    count
}

/// One rule per name, each matching every tab by kind alone.
fn tab_rules(count: usize) -> Vec<AliasRule> {
    (0..count)
        .map(|index| AliasRule {
            alias_name: alias(&format!("name{index:03}")),
            kind: TAB_KIND.try_into().expect("fits"),
            metadata_conditions: vec![],
        })
        .collect()
}

fn expected_names(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("name{index:03}")).collect()
}

#[test]
fn names_past_the_list_bound_are_dropped_in_rule_order_and_counted_once() {
    let capacity = alias_list_capacity();
    let mut registry = registry_with(tab_rules(capacity + 8));
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    let outcome = registry
        .apply_snapshot_part(
            epoch,
            crate::fixtures::whole_snapshot(vec![provided("t1", TAB_KIND, "Tab")]),
        )
        .expect("the session is live");
    let tab = session_id(BROWSER_PROVIDER, epoch, "t1");

    assert_eq!(names(registry.aliases_of(&tab)), expected_names(capacity));
    assert_eq!(outcome.refusals.len(), 1, "reported, never silent");
    assert_eq!(
        outcome.refusals[0].category,
        RefusalCategory::AliasNamesPastBound
    );
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::AliasNamesPastBound),
        1
    );

    // The Thing stays past the bound; reporting it again is not a new fault.
    let again = registry
        .apply_snapshot_part(
            epoch,
            crate::fixtures::whole_snapshot(vec![provided("t1", TAB_KIND, "Renamed")]),
        )
        .expect("the session is live");
    assert_eq!(again.refusals, vec![]);
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::AliasNamesPastBound),
        1
    );
}

#[test]
fn a_rule_reload_that_puts_a_thing_past_the_list_bound_is_counted() {
    let capacity = alias_list_capacity();
    let mut registry = registry_with(tab_rules(capacity));
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    snapshot(&mut registry, epoch, vec![provided("t1", TAB_KIND, "Tab")]);
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::AliasNamesPastBound),
        0,
        "exactly at the bound nothing is dropped"
    );

    registry.replace_alias_rules(AliasRuleSet::new(tab_rules(capacity + 1)).expect("fits"));

    let tab = session_id(BROWSER_PROVIDER, epoch, "t1");
    assert_eq!(names(registry.aliases_of(&tab)), expected_names(capacity));
    assert_eq!(
        registry
            .counters()
            .refusals(RefusalCategory::AliasNamesPastBound),
        1
    );
}

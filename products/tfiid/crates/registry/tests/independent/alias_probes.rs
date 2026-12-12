//! Alias rule probes (section 4): metadata prefixes, names and kinds.

use tfii_protocol::generated::ProvidedThing;
use tfiid_registry::{
    AliasRule, AliasRuleError, AliasRuleSet, MetadataComparison, MetadataCondition,
    RefusalCategory, Registry, SessionEpoch,
};

use crate::fixtures::{
    BROWSER_KINDS, BROWSER_PROVIDER, BROWSER_WINDOW_KIND, FIXTURE_LIMITS, TAB_KIND, changed, open,
    provided, session_id, with_metadata,
};
use crate::probe_fixtures::{report, report_part};

fn prefix_rule(alias_name: &str, kind: &str, metadata_name: &str, prefix: &str) -> AliasRule {
    AliasRule {
        alias_name: alias_name.try_into().expect("a valid alias name"),
        kind: kind.try_into().expect("fits"),
        metadata_conditions: vec![MetadataCondition {
            name: metadata_name.try_into().expect("fits"),
            comparison: MetadataComparison::StartsWith(prefix.try_into().expect("fits")),
        }],
    }
}

/// A registry under these rules, with one browser session reporting these
/// Things.
fn reporting_under(rules: Vec<AliasRule>, things: Vec<ProvidedThing>) -> (Registry, SessionEpoch) {
    let rule_set = AliasRuleSet::new(rules).expect("valid rules");
    let mut registry = Registry::new(FIXTURE_LIMITS, rule_set);
    let epoch = open(&mut registry, BROWSER_PROVIDER, "Firefox", BROWSER_KINDS);
    // Not the shared `snapshot` fixture, which refuses any refusal: a Thing
    // past the alias list bound is reported as one.
    report_part(&mut registry, epoch, 0, true, things);
    (registry, epoch)
}

fn aliases(registry: &Registry, id: &tfii_protocol::generated::ThingId) -> Vec<String> {
    registry
        .aliases_of(id)
        .iter()
        .map(|name| name.as_str().to_owned())
        .collect()
}

#[test]
fn a_prefix_rule_matches_by_prefix_only_exactly_and_by_the_named_entry() {
    let (registry, epoch) = reporting_under(
        vec![prefix_rule(
            "ci",
            TAB_KIND,
            "url",
            "https://ci.example.org/",
        )],
        vec![
            with_metadata(
                provided("exact", TAB_KIND, "A"),
                "url",
                "https://ci.example.org/",
            ),
            with_metadata(
                provided("deeper", TAB_KIND, "B"),
                "url",
                "https://ci.example.org/job/7",
            ),
            with_metadata(
                provided("shorter", TAB_KIND, "C"),
                "url",
                "https://ci.example.org",
            ),
            with_metadata(
                provided("case", TAB_KIND, "D"),
                "url",
                "https://CI.example.org/x",
            ),
            with_metadata(
                provided("other_name", TAB_KIND, "E"),
                "path",
                "https://ci.example.org/x",
            ),
            with_metadata(
                provided("other_kind", BROWSER_WINDOW_KIND, "F"),
                "url",
                "https://ci.example.org/x",
            ),
            with_metadata(
                with_metadata(
                    provided("second_entry", TAB_KIND, "G"),
                    "url",
                    "https://elsewhere/",
                ),
                "url",
                "https://ci.example.org/y",
            ),
        ],
    );
    let id_of = |local_id: &str| session_id(BROWSER_PROVIDER, epoch, local_id);
    for matching in ["exact", "deeper", "second_entry"] {
        assert_eq!(aliases(&registry, &id_of(matching)), ["ci"], "{matching}");
    }
    for not_matching in ["shorter", "case", "other_name", "other_kind"] {
        assert!(
            aliases(&registry, &id_of(not_matching)).is_empty(),
            "{not_matching}"
        );
    }
}

#[test]
fn an_alias_follows_a_metadata_change_at_once() {
    let (mut registry, epoch) = reporting_under(
        vec![prefix_rule("ci", TAB_KIND, "url", "https://ci/")],
        vec![with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "https://ci/1",
        )],
    );
    let id = session_id(BROWSER_PROVIDER, epoch, "t");
    assert_eq!(aliases(&registry, &id), ["ci"]);
    report(
        &mut registry,
        epoch,
        vec![changed(with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "https://docs/",
        ))],
    );
    assert!(
        aliases(&registry, &id).is_empty(),
        "{:?}",
        aliases(&registry, &id)
    );
}

#[test]
fn several_rules_give_several_aliases_in_rule_order_once_each() {
    let (registry, epoch) = reporting_under(
        vec![
            prefix_rule("work", TAB_KIND, "url", "https://"),
            prefix_rule("ci", TAB_KIND, "url", "https://ci/"),
            prefix_rule("work", TAB_KIND, "url", "https://ci/"),
        ],
        vec![with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "https://ci/1",
        )],
    );
    assert_eq!(
        aliases(&registry, &session_id(BROWSER_PROVIDER, epoch, "t")),
        ["work", "ci"]
    );
}

#[test]
fn rule_set_bounds_accept_the_bound_and_refuse_one_past_it() {
    let rule = || prefix_rule("a", TAB_KIND, "url", "x");
    assert!(AliasRuleSet::new(vec![rule(); tfiid_registry::MAXIMUM_ALIAS_RULES]).is_ok());
    assert_eq!(
        AliasRuleSet::new(vec![rule(); tfiid_registry::MAXIMUM_ALIAS_RULES + 1]),
        Err(AliasRuleError::TooManyRules)
    );
    let mut many_conditions = rule();
    many_conditions.metadata_conditions = vec![
        many_conditions.metadata_conditions[0].clone();
        tfiid_registry::MAXIMUM_CONDITIONS_PER_ALIAS_RULE + 1
    ];
    assert_eq!(
        AliasRuleSet::new(vec![many_conditions]),
        Err(AliasRuleError::TooManyConditions)
    );
}

/// The schema's `AliasNameList` holds 32 names, so one Thing matched by more
/// distinct names than that.
const ALIAS_LIST_CAPACITY: usize = 32;

fn numbered_rules(count: usize, prefix: &str) -> Vec<AliasRule> {
    (0..count)
        .map(|number| prefix_rule(&format!("{prefix}{number}"), TAB_KIND, "url", "https://"))
        .collect()
}

fn alias_bound_refusals(registry: &Registry) -> u64 {
    registry
        .counters()
        .refusals(RefusalCategory::AliasNamesPastBound)
}

#[test]
fn names_past_the_alias_list_bound_are_dropped_in_rule_order_and_counted_once_per_crossing() {
    let (mut registry, epoch) = reporting_under(
        numbered_rules(ALIAS_LIST_CAPACITY + 3, "name"),
        vec![with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "https://a/",
        )],
    );
    let id = session_id(BROWSER_PROVIDER, epoch, "t");
    let kept = aliases(&registry, &id);
    let expected: Vec<String> = (0..ALIAS_LIST_CAPACITY)
        .map(|number| format!("name{number}"))
        .collect();
    assert_eq!(kept, expected);
    assert_eq!(alias_bound_refusals(&registry), 1);

    // Reporting it again while it stays past the bound is not a new crossing.
    report(
        &mut registry,
        epoch,
        vec![changed(with_metadata(
            provided("t", TAB_KIND, "T2"),
            "url",
            "https://b/",
        ))],
    );
    assert_eq!(alias_bound_refusals(&registry), 1);

    // Leaving the bound and coming back is a second crossing.
    report(
        &mut registry,
        epoch,
        vec![changed(with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "ftp://c/",
        ))],
    );
    assert!(
        aliases(&registry, &id).is_empty(),
        "{:?}",
        aliases(&registry, &id)
    );
    report(
        &mut registry,
        epoch,
        vec![changed(with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "https://d/",
        ))],
    );
    assert_eq!(alias_bound_refusals(&registry), 2);
}

#[test]
fn exactly_the_alias_list_bound_is_not_counted_and_duplicates_do_not_count_toward_it() {
    let mut rules = numbered_rules(ALIAS_LIST_CAPACITY, "name");
    rules.extend(numbered_rules(5, "name"));
    let (registry, epoch) = reporting_under(
        rules,
        vec![with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "https://a/",
        )],
    );
    let id = session_id(BROWSER_PROVIDER, epoch, "t");
    assert_eq!(aliases(&registry, &id).len(), ALIAS_LIST_CAPACITY);
    assert_eq!(alias_bound_refusals(&registry), 0);
}

#[test]
fn rule_reloads_count_each_thing_newly_past_the_alias_list_bound() {
    let (mut registry, epoch) = reporting_under(
        numbered_rules(ALIAS_LIST_CAPACITY, "name"),
        vec![
            with_metadata(provided("one", TAB_KIND, "One"), "url", "https://a/"),
            with_metadata(provided("two", TAB_KIND, "Two"), "url", "https://b/"),
            with_metadata(provided("other", TAB_KIND, "Other"), "url", "ftp://c/"),
        ],
    );
    assert_eq!(alias_bound_refusals(&registry), 0);
    let past_bound =
        || AliasRuleSet::new(numbered_rules(ALIAS_LIST_CAPACITY + 1, "name")).expect("valid rules");
    registry.replace_alias_rules(past_bound());
    assert_eq!(alias_bound_refusals(&registry), 2, "two Things crossed");
    // Reloading the same rules crosses nothing new.
    registry.replace_alias_rules(past_bound());
    assert_eq!(alias_bound_refusals(&registry), 2);
    // Back under the bound, then past it again: both cross again.
    registry
        .replace_alias_rules(AliasRuleSet::new(numbered_rules(1, "name")).expect("valid rules"));
    assert_eq!(
        aliases(&registry, &session_id(BROWSER_PROVIDER, epoch, "one")),
        ["name0"]
    );
    registry.replace_alias_rules(past_bound());
    assert_eq!(alias_bound_refusals(&registry), 4);
    assert_eq!(
        aliases(&registry, &session_id(BROWSER_PROVIDER, epoch, "two")).len(),
        ALIAS_LIST_CAPACITY
    );
}

#[test]
fn a_thing_added_already_past_the_alias_list_bound_reports_the_refusal() {
    let (mut registry, epoch) =
        reporting_under(numbered_rules(ALIAS_LIST_CAPACITY + 1, "name"), vec![]);
    let outcome = report(
        &mut registry,
        epoch,
        vec![crate::fixtures::added(with_metadata(
            provided("t", TAB_KIND, "T"),
            "url",
            "https://a/",
        ))],
    );
    assert_eq!(
        outcome
            .refusals
            .iter()
            .map(|refusal| refusal.category)
            .collect::<Vec<_>>(),
        [RefusalCategory::AliasNamesPastBound]
    );
    assert!(
        registry
            .thing(&session_id(BROWSER_PROVIDER, epoch, "t"))
            .is_some(),
        "the Thing itself is kept"
    );
}

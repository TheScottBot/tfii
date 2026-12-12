//! The Thing id encoding: documented, reversible and injective.

use proptest::prelude::*;
use tfii_protocol::generated::{LocalId, ProviderId, SessionGrant, ThingId};
use tfiid_registry::{IdentityScope, SessionEpoch, ThingIdentity};

use crate::fixtures::{
    IDE_KINDS, IDE_PROVIDER, PROJECT_KIND, durable_id, live_ids, new_registry, open, provided,
    snapshot,
};

fn identity(provider_id: &str, scope: IdentityScope, local_id: &str) -> ThingIdentity {
    ThingIdentity {
        provider_id: provider_id.try_into().expect("provider id fits"),
        scope,
        local_id: local_id.try_into().expect("local id fits"),
    }
}

fn epoch(value: i64) -> SessionEpoch {
    SessionEpoch::new(value).expect("epoch within bounds")
}

#[test]
fn the_documented_examples_encode_exactly() {
    let session_example = identity("browser", IdentityScope::Session(epoch(3)), "tab/17");
    let durable_example = identity("jetbrains", IdentityScope::Durable, "/Users/me/StopBath");
    assert_eq!(
        session_example.encode().map(String::from),
        Ok("7:browser/s3/tab/17".to_owned())
    );
    assert_eq!(
        durable_example.encode().map(String::from),
        Ok("9:jetbrains/d//Users/me/StopBath".to_owned())
    );
}

#[test]
fn a_durable_id_omits_the_epoch_and_survives_a_new_session() {
    let mut registry = new_registry();
    let first_epoch = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    snapshot(
        &mut registry,
        first_epoch,
        vec![provided("/p/StopBath", PROJECT_KIND, "StopBath")],
    );
    let first_ids = live_ids(&registry);
    registry
        .end_session(first_epoch)
        .expect("the session is live");
    let second_epoch = open(&mut registry, IDE_PROVIDER, "GoLand", IDE_KINDS);
    snapshot(
        &mut registry,
        second_epoch,
        vec![provided("/p/StopBath", PROJECT_KIND, "StopBath")],
    );

    assert_eq!(first_ids, vec![durable_id(IDE_PROVIDER, "/p/StopBath")]);
    assert_eq!(live_ids(&registry), first_ids);
}

/// The longest value a bounded string type accepts, found by trying, so the
/// test follows the generated bound rather than repeating it.
fn longest_accepted<Accepted>(accepts: impl Fn(&str) -> Option<Accepted>) -> String {
    let mut text = String::new();
    loop {
        let longer = format!("{text}x");
        if accepts(&longer).is_none() {
            return text;
        }
        text = longer;
    }
}

/// The largest epoch the protocol's welcome can carry, found by bisection.
fn largest_epoch() -> i64 {
    let accepts = |value: i64| {
        matches!(
            SessionEpoch::new(value).map(SessionEpoch::grant),
            Some(SessionGrant::Provider(_))
        )
    };
    let (mut accepted, mut refused) = (1_i64, i64::MAX);
    while refused - accepted > 1 {
        let middle = accepted + (refused - accepted) / 2;
        if accepts(middle) {
            accepted = middle;
        } else {
            refused = middle;
        }
    }
    accepted
}

#[test]
fn the_longest_possible_id_fits_the_thing_id_bound() {
    let provider_text = longest_accepted(|text| ProviderId::try_from(text).ok());
    let local_text = longest_accepted(|text| LocalId::try_from(text).ok());
    let longest = identity(
        &provider_text,
        IdentityScope::Session(epoch(largest_epoch())),
        &local_text,
    );

    let encoded = longest.encode().expect("the longest id fits");
    assert!(ThingId::try_from(encoded.as_str()).is_ok());
    assert_eq!(ThingIdentity::decode(&encoded), Ok(longest));
}

#[test]
fn text_that_does_not_encode_back_to_itself_is_refused() {
    for malformed in [
        "07:browser/s3/x",
        "7:browser/s03/x",
        "7:browser/s0/x",
        "7:browser/s/x",
        "8:browser/s3/x",
        "6:browser/s3/x",
        "7:browser/x3/x",
        "7:browser/d3/x",
        "7:browser/s3",
        "7:browser/s3/",
        "7:browser/d/",
        "7:browser:s3/x",
        "0:/d/x",
        ":browser/d/x",
        "browser/s3/x",
        "+7:browser/s3/x",
        "7:browser/s+3/x",
        "7:browser/s99999999999999999999/x",
    ] {
        let id = ThingId::try_from(malformed).expect("fits the bound");
        assert!(
            ThingIdentity::decode(&id).is_err(),
            "{malformed} must be refused"
        );
    }
}

/// Characters that look like the encoding's own punctuation are drawn often,
/// so collisions between parts and separators are actually exercised.
fn awkward_text(maximum_characters: usize) -> impl Strategy<Value = String> {
    let character = prop_oneof![
        3 => Just(':'),
        3 => Just('/'),
        3 => Just('s'),
        3 => Just('d'),
        3 => prop::char::range('0', '9'),
        4 => any::<char>(),
    ];
    prop::collection::vec(character, 1..=maximum_characters)
        .prop_map(|characters| characters.into_iter().collect())
}

fn any_scope() -> impl Strategy<Value = IdentityScope> {
    prop_oneof![
        Just(IdentityScope::Durable),
        (1_i64..=1_000_000_000_000).prop_map(|value| IdentityScope::Session(epoch(value))),
    ]
}

fn any_identity() -> impl Strategy<Value = ThingIdentity> {
    (awkward_text(24), any_scope(), awkward_text(24))
        .prop_map(|(provider_text, scope, local_text)| identity(&provider_text, scope, &local_text))
}

proptest! {
    #[test]
    fn encoding_round_trips_whatever_characters_the_parts_contain(original in any_identity()) {
        let encoded = original.encode().expect("small parts fit");
        prop_assert_eq!(ThingIdentity::decode(&encoded), Ok(original));
    }

    #[test]
    fn distinct_identities_never_share_an_id(first in any_identity(), second in any_identity()) {
        let first_encoded = first.encode().expect("small parts fit");
        let second_encoded = second.encode().expect("small parts fit");
        prop_assert_eq!(first == second, first_encoded == second_encoded);
    }

    #[test]
    fn identities_differing_only_where_a_separator_could_hide_never_collide(
        provider_text in awkward_text(12),
        local_text in awkward_text(12),
        split in 1_usize..12,
    ) {
        // Moving characters between the provider id and the local id is the
        // collision a naive joined encoding would suffer.
        let joined: Vec<char> = provider_text.chars().chain(local_text.chars()).collect();
        prop_assume!(split < joined.len());
        let moved_provider: String = joined[..split].iter().collect();
        let moved_local: String = joined[split..].iter().collect();
        let original = identity(&provider_text, IdentityScope::Durable, &local_text);
        let moved = identity(&moved_provider, IdentityScope::Durable, &moved_local);
        prop_assume!(original != moved);
        prop_assert_ne!(original.encode(), moved.encode());
    }
    #[test]
    fn a_separator_and_scope_written_inside_a_part_never_collide(
        provider_text in awkward_text(12),
        local_text in awkward_text(12),
        scope in any_scope(),
    ) {
        // The scope's own spelling moved from the end of the provider id to
        // the start of the local id: with a plain separator both would read
        // the same.
        let scope_text = match scope {
            IdentityScope::Durable => "d".to_owned(),
            IdentityScope::Session(epoch) => format!("s{}", epoch.get()),
        };
        let in_provider = identity(&format!("{provider_text}/{scope_text}"), scope, &local_text);
        let in_local = identity(&provider_text, scope, &format!("{scope_text}/{local_text}"));
        prop_assert_ne!(in_provider.encode(), in_local.encode());
    }
}

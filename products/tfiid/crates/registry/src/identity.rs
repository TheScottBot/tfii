//! Thing ids (section 4, identity).
//!
//! # Encoding
//!
//! The registry composes every Thing id from three parts and writes it as
//!
//! ```text
//! provider-length ":" provider-id "/" scope "/" local-id
//! ```
//!
//! - `provider-length` is the number of characters (Unicode scalar values) in
//!   the provider id, in decimal without leading zeros.
//! - `scope` is `s` followed by the session epoch in decimal without leading
//!   zeros, for a kind with session continuity, or `d` alone for a durable
//!   kind, whose id omits the epoch.
//! - `local-id` is the provider's local id, verbatim, running to the end.
//!
//! For example, provider `browser`, epoch 3 and local id `tab/17` give
//! `7:browser/s3/tab/17`, and the durable local id `/Users/me/StopBath` of
//! provider `jetbrains` gives `9:jetbrains/d//Users/me/StopBath`.
//!
//! The encoding is unambiguous whatever characters the parts contain. The
//! provider id is delimited by its length rather than by a separator, so a `:`
//! or `/` inside it cannot be mistaken for one. The scope is `d`, or `s` and
//! digits only, so it ends at the first `/`. The local id is everything after,
//! so it needs no escaping. Decoding reverses each step, and refuses any text
//! that would not encode back to itself (a leading zero, an epoch of zero, a
//! length that disagrees), so each identity has exactly one spelling and the
//! encoding is injective.
//!
//! Nothing is escaped because escaping lets a part grow, and then parts that
//! are each within their own bounds could make an id past the `ThingId` bound.
//! Unescaped, the longest id the protocol's bounds allow is 407 characters (a
//! 128 character provider id, a 16 digit epoch and a 256 character local id),
//! inside the 512 character bound; a test derives this from the generated
//! types, so a change to either bound is caught.
//!
//! Consumers never take an id apart (section 4); decoding exists for the
//! registry's own use and to prove the encoding reversible.

use tfii_protocol::generated::{LocalId, ProviderId, ThingId};

use crate::session::SessionEpoch;

/// Whether an id names a Thing for one session only, or across sessions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityScope {
    /// A kind with session continuity: the id carries the session's epoch.
    Session(SessionEpoch),
    /// A durable kind: the id omits the epoch.
    Durable,
}

/// The parts a Thing id is composed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThingIdentity {
    pub provider_id: ProviderId,
    pub scope: IdentityScope,
    pub local_id: LocalId,
}

/// The composed id would not fit the `ThingId` bound. Refused, never
/// truncated, because a truncated id could name another Thing (WR13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThingIdTooLong;

/// Text that is not an id this encoding produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MalformedThingId;

impl ThingIdentity {
    /// The opaque id for these parts.
    ///
    /// # Errors
    ///
    /// When the id would not fit the `ThingId` bound.
    pub fn encode(&self) -> Result<ThingId, ThingIdTooLong> {
        compose(&self.provider_id, self.scope, &self.local_id)
    }

    /// The parts of an id this encoding produced.
    ///
    /// # Errors
    ///
    /// When the text is not exactly the encoding of some identity.
    pub fn decode(id: &ThingId) -> Result<Self, MalformedThingId> {
        let text = id.as_str();
        let (length_text, after_length) = text.split_once(LENGTH_END).ok_or(MalformedThingId)?;
        let provider_length =
            usize::try_from(parse_digits(length_text)?).map_err(|_| MalformedThingId)?;
        let provider_end = after_length
            .char_indices()
            .nth(provider_length)
            .map(|(byte_index, _)| byte_index)
            .ok_or(MalformedThingId)?;
        let (provider_text, after_provider) = after_length.split_at(provider_end);
        let after_separator = after_provider
            .strip_prefix(PART_SEPARATOR)
            .ok_or(MalformedThingId)?;
        let (scope_text, local_text) = after_separator
            .split_once(PART_SEPARATOR)
            .ok_or(MalformedThingId)?;
        let scope = if scope_text == DURABLE_SCOPE {
            IdentityScope::Durable
        } else {
            let epoch_text = scope_text
                .strip_prefix(SESSION_SCOPE)
                .ok_or(MalformedThingId)?;
            let epoch_value =
                i64::try_from(parse_digits(epoch_text)?).map_err(|_| MalformedThingId)?;
            IdentityScope::Session(SessionEpoch::new(epoch_value).ok_or(MalformedThingId)?)
        };
        let identity = Self {
            provider_id: ProviderId::try_from(provider_text).map_err(|_| MalformedThingId)?,
            scope,
            local_id: LocalId::try_from(local_text).map_err(|_| MalformedThingId)?,
        };
        // Leading zeros and a leading plus sign parse as numbers, but are not
        // what `encode` writes. Requiring the text to encode back to itself
        // gives every identity exactly one spelling.
        if identity.encode().as_ref() == Ok(id) {
            Ok(identity)
        } else {
            Err(MalformedThingId)
        }
    }
}

/// Composes an id from raw parts. Kept separate from [`ThingIdentity::encode`]
/// so the refusal of an overlong id can be tested: the protocol's own bounds
/// on the parts never let one arise.
pub(crate) fn compose(
    provider_id: &str,
    scope: IdentityScope,
    local_id: &str,
) -> Result<ThingId, ThingIdTooLong> {
    let provider_length = provider_id.chars().count();
    let scope_text = match scope {
        IdentityScope::Session(epoch) => format!("{SESSION_SCOPE}{}", epoch.get()),
        IdentityScope::Durable => DURABLE_SCOPE.to_owned(),
    };
    let composed = format!(
        "{provider_length}{LENGTH_END}{provider_id}{PART_SEPARATOR}{scope_text}{PART_SEPARATOR}{local_id}"
    );
    ThingId::try_from(composed).map_err(|_| ThingIdTooLong)
}

/// Ends the provider id's length.
const LENGTH_END: char = ':';
/// Follows the provider id, and follows the scope.
const PART_SEPARATOR: char = '/';
/// Begins the scope of a kind with session continuity, before the epoch.
const SESSION_SCOPE: &str = "s";
/// The whole scope of a durable kind.
const DURABLE_SCOPE: &str = "d";

/// A decimal number of ASCII digits only. Signs and empty text are refused.
fn parse_digits(text: &str) -> Result<u64, MalformedThingId> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(MalformedThingId);
    }
    text.parse().map_err(|_| MalformedThingId)
}

#[cfg(test)]
mod tests {
    use super::{IdentityScope, ThingIdTooLong, compose};

    #[test]
    fn an_id_that_would_not_fit_the_bound_is_refused_not_truncated() {
        let overlong_local_id = "x".repeat(600);
        assert_eq!(
            compose("browser", IdentityScope::Durable, &overlong_local_id),
            Err(ThingIdTooLong)
        );
    }
}

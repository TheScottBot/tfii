//! The tfii Thing registry (section 6): an in memory store keyed by Thing id,
//! with provider sessions and their epochs, the parent tree, alias rule
//! application, the associator, snapshot reconciliation, removal on session
//! end, focus routing and a change feed numbered in sequence.
//!
//! The registry is pure. It holds no transport, no clock and no platform code
//! (WR12), so every mutation is a method call that returns the feed changes it
//! caused, each already numbered, and the IPC layer fans them out to
//! subscribers. Nothing is kept for replay: a subscriber starts from
//! [`Registry::feed_snapshot`] and then takes changes numbered after it (datum
//! 0.17 item 10).
//!
//! Forbidden rather than denied: the registry is pure, and no reason to touch
//! memory unsafely can arise in it (section 3).
#![forbid(unsafe_code)]

mod alias;
mod associator;
mod bounds;
mod counters;
mod feed;
mod identity;
mod limits;
mod registry;
mod session;

pub use alias::{
    AliasRule, AliasRuleError, AliasRuleSet, MAXIMUM_ALIAS_RULES,
    MAXIMUM_CONDITIONS_PER_ALIAS_RULE, MetadataComparison, MetadataCondition,
};
pub use associator::Association;
pub use counters::{RefusalCategory, RegistryCounters};
pub use feed::{FeedSnapshot, SnapshotTooLarge};
pub use identity::{IdentityScope, MalformedThingId, ThingIdTooLong, ThingIdentity};
pub use limits::RegistryLimits;
pub use registry::{FocusRoute, MutationOutcome, Refusal, Registry, SessionDescription};
pub use session::{
    NotAProviderHello, ProviderSessionHello, SessionEpoch, SessionRefusal, UnknownSession,
};

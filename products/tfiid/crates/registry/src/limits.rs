//! The registry's own bounds (datum 0.10).

/// Limits the composition root supplies when it builds the registry.
///
/// There is deliberately no default: the concurrent session bound is an
/// Appendix A value owned by WE5 and the author, and the Thing bound guards
/// memory against a provider that reports without end. Both are decisions,
/// not values this crate may invent (datum 0.11, no silent default).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryLimits {
    /// Concurrent live sessions one provider id may hold. A session past it is
    /// refused (section 5). The providers operation reports at most the
    /// schema's `ProviderSummary.sessions` bound, so a value above that bound
    /// could not be reported in full.
    pub maximum_sessions_per_provider: usize,
    /// Things one session may hold at once. A Thing past it is refused and
    /// counted, never stored. While a snapshot is in progress the bound
    /// applies to the set the snapshot will leave, and the session may hold
    /// more than this, but never more than twice it, whatever the provider
    /// does (see `reconciliation`).
    pub maximum_things_per_session: usize,
}

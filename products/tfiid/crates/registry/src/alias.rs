//! Alias rules (section 4, section 15). Users never set an alias on a Thing:
//! the configuration holds rules that match Things by kind and metadata, and
//! the registry evaluates them against a Thing's current details whenever it
//! is asked. Nothing is stored per Thing, so the rules persist and the Things
//! do not (WR8), and a configuration reload takes effect at once.

use std::marker::PhantomData;

use tfii_protocol::generated::{
    AliasName, AliasNameList, Kind, MetadataName, MetadataValue, ThingDetails,
};

use crate::bounds::list_capacity;

/// The configuration file is a trust boundary (section 22), so the values it
/// yields are bounded where they are defined. These two stay in the registry,
/// since only configuration uses them; the author accepted both values on 12
/// December 2026 (B5). The alias name's own bound is the schema's `AliasName`.
pub const MAXIMUM_ALIAS_RULES: usize = 256;
/// See [`MAXIMUM_ALIAS_RULES`].
pub const MAXIMUM_CONDITIONS_PER_ALIAS_RULE: usize = 8;

/// How a metadata value is compared. Comparison is exact and case sensitive,
/// because a URL path or a file path can differ by case alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetadataComparison {
    Equals(MetadataValue),
    StartsWith(MetadataValue),
}

/// Holds when the Thing has a metadata entry with this name whose value meets
/// the comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataCondition {
    pub name: MetadataName,
    pub comparison: MetadataComparison,
}

/// Gives `alias_name` to every Thing of `kind` that meets all of
/// `metadata_conditions`. With no conditions, the kind alone decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasRule {
    pub alias_name: AliasName,
    pub kind: Kind,
    pub metadata_conditions: Vec<MetadataCondition>,
}

/// The configured rules, in configuration order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AliasRuleSet {
    rules: Vec<AliasRule>,
}

/// Why a rule set was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AliasRuleError {
    TooManyRules,
    TooManyConditions,
}

impl AliasRuleSet {
    /// # Errors
    ///
    /// When there are more than [`MAXIMUM_ALIAS_RULES`] rules, or a rule has
    /// more than [`MAXIMUM_CONDITIONS_PER_ALIAS_RULE`] conditions.
    pub fn new(rules: Vec<AliasRule>) -> Result<Self, AliasRuleError> {
        if rules.len() > MAXIMUM_ALIAS_RULES {
            return Err(AliasRuleError::TooManyRules);
        }
        if rules
            .iter()
            .any(|rule| rule.metadata_conditions.len() > MAXIMUM_CONDITIONS_PER_ALIAS_RULE)
        {
            return Err(AliasRuleError::TooManyConditions);
        }
        Ok(Self { rules })
    }

    #[must_use]
    pub fn rules(&self) -> &[AliasRule] {
        &self.rules
    }

    /// The alias names whose rules match these details, in rule order, each
    /// once, up to the `AliasNameList` bound. Names past it are dropped; the
    /// registry counts the Thing as past the bound when that first happens.
    #[must_use]
    pub fn aliases_for(&self, details: &ThingDetails) -> AliasNameList {
        let kept = self
            .matching_names(details)
            .into_iter()
            .take(alias_list_capacity())
            .cloned()
            .collect();
        // Never more than the capacity, taken just above, so this always holds
        // a list; the empty fallback only keeps the function total.
        AliasNameList::new(kept).unwrap_or_default()
    }

    /// Whether these details match more distinct names than one list holds.
    pub(crate) fn passes_list_bound(&self, details: &ThingDetails) -> bool {
        self.matching_names(details).len() > alias_list_capacity()
    }

    /// Every distinct name whose rule matches, in rule order.
    fn matching_names(&self, details: &ThingDetails) -> Vec<&AliasName> {
        let mut names: Vec<&AliasName> = Vec::new();
        for rule in &self.rules {
            if rule.matches(details) && !names.contains(&&rule.alias_name) {
                names.push(&rule.alias_name);
            }
        }
        names
    }
}

fn alias_list_capacity() -> usize {
    list_capacity(PhantomData::<AliasNameList>)
}

impl AliasRule {
    fn matches(&self, details: &ThingDetails) -> bool {
        details.kind == self.kind
            && self
                .metadata_conditions
                .iter()
                .all(|condition| condition.holds(details))
    }
}

impl MetadataCondition {
    fn holds(&self, details: &ThingDetails) -> bool {
        details
            .metadata
            .iter()
            .flat_map(|entries| entries.iter())
            .any(|entry| {
                entry.name == self.name
                    && match &self.comparison {
                        MetadataComparison::Equals(expected) => entry.value == *expected,
                        MetadataComparison::StartsWith(prefix) => {
                            entry.value.starts_with(prefix.as_str())
                        }
                    }
            })
    }
}

//! Ranking (section 7, decisions D2 and D4): field weights, the recency
//! bonus, and the order of results with its tie breaks. The crate
//! documentation states the order; this module is where it is applied.

use std::cmp::Ordering;

use crate::index::{RecencyMode, RecencyRank};

/// A field a term can match, highest weight first (section 7, D2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MatchedField {
    Title,
    Alias,
    SearchableMetadata,
    ApplicationName,
    ParentTitle,
}

impl MatchedField {
    /// How much a matcher score in this field counts. The values are
    /// experiment 6's 8, 6, 3 and 2, with parent titles below them at 1 (D2).
    /// Weights order fields within a rank tier; the tier itself, not a weight,
    /// is what keeps parent only matches below own matches.
    pub(crate) const fn weight(self) -> u64 {
        match self {
            Self::Title => 8,
            Self::Alias => 6,
            Self::SearchableMetadata => 3,
            Self::ApplicationName => 2,
            Self::ParentTitle => 1,
        }
    }

    pub(crate) fn weighted(self, matcher_score: u16) -> u64 {
        u64::from(matcher_score) * self.weight()
    }
}

/// How many of the most recently focused Things get a bonus when recency is
/// on. Beyond these, focus history is too old to say much about intent.
pub(crate) const RECENCY_BONUS_RANKS: u32 = 10;

/// The bonus per rank inside [`RECENCY_BONUS_RANKS`], in percent of the
/// match score: the most recent Thing scores half as much again, the tenth
/// five percent more. A percentage rather than a fixed amount, so recency
/// reorders similar matches without lifting a poor match over a good one.
pub(crate) const RECENCY_BONUS_PERCENT_PER_RANK: u64 = 5;

/// The match score with the recency bonus applied when recency is on.
pub(crate) fn recency_adjusted(score: u64, recency: Option<RecencyRank>, mode: RecencyMode) -> u64 {
    match (mode, recency) {
        (RecencyMode::On, Some(RecencyRank(rank))) if rank < RECENCY_BONUS_RANKS => {
            let bonus_percent =
                u64::from(RECENCY_BONUS_RANKS - rank) * RECENCY_BONUS_PERCENT_PER_RANK;
            score.saturating_mul(100 + bonus_percent) / 100
        }
        _ => score,
    }
}

/// What the order of one candidate depends on.
pub(crate) struct RankingKey<'entry> {
    /// Terms this candidate matched only through a parent's title. Fewer is
    /// better, and it is compared first, so an own match always ranks above a
    /// parent only match (D2).
    pub(crate) parent_only_terms: u32,
    /// The weighted match score, recency adjusted when recency is on.
    pub(crate) score: u64,
    pub(crate) recency: Option<RecencyRank>,
    pub(crate) title_character_count: usize,
    pub(crate) folded_title: &'entry str,
    pub(crate) id: &'entry str,
}

/// The order of results, best first. Total, because ids are unique, so the
/// order never depends on the order Things were supplied in.
pub(crate) fn compare(
    first: &RankingKey<'_>,
    second: &RankingKey<'_>,
    mode: RecencyMode,
) -> Ordering {
    first
        .parent_only_terms
        .cmp(&second.parent_only_terms)
        .then_with(|| second.score.cmp(&first.score))
        .then_with(|| match mode {
            RecencyMode::On => compare_recency(first.recency, second.recency),
            RecencyMode::Off => Ordering::Equal,
        })
        .then_with(|| {
            first
                .title_character_count
                .cmp(&second.title_character_count)
        })
        .then_with(|| first.folded_title.cmp(second.folded_title))
        .then_with(|| first.id.cmp(second.id))
}

/// More recent first; never focused last.
fn compare_recency(first: Option<RecencyRank>, second: Option<RecencyRank>) -> Ordering {
    match (first, second) {
        (Some(first_rank), Some(second_rank)) => first_rank.cmp(&second_rank),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

#[cfg(test)]
mod tests {
    use super::{RecencyMode, RecencyRank, recency_adjusted};

    #[test]
    fn recency_adds_half_for_the_most_recent_and_nothing_past_the_tenth() {
        assert_eq!(
            recency_adjusted(1_000, Some(RecencyRank(0)), RecencyMode::On),
            1_500
        );
        assert_eq!(
            recency_adjusted(1_000, Some(RecencyRank(9)), RecencyMode::On),
            1_050
        );
        assert_eq!(
            recency_adjusted(1_000, Some(RecencyRank(10)), RecencyMode::On),
            1_000
        );
        assert_eq!(recency_adjusted(1_000, None, RecencyMode::On), 1_000);
        assert_eq!(
            recency_adjusted(1_000, Some(RecencyRank(0)), RecencyMode::Off),
            1_000
        );
    }
}

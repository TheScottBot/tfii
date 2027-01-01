//! The search index: what the caller supplies, how it is checked, and the
//! search itself.

use std::collections::HashMap;
use std::fmt;

use frizbee::{CaseMatching, Config, Matcher, Pattern, PatternConfig, SortStrategy};
use tfii_protocol::generated::{
    AliasNameList, ContextLine, SearchResult, Thing, ThingId, ThingsSearchParams,
};

use crate::context::{
    KindLabels, Neighbours, SiblingPlace, context_text, label_for_kind, positioned_context_text,
};
use crate::format_characters::without_format_characters;
use crate::grammar::{Filter, FilterFieldName, ParsedQuery, QueryRefusal, parse_query};
use crate::ranking::{MatchedField, RankingKey, compare, recency_adjusted};

/// The deepest chain of parents the index follows. Parents form a tree
/// (section 4), and a chain deeper than this is cut there and reported as a
/// [`ThingProblem`], because only a broken tree produces one.
pub const MAX_PARENT_DEPTH: usize = 64;

/// How recently the user focused a Thing, as observed by the daemon in its own
/// lifetime (section 7, WR8): 0 is the most recent. A Thing never focused has
/// no rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RecencyRank(pub u32);

/// Whether recency changes the order of results (section 7: off or on in
/// configuration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecencyMode {
    Off,
    On,
}

/// One Thing to index, with what the registry and the daemon know about it.
#[derive(Debug, Clone)]
pub struct IndexedThing {
    pub thing: Thing,
    /// Alias names the registry's alias rules gave this Thing, bounded in
    /// count and length by the protocol's own `AliasNameList`, so an
    /// oversized set cannot reach search.
    pub alias_names: AliasNameList,
    /// How recently it was focused, if it was.
    pub recency: Option<RecencyRank>,
}

/// Two Things the associator found to be one real object (section 4), to be
/// shown once (WD7): the generic Thing, such as a browser window from the
/// window provider, is collapsed into the richer one, such as the browser
/// bridge's window that holds the tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollapsedAssociation {
    pub generic: ThingId,
    pub richer: ThingId,
}

/// Everything an index is built from.
#[derive(Debug, Clone, Default)]
pub struct IndexInput {
    pub things: Vec<IndexedThing>,
    pub collapsed: Vec<CollapsedAssociation>,
    pub kind_labels: KindLabels,
}

/// Why an index could not be built. Each makes the input as a whole
/// inconsistent, so it is refused rather than repaired (datum 0.15). A fault
/// confined to one Thing is a [`ThingProblem`] instead, and never refuses the
/// index (WR10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexRefusal {
    /// Two Things with one id.
    DuplicateThingId { thing: ThingId },
    /// A Thing that is its own ancestor.
    ParentCycle { thing: ThingId },
    /// An association naming a Thing the index was not given.
    AssociationNamesUnknownThing { thing: ThingId },
    /// An association of a Thing with itself, a generic Thing collapsed into
    /// more than one richer Thing, a richer Thing with more than one generic
    /// Thing, or a Thing that is both generic and richer.
    AmbiguousAssociation { thing: ThingId },
    /// More Things than the matcher can number.
    TooManyThings,
    /// A context line past the protocol bound. Unreachable while the parts'
    /// bounds hold, and reported rather than cut if they ever do not.
    ContextLineTooLong { thing: ThingId },
}

impl fmt::Display for IndexRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateThingId { thing } => {
                write!(formatter, "two Things share the id {}", thing.as_str())
            }
            Self::ParentCycle { thing } => {
                write!(formatter, "{} is its own ancestor", thing.as_str())
            }
            Self::AssociationNamesUnknownThing { thing } => write!(
                formatter,
                "an association names {}, which is not in the index",
                thing.as_str()
            ),
            Self::AmbiguousAssociation { thing } => write!(
                formatter,
                "the associations of {} are ambiguous",
                thing.as_str()
            ),
            Self::TooManyThings => write!(formatter, "more Things than the matcher can number"),
            Self::ContextLineTooLong { thing } => write!(
                formatter,
                "the context line of {} is longer than the protocol allows",
                thing.as_str()
            ),
        }
    }
}

impl std::error::Error for IndexRefusal {}

/// A fault in one Thing that leaves the rest of the index whole (WR10): one bad
/// Thing never disables search for every Thing. The index keeps the Thing,
/// leaves out only what is faulty, and reports each problem here, so it is
/// counted rather than silent (datum 0.15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThingProblem {
    /// A chain of parents deeper than [`MAX_PARENT_DEPTH`]: the chain is cut
    /// after that many ancestors.
    ParentChainCut { thing: ThingId },
}

impl ThingProblem {
    /// A stable name for the problem's category, for counting problems by
    /// reason without logging the Thing (datum 0.15).
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::ParentChainCut { .. } => "parent_chain_cut",
        }
    }
}

impl fmt::Display for ThingProblem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ParentChainCut { thing } => write!(
                formatter,
                "{} has more than {MAX_PARENT_DEPTH} ancestors, so its chain is cut there",
                thing.as_str()
            ),
        }
    }
}

impl IndexRefusal {
    /// A stable name for the refusal's category, for counting refusals by
    /// reason (datum 0.15).
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::DuplicateThingId { .. } => "duplicate_thing_id",
            Self::ParentCycle { .. } => "parent_cycle",
            Self::AssociationNamesUnknownThing { .. } => "association_names_unknown_thing",
            Self::AmbiguousAssociation { .. } => "ambiguous_association",
            Self::TooManyThings => "too_many_things",
            Self::ContextLineTooLong { .. } => "context_line_too_long",
        }
    }
}

/// The in memory index search runs against (section 7: never asking providers
/// at query time). Built whole from a snapshot of the registry; cheap enough to
/// rebuild on each change at the Appendix A scale.
#[derive(Debug, Clone)]
pub struct SearchIndex {
    entries: Vec<Entry>,
    thing_problems: Vec<ThingProblem>,
    /// One per entry, in entry order, so a matcher index is an entry index.
    /// Kept per entry, collapsed ones included, because descendants match
    /// their parents' titles.
    title_haystacks: Vec<String>,
    /// A collapsed generic Thing's title, owned by the richer Thing, matched
    /// as a title so collapsing loses nothing a search could find (WD7).
    collapsed_title_haystacks: OwnedHaystacks,
    application_haystacks: OwnedHaystacks,
    alias_haystacks: OwnedHaystacks,
    metadata_haystacks: OwnedHaystacks,
}

#[derive(Debug, Clone)]
struct Entry {
    thing: Thing,
    recency: Option<RecencyRank>,
    /// Entry positions of the ancestors, nearest first.
    ancestors: Vec<usize>,
    context: ContextLine,
    /// A generic Thing collapsed into a richer one, never a result itself.
    collapsed: bool,
    /// Of the title the Thing is shown by, for the tie breaks.
    title_character_count: usize,
    /// The title the Thing is shown by, lower case, for the tie breaks.
    folded_title: String,
    folded_application_name: String,
    folded_bundle_identifier: String,
}

/// Haystacks that each belong to an entry, for fields a Thing may have none
/// or many of.
#[derive(Debug, Clone, Default)]
struct OwnedHaystacks {
    texts: Vec<String>,
    owners: Vec<usize>,
}

impl OwnedHaystacks {
    fn push(&mut self, text: &str, owner: usize) {
        self.texts.push(without_format_characters(text));
        self.owners.push(owner);
    }
}

/// One Thing still in the running for a query.
struct Candidate {
    entry_position: usize,
    parent_only_terms: u32,
    score: u64,
}

impl SearchIndex {
    /// Builds an index.
    ///
    /// # Errors
    ///
    /// An [`IndexRefusal`] for the first fault found in the input.
    pub fn build(input: IndexInput) -> Result<Self, IndexRefusal> {
        let IndexInput {
            things,
            collapsed,
            kind_labels,
        } = input;
        if u32::try_from(things.len()).is_err() {
            return Err(IndexRefusal::TooManyThings);
        }
        let mut positions_by_id: HashMap<String, usize> = HashMap::with_capacity(things.len());
        for (position, indexed) in things.iter().enumerate() {
            let id = indexed.thing.id.to_string();
            if positions_by_id.insert(id, position).is_some() {
                return Err(IndexRefusal::DuplicateThingId {
                    thing: indexed.thing.id.clone(),
                });
            }
        }
        let collapsed_into = resolve_associations(&collapsed, &positions_by_id, things.len())?;
        let (collapsed_title_haystacks, display_titles) = shown_titles(&things, &collapsed_into);
        let neighbours = neighbours_of(&things, &collapsed_into, &display_titles);
        let mut entries = Vec::with_capacity(things.len());
        let mut thing_problems = Vec::new();
        let mut alias_haystacks = OwnedHaystacks::default();
        let mut metadata_haystacks = OwnedHaystacks::default();
        let mut application_haystacks = OwnedHaystacks::default();
        // The title each Thing is shown by, as the matcher sees it.
        let matched_titles: Vec<String> = display_titles
            .iter()
            .map(|title| without_format_characters(title))
            .collect();
        for (position, indexed) in things.iter().enumerate() {
            let (ancestors, chain_was_cut) = ancestors_of(position, &things, &positions_by_id)?;
            if chain_was_cut {
                thing_problems.push(ThingProblem::ParentChainCut {
                    thing: indexed.thing.id.clone(),
                });
            }
            let details = &indexed.thing.details;
            // A collapsed generic Thing's matchable fields count for the richer
            // Thing, at the same weights, so collapsing loses nothing a search
            // could find it by (WD7).
            let field_owner = collapsed_into[position].unwrap_or(position);
            let kind_label = label_for_kind(&details.kind, &kind_labels);
            let context_line = if let Some(neighbours) = neighbours[position] {
                positioned_context_text(
                    details.application.display_name.as_str(),
                    &kind_label,
                    neighbours,
                )
            } else {
                let parent_titles: Vec<&str> = ancestors
                    .iter()
                    .map(|ancestor| display_titles[*ancestor])
                    .collect();
                context_text(
                    details.application.display_name.as_str(),
                    &parent_titles,
                    &kind_label,
                )
            };
            let context = ContextLine::try_from(context_line).map_err(|_| {
                IndexRefusal::ContextLineTooLong {
                    thing: indexed.thing.id.clone(),
                }
            })?;
            for alias_name in indexed.alias_names.iter() {
                alias_haystacks.push(alias_name, field_owner);
            }
            for entry in details.metadata.iter().flat_map(|metadata| metadata.iter()) {
                if entry.searchable {
                    metadata_haystacks.push(entry.value.as_str(), field_owner);
                }
            }
            application_haystacks.push(details.application.display_name.as_str(), field_owner);
            entries.push(Entry {
                recency: indexed.recency,
                ancestors,
                context,
                collapsed: collapsed_into[position].is_some(),
                title_character_count: matched_titles[position].chars().count(),
                folded_title: matched_titles[position].to_lowercase(),
                folded_application_name: folded(details.application.display_name.as_str()),
                folded_bundle_identifier: folded(details.application.bundle_identifier.as_str()),
                thing: indexed.thing.clone(),
            });
        }
        merge_collapsed_recency(&mut entries, &collapsed_into);
        let title_haystacks = entries
            .iter()
            .map(|entry| without_format_characters(entry.thing.details.title.as_str()))
            .collect();
        Ok(Self {
            entries,
            thing_problems,
            title_haystacks,
            collapsed_title_haystacks,
            application_haystacks,
            alias_haystacks,
            metadata_haystacks,
        })
    }

    /// The per Thing problems found while building, in the order the Things
    /// were supplied.
    #[must_use]
    pub fn thing_problems(&self) -> &[ThingProblem] {
        &self.thing_problems
    }

    /// How many Things the index holds, collapsed ones included.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the index holds no Things.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Searches: at most `params.limit` results, best first, each an existing
    /// Thing with its context line.
    ///
    /// # Errors
    ///
    /// A [`QueryRefusal`] when the query breaks the grammar.
    pub fn search(
        &self,
        params: &ThingsSearchParams,
        recency: RecencyMode,
    ) -> Result<Vec<SearchResult>, QueryRefusal> {
        let query = parse_query(params.query.as_str())?;
        // The limit's type bounds it to 1 to 200. Were it ever past what a
        // usize holds, every candidate fits within it, so saturating is exact
        // and can never turn a limit into 0.
        let limit = usize::try_from(params.limit.get().unsigned_abs()).unwrap_or(usize::MAX);
        Ok(self.search_parsed(&query, limit, recency))
    }

    /// The Things `query` matches, in no order and with no limit: exactly
    /// those a search for it would return were its limit past every Thing.
    /// A filtered subscription holds these (section 6, revision 22). A
    /// collapsed generic Thing is never one, as it is never a result.
    #[must_use]
    pub fn matching_things(&self, query: &ParsedQuery) -> Vec<ThingId> {
        self.candidates(query, RecencyMode::Off)
            .into_iter()
            .map(|candidate| self.entries[candidate.entry_position].thing.id.clone())
            .collect()
    }

    fn search_parsed(
        &self,
        query: &ParsedQuery,
        limit: usize,
        recency: RecencyMode,
    ) -> Vec<SearchResult> {
        let mut candidates = self.candidates(query, recency);
        let order = |first: &Candidate, second: &Candidate| {
            compare(&self.ranking_key(first), &self.ranking_key(second), recency)
        };
        if limit == 0 {
            return Vec::new();
        }
        if candidates.len() > limit {
            candidates.select_nth_unstable_by(limit - 1, order);
            candidates.truncate(limit);
        }
        candidates.sort_unstable_by(order);
        candidates
            .into_iter()
            .map(|candidate| {
                let entry = &self.entries[candidate.entry_position];
                SearchResult {
                    context: entry.context.clone(),
                    thing: entry.thing.clone(),
                }
            })
            .collect()
    }

    /// Every Thing the query matches, unordered, with its ranking facts.
    fn candidates(&self, query: &ParsedQuery, recency: RecencyMode) -> Vec<Candidate> {
        let filters = FoldedFilters::new(query.filters());
        let entry_count = self.entries.len();
        let mut still_matching: Vec<bool> = self
            .entries
            .iter()
            .map(|entry| !entry.collapsed && filters.admit(entry))
            .collect();
        let mut scores = vec![0_u64; entry_count];
        let mut parent_only_terms = vec![0_u32; entry_count];
        let matcher_config = matcher_config();
        for term in query.terms() {
            let mut matcher = Matcher::new(
                Pattern::new(term, PatternConfig::default()),
                &matcher_config,
            );
            let term_scores = self.score_term(&mut matcher);
            for (position, is_matching) in still_matching.iter_mut().enumerate() {
                if !*is_matching {
                    continue;
                }
                if let Some(own_score) = term_scores.own[position] {
                    scores[position] += own_score;
                    continue;
                }
                let best_parent_score = self.entries[position]
                    .ancestors
                    .iter()
                    .filter_map(|ancestor| term_scores.title[*ancestor])
                    .max();
                match best_parent_score {
                    Some(parent_score) => {
                        scores[position] += MatchedField::ParentTitle.weighted(parent_score);
                        parent_only_terms[position] += 1;
                    }
                    None => *is_matching = false,
                }
            }
        }
        still_matching
            .iter()
            .enumerate()
            .filter(|(_, is_matching)| **is_matching)
            .map(|(position, _)| Candidate {
                entry_position: position,
                parent_only_terms: parent_only_terms[position],
                score: recency_adjusted(scores[position], self.entries[position].recency, recency),
            })
            .collect()
    }

    fn ranking_key(&self, candidate: &Candidate) -> RankingKey<'_> {
        let entry = &self.entries[candidate.entry_position];
        RankingKey {
            parent_only_terms: candidate.parent_only_terms,
            score: candidate.score,
            recency: entry.recency,
            title_character_count: entry.title_character_count,
            folded_title: &entry.folded_title,
            id: entry.thing.id.as_str(),
        }
    }

    /// Matches one term against every field of every entry.
    fn score_term(&self, matcher: &mut Matcher) -> TermScores {
        let entry_count = self.entries.len();
        let mut title = vec![None; entry_count];
        for found in matcher.match_list(&self.title_haystacks) {
            keep_best(&mut title[found.index as usize], found.score);
        }
        for found in matcher.match_list(&self.collapsed_title_haystacks.texts) {
            let owner = self.collapsed_title_haystacks.owners[found.index as usize];
            keep_best(&mut title[owner], found.score);
        }
        let mut own: Vec<Option<u64>> = title
            .iter()
            .map(|score| score.map(|raw_score| MatchedField::Title.weighted(raw_score)))
            .collect();
        for (haystacks, field) in [
            (&self.alias_haystacks, MatchedField::Alias),
            (&self.metadata_haystacks, MatchedField::SearchableMetadata),
            (&self.application_haystacks, MatchedField::ApplicationName),
        ] {
            for found in matcher.match_list(&haystacks.texts) {
                let owner = haystacks.owners[found.index as usize];
                keep_best(&mut own[owner], field.weighted(found.score));
            }
        }
        TermScores { title, own }
    }
}

/// One term's scores per entry.
struct TermScores {
    /// The raw matcher score of the entry's title, including a collapsed
    /// generic Thing's title, for parent matching by descendants.
    title: Vec<Option<u16>>,
    /// The best weighted score over the entry's own fields.
    own: Vec<Option<u64>>,
}

fn keep_best<Score: Ord + Copy>(best: &mut Option<Score>, candidate: Score) {
    if best.is_none_or(|current| candidate > current) {
        *best = Some(candidate);
    }
}

/// The matcher's settings (WD8, D4). Typos are off, so every character of a
/// term must appear in order; case is ignored, with frizbee's bonus for
/// matching case still ordering exact case first; results come back in index
/// order, because ranking, not the matcher, sorts them.
fn matcher_config() -> Config {
    Config::default()
        .max_typos(Some(0))
        .casing(CaseMatching::Ignore)
        .sort(SortStrategy::IndexAsc)
}

/// A field as an `app:` filter compares it.
fn folded(text: &str) -> String {
    without_format_characters(text).to_lowercase()
}

/// A query's filters with their values folded once per search.
struct FoldedFilters<'query> {
    kinds: Vec<&'query str>,
    folded_applications: Vec<String>,
    providers: Vec<&'query str>,
}

impl<'query> FoldedFilters<'query> {
    fn new(filters: &'query [Filter]) -> Self {
        let values_of = |wanted: FilterFieldName| {
            filters
                .iter()
                .filter(move |filter| filter.field == wanted)
                .map(|filter| filter.value.as_str())
        };
        Self {
            kinds: values_of(FilterFieldName::Kind).collect(),
            folded_applications: values_of(FilterFieldName::Application)
                .map(str::to_lowercase)
                .collect(),
            providers: values_of(FilterFieldName::Provider).collect(),
        }
    }

    /// Filters on one field admit a Thing that equals any of their values;
    /// filters on different fields must all admit it.
    fn admit(&self, entry: &Entry) -> bool {
        let kind = entry.thing.details.kind.as_str();
        let admits_kind =
            self.kinds.is_empty() || self.kinds.iter().any(|wanted| kind_is_within(kind, wanted));
        let admits_application = self.folded_applications.is_empty()
            || self.folded_applications.iter().any(|wanted| {
                *wanted == entry.folded_application_name
                    || *wanted == entry.folded_bundle_identifier
            });
        let admits_provider = self.providers.is_empty()
            || self
                .providers
                .iter()
                .any(|wanted| *wanted == entry.thing.provider.as_str());
        admits_kind && admits_application && admits_provider
    }
}

/// A kind is within a filter value when it is the value, or sits in the
/// value's namespace: `browser.tab` is within `browser`, and `browsers.tab`
/// is not.
fn kind_is_within(kind: &str, wanted: &str) -> bool {
    kind.strip_prefix(wanted)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The collapsed generic Things' titles, each owned by its richer Thing, and
/// the title each Thing is shown by, in its descendants' context lines and in
/// the tie breaks: its own, or, when its own is blank, that of the generic
/// Thing collapsed into it, which for a browser window is the window title the
/// user sees.
fn shown_titles<'things>(
    things: &'things [IndexedThing],
    collapsed_into: &[Option<usize>],
) -> (OwnedHaystacks, Vec<&'things str>) {
    let mut collapsed_title_haystacks = OwnedHaystacks::default();
    let mut generic_title_by_richer: Vec<Option<&str>> = vec![None; things.len()];
    for (generic_position, richer_position) in collapsed_into.iter().enumerate() {
        if let Some(richer_position) = *richer_position {
            let generic_title = things[generic_position].thing.details.title.as_str();
            collapsed_title_haystacks.push(generic_title, richer_position);
            generic_title_by_richer[richer_position] = Some(generic_title);
        }
    }
    let display_titles = things
        .iter()
        .zip(generic_title_by_richer)
        .map(|(indexed, generic_title)| {
            let own_title = indexed.thing.details.title.as_str();
            match generic_title {
                Some(generic_title) if own_title.trim().is_empty() => generic_title,
                _ => own_title,
            }
        })
        .collect();
    (collapsed_title_haystacks, display_titles)
}

/// The provider id and parent id that siblings share.
type SiblingGroup<'things> = (&'things str, &'things str);

/// A sibling's position, its id, and its entry.
type PlacedSibling<'things> = (i64, &'things str, usize);

/// For each Thing with a position and a parent, its place among its siblings
/// and the shown titles of the nearest; `None` for every other Thing, whose
/// context line names its parents instead (section 7). Siblings are the
/// Things with the same provider and the same parent that have a position.
/// The registry links a parent only from within the child's own session, so
/// siblings always share a provider session. They are ordered by position,
/// then by id, so equal positions still give one order; gaps are allowed, so
/// a sibling the provider never reported, such as an excluded or private tab,
/// is passed over and the nearest reported one named. A collapsed generic
/// Thing is never a result, so it is never named as a neighbour nor counted.
///
/// The place is the Thing's rank from 1 in that order, and the total the
/// number of siblings held, itself included; a sibling with a blank title
/// counts though it is not named. Neither is taken from the raw positions,
/// whose gaps would reveal that a private or excluded tab was withheld, so
/// both may differ from the application's own count. A Thing alone in its
/// group has no place.
fn neighbours_of<'things>(
    things: &[IndexedThing],
    collapsed_into: &[Option<usize>],
    display_titles: &[&'things str],
) -> Vec<Option<Neighbours<'things>>> {
    let mut siblings: HashMap<SiblingGroup<'_>, Vec<PlacedSibling<'_>>> = HashMap::new();
    for (entry, indexed) in things.iter().enumerate() {
        let thing = &indexed.thing;
        if collapsed_into[entry].is_some() {
            continue;
        }
        if let (Some(parent), Some(place)) = (&thing.parent, thing.details.position) {
            siblings
                .entry((thing.provider.as_str(), parent.as_str()))
                .or_default()
                .push((place.get(), thing.id.as_str(), entry));
        }
    }
    let mut neighbours = vec![None; things.len()];
    for group in siblings.values_mut() {
        // Ids are unique, so the order is total.
        group.sort_unstable();
        let title_at = |index: Option<usize>| {
            index
                .and_then(|index| group.get(index))
                .map(|&(_, _, entry)| display_titles[entry])
        };
        let total = group.len();
        for (index, &(_, _, entry)) in group.iter().enumerate() {
            neighbours[entry] = Some(Neighbours {
                place: (total > 1).then_some(SiblingPlace {
                    rank: index + 1,
                    total,
                }),
                left: title_at(index.checked_sub(1)),
                right: title_at(index.checked_add(1)),
            });
        }
    }
    neighbours
}

/// The pair is one object, so the richer Thing was focused as recently as
/// either of them was.
fn merge_collapsed_recency(entries: &mut [Entry], collapsed_into: &[Option<usize>]) {
    for (generic_position, richer_position) in collapsed_into.iter().enumerate() {
        if let Some(richer_position) = *richer_position {
            let generic_recency = entries[generic_position].recency;
            let richer_recency = &mut entries[richer_position].recency;
            *richer_recency = more_recent(*richer_recency, generic_recency);
        }
    }
}

/// The more recent of two ranks; a rank beats none.
fn more_recent(first: Option<RecencyRank>, second: Option<RecencyRank>) -> Option<RecencyRank> {
    match (first, second) {
        (Some(first_rank), Some(second_rank)) => Some(first_rank.min(second_rank)),
        (Some(rank), None) | (None, Some(rank)) => Some(rank),
        (None, None) => None,
    }
}

/// For each entry, the entry it is collapsed into, if any. The associator
/// associates only on an unambiguous match (section 4), so anything else here
/// is a fault and refused.
fn resolve_associations(
    collapsed: &[CollapsedAssociation],
    positions_by_id: &HashMap<String, usize>,
    entry_count: usize,
) -> Result<Vec<Option<usize>>, IndexRefusal> {
    let position_of = |id: &ThingId| {
        positions_by_id
            .get(id.as_str())
            .copied()
            .ok_or_else(|| IndexRefusal::AssociationNamesUnknownThing { thing: id.clone() })
    };
    let mut collapsed_into = vec![None; entry_count];
    let mut is_richer = vec![false; entry_count];
    for association in collapsed {
        let generic_position = position_of(&association.generic)?;
        let richer_position = position_of(&association.richer)?;
        let ambiguous = IndexRefusal::AmbiguousAssociation {
            thing: association.generic.clone(),
        };
        // A richer Thing with two generics would take its shown title from
        // whichever came first, so the association is not unambiguous.
        if generic_position == richer_position
            || collapsed_into[generic_position].is_some()
            || is_richer[richer_position]
        {
            return Err(ambiguous);
        }
        collapsed_into[generic_position] = Some(richer_position);
        is_richer[richer_position] = true;
    }
    let is_both =
        (0..entry_count).any(|position| is_richer[position] && collapsed_into[position].is_some());
    if is_both {
        let thing = collapsed
            .iter()
            .find(|association| {
                positions_by_id
                    .get(association.generic.as_str())
                    .is_some_and(|position| is_richer[*position])
            })
            .map_or_else(
                || collapsed[0].generic.clone(),
                |association| association.generic.clone(),
            );
        return Err(IndexRefusal::AmbiguousAssociation { thing });
    }
    Ok(collapsed_into)
}

/// The entry positions of a Thing's ancestors, nearest first, and whether the
/// chain was cut at [`MAX_PARENT_DEPTH`]. A parent the index was not given ends
/// the chain: the Thing is kept without it (section 4). A cycle is refused,
/// because it makes the whole tree inconsistent; a cycle longer than the depth
/// bound is cut and reported for each Thing on it instead.
fn ancestors_of(
    position: usize,
    things: &[IndexedThing],
    positions_by_id: &HashMap<String, usize>,
) -> Result<(Vec<usize>, bool), IndexRefusal> {
    let thing_id = &things[position].thing.id;
    let mut ancestors = Vec::new();
    let mut current = position;
    while let Some(parent_position) = things[current]
        .thing
        .parent
        .as_ref()
        .and_then(|parent_id| positions_by_id.get(parent_id.as_str()).copied())
    {
        // Depth first, so the bound alone decides between cut and refused: a
        // cycle is refused only when it closes within the bound.
        if ancestors.len() == MAX_PARENT_DEPTH {
            return Ok((ancestors, true));
        }
        if parent_position == position || ancestors.contains(&parent_position) {
            return Err(IndexRefusal::ParentCycle {
                thing: thing_id.clone(),
            });
        }
        ancestors.push(parent_position);
        current = parent_position;
    }
    Ok((ancestors, false))
}

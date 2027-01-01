//! tfii search (section 7, WE4): the index, the matcher, the query grammar,
//! ranking and context lines. Pure: no platform, transport or registry code,
//! and no dependency on the registry crate. The caller hands it protocol
//! Things with their parent ids, each Thing's alias names (the registry
//! applies alias rules) and an optional recency rank (the daemon observes
//! focus), and gets protocol `SearchResult` values back.
//!
//! Forbidden rather than denied: search is pure, and no reason to touch memory
//! unsafely can arise in it (section 3).
//!
//! # Query grammar
//!
//! Consumers pass the user's raw text; [`parse_query`] is the only parser.
//!
//! ```text
//! query        = blank* [ element *( blank+ element ) ] blank*
//! element      = filter | term
//! filter       = field ":" ( quoted | bare-value )
//! field        = "kind" | "app" | "provider"
//! term         = quoted | bare-term
//! quoted       = DQUOTE 1*( any character except DQUOTE ) DQUOTE
//! bare-value   = 1*( any character except blank and DQUOTE )
//! bare-term    = 1*( any character except blank, DQUOTE and ":" )
//! blank        = any white space character
//! ```
//!
//! - The text is at most the protocol's `Query` bound of 512 characters,
//!   checked first.
//! - A control character that is not white space is refused anywhere, even
//!   inside quotation marks.
//! - A word holding a colon is a filter. The field is the text before the
//!   first colon and must be one of the three names exactly, in lower case;
//!   anything else is refused, so `https://example.org` is refused rather than
//!   searched for. Quote text to search for a colon: `"https://example.org"`.
//! - A filter's value is everything after the first colon (`kind:a:b` has the
//!   value `a:b`), or quoted text directly after the colon. An empty value is
//!   refused.
//! - A quotation mark is allowed only at the start of a word or directly after
//!   a filter's colon, and the closing mark must be followed by a blank or the
//!   end. Quoted text cannot hold a quotation mark, has no escapes, and may not
//!   be empty.
//! - At most [`grammar::MAX_TERMS`] terms and [`grammar::MAX_FILTERS`]
//!   filters.
//! - Characters with meaning to other matchers, such as `!`, `^`, `$` and `'`,
//!   are ordinary characters here.
//!
//! Every refusal is a [`QueryRefusal`] naming the first rule broken, with a
//! category for counting and a bounded `Detail` for the error reply. Text is
//! never reinterpreted to make it acceptable.
//!
//! Filters: `kind:` admits a Thing whose kind is the value or sits in the
//! value's dot separated namespace (`kind:browser` admits `browser.tab`),
//! compared exactly. `app:` admits a Thing whose application display name or
//! bundle identifier equals the value, ignoring case. `provider:` admits a
//! Thing whose provider id is the value, compared exactly. Filters on one
//! field admit a Thing any of them admits; filters on different fields must
//! all admit it. The field names are offered to consumers by
//! [`filter_fields`].
//!
//! # Matching
//!
//! Each term is matched on its own by `frizbee` (WD8, D4), fuzzily and
//! partially, ignoring case, with no typos, against five fields weighted in
//! section 7's order: title 8, alias 6, searchable metadata 3, application
//! display name 2, and the titles of all the Thing's parents 1 (D2). A term
//! scores the best weighted field it matches; a Thing must match every term,
//! and its score is the sum. A term that matches only a parent's title is a
//! parent only term. An empty query, or one of filters only, matches every
//! Thing the filters admit, with a score of 0.
//!
//! # Ranking
//!
//! Results are ordered by, in turn:
//!
//! 1. fewer parent only terms first, so a Thing whose own title (or any own
//!    field) matches always ranks above one that matches only through a
//!    parent's title (D2);
//! 2. higher score first, with the recency bonus applied when recency is on;
//! 3. when recency is on, more recently focused first, never focused last;
//! 4. shorter shown title first (so `Safari` precedes `safaridriver`);
//! 5. shown title compared in lower case;
//! 6. Thing id, which is unique, so the order is total and never depends on
//!    the order Things were supplied in.
//!
//! Recency is off or on per search ([`RecencyMode`]). When on, the ten most
//! recently focused Things score 50, 45, and so on down to 5 percent more;
//! when off, recency ranks are ignored entirely.
//!
//! # Context lines
//!
//! Each result's context line is the application's display name, the titles
//! of up to three nearest parents (outermost first, blank titles left out,
//! each shortened to 64 characters), and the kind's label, joined by ` · `:
//! `GoLand · StopBath · Editor tab`. The core never interprets kinds, so a
//! kind's label is the one the caller supplies in [`KindLabels`], or else the
//! kind's last dot separated segment with underscores and hyphens read as
//! spaces and its first letter in upper case: `jetbrains.editor_tab` reads
//! `Editor tab`, and `browser.tab` reads `Tab` unless a label is supplied.
//!
//! A Thing with a position (protocol 0.3) and a parent is told apart by its
//! place and neighbours instead of its parents: the application, the kind's
//! label and the Thing's place among its siblings, then `← ` and the
//! title of the sibling with the nearest lower position and `→ ` and
//! that of the nearest higher: `Firefox · Browser tab 25 of 63 · ← Inbox · → Docs`.
//! The part from the first arrow on, which the panels show on a line of its
//! own, is at most 64 characters: the two titles share what the arrows leave,
//! each keeping at least 8, and one over its share is cut with an ellipsis.
//! Siblings are the Things of the same provider with the same parent that
//! have a position; equal positions are ordered by Thing id. A side with no
//! sibling, or whose sibling's title is blank, is left out. Only Things the
//! index holds can be named, so a tab a provider never reports, such as a
//! private one, is passed over for the nearest reported one. The place is a
//! rank from 1 among the siblings the index holds, out of how many it holds,
//! never the raw position, whose gaps would show that a tab was withheld; so
//! it may differ from the browser's own count. A sibling with a blank title
//! counts, and a Thing with no siblings shows no place. The index is
//! rebuilt after every change, so a neighbour renamed, added, moved or
//! removed shows in the next search.
//!
//! # Collapsed associations (WD7)
//!
//! A [`CollapsedAssociation`] names a generic Thing, such as a browser window
//! from the window provider, and the richer Thing it is the same object as,
//! such as the browser bridge's window holding the tabs. The generic Thing is
//! never a result. Every field it could be matched by (title, aliases,
//! searchable metadata, application display name) counts for the richer Thing
//! at the same weight, so collapsing loses nothing a search could find. When
//! the richer Thing's own title is blank, the generic Thing's title is the
//! one shown in the context lines of the richer Thing's tabs and used in the
//! tie breaks. The richer Thing takes the more recent recency rank of the
//! two. A richer Thing may have only one generic Thing; anything else is
//! ambiguous and refused (section 4).
//!
//! # Faults in the input
//!
//! A fault that makes the input as a whole inconsistent refuses the build
//! with an [`IndexRefusal`]: two Things with one id, a parent cycle, or an
//! association that names an unknown Thing or is ambiguous. A fault confined
//! to one Thing never refuses the build (WR10): the Thing is kept, the faulty
//! part is left out, and the problem is reported by
//! [`SearchIndex::thing_problems`] as a [`ThingProblem`]: a chain of parents
//! past [`index::MAX_PARENT_DEPTH`] is cut there. Aliases cannot be faulty
//! here: they arrive as the protocol's `AliasNameList`, whose type holds the
//! count and length bounds. Refusals and problems each have a
//! `category()` for counting (datum 0.15).
//!
//! # Known limitations
//!
//! - Invisible characters outside Unicode's category Cf, such as variation
//!   selectors, are accepted in queries and matched as written. Those in it
//!   are ignored on both sides, so emoji that differ only by a joiner match.
//! - Context lines shorten a parent's title by character, not by grapheme
//!   cluster, so a shortened title can end part way through one.
//! - Direction isolate and override characters in titles are passed through
//!   unchanged in the results, though matching ignores them.
//! - Text is compared without Unicode normalisation, so canonically
//!   equivalent spellings (a precomposed letter against a letter and a
//!   combining mark) do not match each other. Normalising would need a
//!   normalisation crate.
#![forbid(unsafe_code)]

pub mod context;
mod format_characters;
pub mod grammar;
pub mod index;
mod ranking;

pub use context::{KindLabels, context_text, label_for_kind};
pub use grammar::{Filter, FilterFieldName, ParsedQuery, QueryRefusal, filter_fields, parse_query};
pub use index::{
    CollapsedAssociation, IndexInput, IndexRefusal, IndexedThing, RecencyMode, RecencyRank,
    SearchIndex, ThingProblem,
};

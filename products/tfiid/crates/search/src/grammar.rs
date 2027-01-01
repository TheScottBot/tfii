//! The query grammar (section 7, WE4). The crate documentation states the
//! grammar; this module is its only parser, and the canonical text it renders
//! is derived from the same token rules, so parser and renderer cannot drift
//! (datum 0.7).

use std::fmt;

use tfii_protocol::generated::{Detail, FilterField, Query};

use crate::format_characters::is_format_character;

/// The most free text terms one query may hold. A bound because every term
/// is matched against every indexed field, so the term count multiplies the
/// cost of a search (datum 0.10, Appendix A latency target).
pub const MAX_TERMS: usize = 16;

/// The most filters one query may hold, for the same reason as [`MAX_TERMS`].
pub const MAX_FILTERS: usize = 16;

/// The longest field name echoed back in a refusal. Longer names are described
/// by their length instead, so a refusal's detail always fits its bound.
const MAX_ECHOED_FIELD_CHARACTERS: usize = 32;

/// A field a filter may name. The names are fixed here and nowhere else; the
/// daemon offers them to consumers through [`filter_fields`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FilterFieldName {
    /// `kind:`, compared with the Thing's kind.
    Kind,
    /// `app:`, compared with the application's display name or bundle
    /// identifier.
    Application,
    /// `provider:`, compared with the owning provider's id.
    Provider,
}

impl FilterFieldName {
    /// Every field, in the order offered to consumers.
    pub const ALL: [Self; 3] = [Self::Kind, Self::Application, Self::Provider];

    /// The name as written in a query, before the colon.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Kind => "kind",
            Self::Application => "app",
            Self::Provider => "provider",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.name() == name)
    }
}

/// The filter field names as the protocol's `filter_fields`, for the daemon's
/// hello result.
#[must_use]
pub fn filter_fields() -> Vec<FilterField> {
    FilterFieldName::ALL
        .into_iter()
        .filter_map(|field| FilterField::try_from(field.name()).ok())
        .collect()
}

/// One filter: a field and the value it must equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filter {
    pub field: FilterFieldName,
    pub value: String,
}

/// A query the grammar accepted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedQuery {
    terms: Vec<String>,
    filters: Vec<Filter>,
}

impl ParsedQuery {
    /// The free text terms, in the order written.
    #[must_use]
    pub fn terms(&self) -> &[String] {
        &self.terms
    }

    /// The filters, in the order written.
    #[must_use]
    pub fn filters(&self) -> &[Filter] {
        &self.filters
    }

    /// The query in canonical form: filters first, then terms, one space
    /// between elements, quoting only where the grammar requires it. Parsing
    /// the canonical text gives this query back, and the canonical text is
    /// never longer than the text it was parsed from.
    #[must_use]
    pub fn canonical_text(&self) -> String {
        let rendered_filters = self.filters.iter().map(|filter| {
            format!(
                "{}{FILTER_SEPARATOR}{}",
                filter.field.name(),
                render_text(&filter.value, TextRole::FilterValue)
            )
        });
        let rendered_terms = self
            .terms
            .iter()
            .map(|term| render_text(term, TextRole::Term));
        rendered_filters
            .chain(rendered_terms)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Why the grammar refused a query. Positions count characters from zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryRefusal {
    /// Longer than the protocol's `Query` bound.
    TooLong,
    /// A control character that is not white space.
    ControlCharacter { position: usize },
    /// A word with a colon whose field name is not one of [`FilterFieldName`].
    UnknownFilterField { field: String },
    /// A word that starts with a colon.
    EmptyFilterField { position: usize },
    /// A filter with nothing after its colon, or an empty quoted value.
    EmptyFilterValue { field: FilterFieldName },
    /// An opening quotation mark with no closing one.
    UnterminatedQuote { position: usize },
    /// A quoted term with nothing between its quotation marks.
    EmptyQuotedText { position: usize },
    /// A quotation mark inside an unquoted word.
    QuoteInsideWord { position: usize },
    /// Text directly after a closing quotation mark, with no space between.
    TextAfterClosingQuote { position: usize },
    /// More than [`MAX_TERMS`] free text terms.
    TooManyTerms,
    /// More than [`MAX_FILTERS`] filters.
    TooManyFilters,
}

impl QueryRefusal {
    /// A stable name for the refusal's category, for counting refusals by
    /// reason without logging the query itself (datum 0.15).
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::TooLong => "too_long",
            Self::ControlCharacter { .. } => "control_character",
            Self::UnknownFilterField { .. } => "unknown_filter_field",
            Self::EmptyFilterField { .. } => "empty_filter_field",
            Self::EmptyFilterValue { .. } => "empty_filter_value",
            Self::UnterminatedQuote { .. } => "unterminated_quote",
            Self::EmptyQuotedText { .. } => "empty_quoted_text",
            Self::QuoteInsideWord { .. } => "quote_inside_word",
            Self::TextAfterClosingQuote { .. } => "text_after_closing_quote",
            Self::TooManyTerms => "too_many_terms",
            Self::TooManyFilters => "too_many_filters",
        }
    }

    /// The refusal as the protocol's bounded `Detail`, for an error reply.
    ///
    /// # Panics
    ///
    /// Never: every message is a short sentence that echoes at most
    /// `MAX_ECHOED_FIELD_CHARACTERS` of the user's text, far inside the
    /// `Detail` bound, which a test checks for each refusal.
    #[must_use]
    pub fn detail(&self) -> Detail {
        Detail::try_from(self.to_string()).expect("a refusal message fits the Detail bound")
    }
}

impl fmt::Display for QueryRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => write!(formatter, "the query is longer than the protocol allows"),
            Self::ControlCharacter { position } => write!(
                formatter,
                "the query holds a control character at position {position}"
            ),
            Self::UnknownFilterField { field } => {
                let known = FilterFieldName::ALL.map(FilterFieldName::name).join(", ");
                if field.chars().count() <= MAX_ECHOED_FIELD_CHARACTERS {
                    write!(formatter, "{field} is not a filter field")?;
                } else {
                    write!(
                        formatter,
                        "a filter field of {} characters is not a filter field",
                        field.chars().count()
                    )?;
                }
                write!(
                    formatter,
                    "; the fields are {known}, and text with a colon is searched for by quoting it"
                )
            }
            Self::EmptyFilterField { position } => write!(
                formatter,
                "the word at position {position} starts with a colon, so names no filter field"
            ),
            Self::EmptyFilterValue { field } => {
                write!(formatter, "the {} filter has no value", field.name())
            }
            Self::UnterminatedQuote { position } => write!(
                formatter,
                "the quotation mark at position {position} is never closed"
            ),
            Self::EmptyQuotedText { position } => write!(
                formatter,
                "the quotation marks at position {position} hold nothing"
            ),
            Self::QuoteInsideWord { position } => write!(
                formatter,
                "the quotation mark at position {position} is inside a word; quote the whole word"
            ),
            Self::TextAfterClosingQuote { position } => write!(
                formatter,
                "the text at position {position} follows a closing quotation mark without a space"
            ),
            Self::TooManyTerms => write!(
                formatter,
                "the query holds more than {MAX_TERMS} search terms"
            ),
            Self::TooManyFilters => {
                write!(formatter, "the query holds more than {MAX_FILTERS} filters")
            }
        }
    }
}

impl std::error::Error for QueryRefusal {}

/// Parses the user's raw text. The only parser of query text in tfii
/// (section 3, ownership).
///
/// # Errors
///
/// A [`QueryRefusal`] naming the first rule the text breaks.
pub fn parse_query(raw_text: &str) -> Result<ParsedQuery, QueryRefusal> {
    // The bound is the protocol's own, checked by its generated type, so it
    // is written in one place (datum 0.7) and checked before anything else
    // reads the text (datum 0.10).
    if Query::try_from(raw_text).is_err() {
        return Err(QueryRefusal::TooLong);
    }
    // Invisible format characters are ignored (section 7), so they are gone
    // before anything is read, and a position in a refusal counts only the
    // characters a person can see.
    let characters: Vec<char> = raw_text
        .chars()
        .filter(|character| !is_format_character(*character))
        .collect();
    if let Some(position) = characters
        .iter()
        .position(|character| is_refused_control(*character))
    {
        return Err(QueryRefusal::ControlCharacter { position });
    }
    let mut parsed = ParsedQuery::default();
    let mut position = 0;
    while position < characters.len() {
        if is_blank(characters[position]) {
            position += 1;
            continue;
        }
        let (element, next_position) = read_element(&characters, position)?;
        match element {
            Element::Term(text) => {
                if parsed.terms.len() == MAX_TERMS {
                    return Err(QueryRefusal::TooManyTerms);
                }
                parsed.terms.push(text);
            }
            Element::Filter(filter) => {
                if parsed.filters.len() == MAX_FILTERS {
                    return Err(QueryRefusal::TooManyFilters);
                }
                parsed.filters.push(filter);
            }
        }
        position = next_position;
    }
    Ok(parsed)
}

/// Separates a filter's field from its value.
const FILTER_SEPARATOR: char = ':';

/// Opens and closes quoted text.
const QUOTATION_MARK: char = '"';

/// Separates elements. White space of any kind, so text pasted with a tab or
/// a no break space still divides where it looks as if it does.
fn is_blank(character: char) -> bool {
    character.is_whitespace()
}

/// Control characters that are not white space are refused: they are
/// invisible, so a query holding one would not search for what it shows.
fn is_refused_control(character: char) -> bool {
    character.is_control() && !character.is_whitespace()
}

enum Element {
    Term(String),
    Filter(Filter),
}

/// Reads one element starting at `start`, which is not blank, and returns it
/// with the position just past it.
fn read_element(characters: &[char], start: usize) -> Result<(Element, usize), QueryRefusal> {
    if characters[start] == QUOTATION_MARK {
        let (text, next_position) = read_quoted(characters, start)?;
        if text.is_empty() {
            return Err(QueryRefusal::EmptyQuotedText { position: start });
        }
        return Ok((Element::Term(text), next_position));
    }
    let mut position = start;
    let mut colon_position = None;
    while position < characters.len() && !is_blank(characters[position]) {
        let character = characters[position];
        if character == QUOTATION_MARK {
            let quotes_a_filter_value = colon_position == Some(position - 1);
            if !quotes_a_filter_value {
                return Err(QueryRefusal::QuoteInsideWord { position });
            }
            let field = filter_field(characters, start, position - 1)?;
            let (value, next_position) = read_quoted(characters, position)?;
            if value.is_empty() {
                return Err(QueryRefusal::EmptyFilterValue { field });
            }
            return Ok((Element::Filter(Filter { field, value }), next_position));
        }
        if character == FILTER_SEPARATOR && colon_position.is_none() {
            colon_position = Some(position);
        }
        position += 1;
    }
    let Some(colon_position) = colon_position else {
        let word = characters[start..position].iter().collect();
        return Ok((Element::Term(word), position));
    };
    let field = filter_field(characters, start, colon_position)?;
    let value: String = characters[colon_position + 1..position].iter().collect();
    if value.is_empty() {
        return Err(QueryRefusal::EmptyFilterValue { field });
    }
    Ok((Element::Filter(Filter { field, value }), position))
}

/// The field named by the characters from `start` up to the colon at
/// `colon_position`.
fn filter_field(
    characters: &[char],
    start: usize,
    colon_position: usize,
) -> Result<FilterFieldName, QueryRefusal> {
    if colon_position == start {
        return Err(QueryRefusal::EmptyFilterField { position: start });
    }
    let name: String = characters[start..colon_position].iter().collect();
    FilterFieldName::from_name(&name).ok_or(QueryRefusal::UnknownFilterField { field: name })
}

/// Reads quoted text whose opening quotation mark is at `opening`, returning
/// the text between the marks and the position just past the closing one,
/// which must be followed by a blank or the end.
fn read_quoted(characters: &[char], opening: usize) -> Result<(String, usize), QueryRefusal> {
    let closing = characters[opening + 1..]
        .iter()
        .position(|character| *character == QUOTATION_MARK)
        .map(|offset| opening + 1 + offset)
        .ok_or(QueryRefusal::UnterminatedQuote { position: opening })?;
    let after_closing = closing + 1;
    if characters
        .get(after_closing)
        .is_some_and(|character| !is_blank(*character))
    {
        return Err(QueryRefusal::TextAfterClosingQuote {
            position: after_closing,
        });
    }
    Ok((
        characters[opening + 1..closing].iter().collect(),
        after_closing,
    ))
}

/// Whether text is rendered as a term or as a filter's value: a value may hold
/// colons unquoted, because only the first colon of a word separates.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TextRole {
    Term,
    FilterValue,
}

/// Renders text so that [`read_element`] reads it back unchanged: bare when
/// the bare word rules allow, quoted otherwise. Parsed text never holds a
/// quotation mark, so quoting always suffices.
fn render_text(text: &str, role: TextRole) -> String {
    let needs_quoting = text.chars().any(|character| {
        is_blank(character) || (role == TextRole::Term && character == FILTER_SEPARATOR)
    });
    if needs_quoting {
        format!("{QUOTATION_MARK}{text}{QUOTATION_MARK}")
    } else {
        text.to_owned()
    }
}

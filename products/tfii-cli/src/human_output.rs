//! The human output: one line per value, fields separated by tabs, every
//! provider supplied string passed through [`printable`] (section 12). The
//! daemon's own words, such as a context line, are shown as sent; nothing
//! here builds context or ranks (section 3).

use tfii_protocol::generated::{
    FeedChange, Focusability, KindDeclaration, ProviderStatus, ProviderSummary, SearchResult, Thing,
};

use crate::terminal_text::printable;

/// Separates the fields of one line. Every field has its tabs stripped, so
/// the columns hold for `cut` and `awk` as well as for the eye.
const FIELD_SEPARATOR: &str = "\t";

fn fields(values: &[&str]) -> String {
    values
        .iter()
        .map(|value| printable(value))
        .collect::<Vec<String>>()
        .join(FIELD_SEPARATOR)
}

/// Title, application, kind and id, then why it cannot be focused if it
/// cannot.
#[must_use]
pub fn thing_line(thing: &Thing) -> String {
    let details = &thing.details;
    let mut line = fields(&[
        details.title.as_str(),
        details.application.display_name.as_str(),
        details.kind.as_str(),
        thing.id.as_str(),
    ]);
    if let Focusability::NotFocusable(reason) = &details.focusable {
        line = format!("{line}{FIELD_SEPARATOR}not focusable: {reason}");
    }
    line
}

/// Title, the daemon's context line, and id.
#[must_use]
pub fn search_result_line(result: &SearchResult) -> String {
    fields(&[
        result.thing.details.title.as_str(),
        result.context.as_str(),
        result.thing.id.as_str(),
    ])
}

/// One line per live session, each naming its provider, or one line saying
/// the provider has none.
#[must_use]
pub fn provider_lines(provider: &ProviderSummary) -> Vec<String> {
    let sessions = provider.sessions.as_slice();
    if sessions.is_empty() {
        return vec![fields(&[
            provider.provider_id.as_str(),
            provider.display_name.as_str(),
            "no live session",
        ])];
    }
    sessions
        .iter()
        .map(|session| {
            fields(&[
                provider.provider_id.as_str(),
                provider.display_name.as_str(),
                session.instance_label.as_str(),
                &status_text(&session.status),
            ])
        })
        .collect()
}

fn status_text(status: &ProviderStatus) -> String {
    match status {
        ProviderStatus::Healthy => "healthy".to_owned(),
        ProviderStatus::Degraded {
            reason,
            detail: Some(detail),
        } => format!("degraded: {reason} ({})", detail.as_str()),
        ProviderStatus::Degraded {
            reason,
            detail: None,
        } => format!("degraded: {reason}"),
    }
}

/// The kind, its continuity, and the name people see it by if it has one.
#[must_use]
pub fn kind_line(kind: &KindDeclaration) -> String {
    let continuity = kind.continuity.to_string();
    match &kind.display_name {
        Some(display_name) => fields(&[kind.kind.as_str(), &continuity, display_name.as_str()]),
        None => fields(&[kind.kind.as_str(), &continuity]),
    }
}

/// Each change led by its name; a snapshot gives one line per Thing, and
/// says when its last part has arrived.
#[must_use]
pub fn change_lines(change: &FeedChange) -> Vec<String> {
    match change {
        FeedChange::Snapshot { last, things, .. } => {
            let mut lines: Vec<String> = things
                .as_slice()
                .iter()
                .map(|thing| format!("snapshot{FIELD_SEPARATOR}{}", thing_line(thing)))
                .collect();
            if *last {
                lines.push("snapshot complete".to_owned());
            }
            lines
        }
        FeedChange::Added { thing } => vec![format!("added{FIELD_SEPARATOR}{}", thing_line(thing))],
        FeedChange::Changed { thing } => {
            vec![format!("changed{FIELD_SEPARATOR}{}", thing_line(thing))]
        }
        FeedChange::Removed { id } => vec![format!("removed{FIELD_SEPARATOR}{}", printable(id))],
    }
}

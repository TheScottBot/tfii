//! Fitting lists into messages. A list's count bound comes from the schema,
//! and its encoded size must also fit `MAX_MESSAGE_BYTES`, because a part of
//! a thousand Things each near their own bounds would not (Plan record,
//! section 11, largest message). Lists are split by both, here, once, for the
//! provider's snapshots and changes and the daemon's lists, results and
//! subscription snapshots alike.

use serde::Serialize;
use tfii_protocol::generated::MAX_MESSAGE_BYTES;

/// Bytes kept back from `MAX_MESSAGE_BYTES` for everything in a message but
/// its list: the envelope, the method, a sequence number, a part number and a
/// cursor of at most 128 characters even if every character were escaped. The
/// largest such envelope is under a kilobyte; four leave a wide margin.
pub const ENVELOPE_ALLOWANCE_BYTES: usize = 4096;

/// The bytes a list's encoded items may take in one message.
#[must_use]
pub const fn list_byte_budget() -> usize {
    MAX_MESSAGE_BYTES - ENVELOPE_ALLOWANCE_BYTES
}

/// One item too large to fit any message on its own. Unreachable under the
/// schema's accepted bounds, where the largest Thing is under a megabyte, and
/// refused by name rather than sent if those bounds ever grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemPastBudget {
    pub index: usize,
    pub encoded_bytes: usize,
}

/// Splits items, in order, into groups of at most `maximum_count` items whose
/// encoded sizes, with a separator each, fit `byte_budget`. No items give one
/// empty group, so a snapshot of nothing is still one part marked last.
///
/// # Errors
///
/// When one item alone does not fit the budget.
pub fn split_by_count_and_size<Element: Serialize>(
    items: Vec<Element>,
    maximum_count: usize,
    byte_budget: usize,
) -> Result<Vec<Vec<Element>>, ItemPastBudget> {
    let mut groups: Vec<Vec<Element>> = vec![Vec::new()];
    let mut group_bytes = 0;
    for (index, element) in items.into_iter().enumerate() {
        let encoded_bytes = encoded_size(&element);
        // Each item but the first in a group is preceded by a comma.
        let cost = encoded_bytes + 1;
        if cost > byte_budget {
            return Err(ItemPastBudget {
                index,
                encoded_bytes,
            });
        }
        let current = groups.last().map_or(0, Vec::len);
        if current > 0 && (current == maximum_count || group_bytes + cost > byte_budget) {
            groups.push(Vec::new());
            group_bytes = 0;
        }
        group_bytes += cost;
        if let Some(group) = groups.last_mut() {
            group.push(element);
        }
    }
    Ok(groups)
}

/// The bytes one item takes encoded. The generated types serialise only
/// strings, integers, booleans and nulls, so encoding cannot fail; were it to,
/// the item is counted as too large for any message rather than as free.
fn encoded_size<Element: Serialize>(element: &Element) -> usize {
    serde_json::to_vec(element).map_or(usize::MAX - 1, |encoded| encoded.len())
}

/// The longest leading run of items that fits one message, for a page.
#[must_use]
pub fn leading_items_within_budget<Element: Serialize>(
    items: Vec<Element>,
    maximum_count: usize,
    byte_budget: usize,
) -> Vec<Element> {
    let mut taken = Vec::new();
    let mut taken_bytes = 0;
    for element in items {
        let cost = encoded_size(&element).saturating_add(1);
        if taken.len() == maximum_count || taken_bytes + cost > byte_budget {
            break;
        }
        taken_bytes += cost;
        taken.push(element);
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::{ItemPastBudget, leading_items_within_budget, split_by_count_and_size};

    fn word(length: usize) -> String {
        "w".repeat(length)
    }

    #[test]
    fn no_items_make_one_empty_group() {
        let groups = split_by_count_and_size(Vec::<String>::new(), 3, 100).expect("fits");
        assert_eq!(groups, vec![Vec::<String>::new()]);
    }

    #[test]
    fn groups_never_hold_more_than_the_count_and_keep_the_order() {
        let items: Vec<u32> = (0..7).collect();
        let groups = split_by_count_and_size(items, 3, 1_000).expect("fits");
        assert_eq!(groups, vec![vec![0, 1, 2], vec![3, 4, 5], vec![6]]);
    }

    #[test]
    fn groups_are_cut_where_the_next_item_would_pass_the_byte_budget() {
        // Each word encodes as 10 bytes with its quotation marks, 11 with a
        // separator, so two fit 22 bytes and a third does not.
        let items = vec![word(8), word(8), word(8)];
        let groups = split_by_count_and_size(items, 100, 22).expect("fits");
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), vec![2, 1]);
    }

    #[test]
    fn an_item_too_large_for_any_message_is_refused_by_its_index() {
        let items = vec![word(1), word(50), word(1)];
        assert_eq!(
            split_by_count_and_size(items, 100, 20),
            Err(ItemPastBudget {
                index: 1,
                encoded_bytes: 52
            })
        );
    }

    #[test]
    fn a_page_takes_the_leading_items_that_fit() {
        let items = vec![word(8), word(8), word(8)];
        assert_eq!(leading_items_within_budget(items.clone(), 100, 22).len(), 2);
        assert_eq!(leading_items_within_budget(items, 1, 1_000).len(), 1);
    }
}

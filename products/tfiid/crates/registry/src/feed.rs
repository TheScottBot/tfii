//! The change feed (section 6). Every change the registry makes is numbered,
//! starting at 1 and rising by one, and returned from the mutation that made
//! it. A subscriber starts from a [`FeedSnapshot`] and then applies the changes
//! numbered after it. Nothing is kept for replay (datum 0.17 item 10).

use std::marker::PhantomData;

use tfii_protocol::generated::{
    ChangesEventParams, FeedChange, Sequence, SnapshotPart, Thing, ThingList,
};

use crate::bounds::list_capacity;

/// The whole registry at one point in the feed, in parts that each fit the
/// protocol's snapshot bound.
#[derive(Debug, Clone)]
pub struct FeedSnapshot {
    /// The sequence number of the last change the snapshot reflects, or 0
    /// before any change.
    pub last_sequence: i64,
    /// `FeedChange::Snapshot` values, numbered from part 0, the last one
    /// marked last.
    pub parts: Vec<FeedChange>,
}

impl FeedSnapshot {
    /// Whether the snapshot already reflects this change, so a subscriber
    /// skips it.
    #[must_use]
    pub fn reflects(&self, change: &ChangesEventParams) -> bool {
        change.sequence.get() <= self.last_sequence
    }
}

/// The registry holds more Things than the protocol's snapshot parts can
/// carry. Refused rather than sent short, because a short snapshot would tell
/// the subscriber that the missing Things do not exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotTooLarge;

/// Issues sequence numbers.
#[derive(Debug, Default)]
pub(crate) struct FeedSequencer {
    last_issued: i64,
}

impl FeedSequencer {
    /// Numbers a change, or `None` once the protocol's `Sequence` bound is
    /// reached.
    pub(crate) fn publish(&mut self, change: FeedChange) -> Option<ChangesEventParams> {
        let next = self.last_issued.checked_add(1)?;
        let sequence = Sequence::new(next)?;
        self.last_issued = next;
        Some(ChangesEventParams { change, sequence })
    }

    pub(crate) const fn last_issued(&self) -> i64 {
        self.last_issued
    }
}

/// Splits Things into numbered snapshot parts. An empty registry is one empty
/// part, marked last, so a subscriber always learns the snapshot is complete.
pub(crate) fn snapshot_parts(things: &[&Thing]) -> Result<Vec<FeedChange>, SnapshotTooLarge> {
    let capacity = list_capacity(PhantomData::<ThingList>);
    let mut chunks: Vec<&[&Thing]> = things.chunks(capacity).collect();
    if chunks.is_empty() {
        chunks.push(&[]);
    }
    let part_count = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(index, chunk)| {
            let part = i64::try_from(index)
                .ok()
                .and_then(SnapshotPart::new)
                .ok_or(SnapshotTooLarge)?;
            let owned = chunk.iter().map(|thing| (*thing).clone()).collect();
            let things = ThingList::new(owned).ok_or(SnapshotTooLarge)?;
            Ok(FeedChange::Snapshot {
                last: index + 1 == part_count,
                part,
                things,
            })
        })
        .collect()
}

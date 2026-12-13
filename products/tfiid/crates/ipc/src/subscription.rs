//! One subscriber's queue of change events, bounded (datum 0.10). When it
//! fills, the subscriber is lagging: its queued events are dropped and it is
//! sent a fresh snapshot instead, never a replay of what it missed (section
//! 6, datum 0.17 item 10).

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use tfii_protocol::generated::ChangesEventParams;
use tokio::sync::Notify;

use crate::filtered_feed::SubscriptionFilter;

/// What a push did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushOutcome {
    Queued,
    /// The queue was full: it is now empty and marked lagging. Reported once
    /// per lag, so the lag is counted once.
    BecameLagging,
    /// Already lagging; the event is dropped, since the fresh snapshot will
    /// hold its effect.
    DroppedWhileLagging,
}

/// What the subscriber's writer takes next.
#[derive(Debug, Clone)]
pub enum QueueTake {
    Events(Vec<ChangesEventParams>),
    /// Send a fresh snapshot; see [`SubscriberQueue::restart_after_lag`].
    Lagging,
    Empty,
}

/// A subscriber's bounded queue, and its filter when it subscribed with a
/// query (section 6, revision 22).
pub struct SubscriberQueue {
    capacity: usize,
    byte_budget: usize,
    state: Mutex<QueueState>,
    ready: Notify,
    filter: Option<SubscriptionFilter>,
}

#[derive(Default)]
struct QueueState {
    events: VecDeque<ChangesEventParams>,
    /// Encoded bytes of the queued events.
    bytes: usize,
    lagging: bool,
}

impl SubscriberQueue {
    #[must_use]
    pub fn new(capacity: usize, byte_budget: usize) -> Self {
        Self {
            capacity,
            byte_budget,
            state: Mutex::new(QueueState::default()),
            ready: Notify::new(),
            filter: None,
        }
    }

    /// A queue for a subscriber that sees only what its filter matches.
    #[must_use]
    pub(crate) fn filtered(
        capacity: usize,
        byte_budget: usize,
        filter: SubscriptionFilter,
    ) -> Self {
        Self {
            filter: Some(filter),
            ..Self::new(capacity, byte_budget)
        }
    }

    pub(crate) fn filter(&self) -> Option<&SubscriptionFilter> {
        self.filter.as_ref()
    }

    /// Drops everything queued and marks the subscriber lagging, as a full
    /// queue does, so it is sent a fresh snapshot: for a filtered subscriber
    /// whose changes could not be worked out. Reported as a push is.
    pub fn fall_behind(&self) -> PushOutcome {
        let mut state = self.state();
        let outcome = if state.lagging {
            PushOutcome::DroppedWhileLagging
        } else {
            state.events.clear();
            state.bytes = 0;
            state.lagging = true;
            PushOutcome::BecameLagging
        };
        drop(state);
        if outcome == PushOutcome::BecameLagging {
            self.ready.notify_one();
        }
        outcome
    }

    fn state(&self) -> std::sync::MutexGuard<'_, QueueState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queues one event. Called with the daemon's state locked, so the order
    /// of events matches the order of the feed.
    pub fn push(&self, event: ChangesEventParams, encoded_bytes: usize) -> PushOutcome {
        let mut state = self.state();
        let outcome = if state.lagging {
            PushOutcome::DroppedWhileLagging
        } else if state.events.len() >= self.capacity
            || state.bytes.saturating_add(encoded_bytes) > self.byte_budget
        {
            state.events.clear();
            state.bytes = 0;
            state.lagging = true;
            PushOutcome::BecameLagging
        } else {
            state.events.push_back(event);
            state.bytes += encoded_bytes;
            PushOutcome::Queued
        };
        drop(state);
        if outcome != PushOutcome::DroppedWhileLagging {
            self.ready.notify_one();
        }
        outcome
    }

    /// Takes everything queued.
    pub fn take(&self) -> QueueTake {
        let mut state = self.state();
        if state.lagging {
            return QueueTake::Lagging;
        }
        if state.events.is_empty() {
            QueueTake::Empty
        } else {
            state.bytes = 0;
            QueueTake::Events(state.events.drain(..).collect())
        }
    }

    /// Clears the lag. Called with the daemon's state locked, in the same
    /// critical section that takes the fresh snapshot, so every event after
    /// it is queued and none before it is.
    pub fn restart_after_lag(&self) {
        let mut state = self.state();
        state.lagging = false;
        state.events.clear();
        state.bytes = 0;
    }

    /// Waits until something is queued or the queue starts lagging.
    pub async fn ready(&self) {
        self.ready.notified().await;
    }

    /// Events held now, for observing the bound.
    #[must_use]
    pub fn len(&self) -> usize {
        self.state().events.len()
    }

    /// Encoded bytes held now.
    #[must_use]
    pub fn queued_bytes(&self) -> usize {
        self.state().bytes
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use tfii_protocol::generated::{ChangesEventParams, FeedChange, Sequence, ThingId};

    use super::{PushOutcome, QueueTake, SubscriberQueue};

    fn event(sequence: i64) -> ChangesEventParams {
        ChangesEventParams {
            change: FeedChange::Removed {
                id: ThingId::try_from("x").expect("short"),
            },
            sequence: Sequence::new(sequence).expect("small"),
        }
    }

    const EVENT_BYTES: usize = 100;
    const BYTES_ENOUGH: usize = 1_000_000;

    #[test]
    fn events_past_the_byte_budget_make_the_subscriber_lagging() {
        let queue = SubscriberQueue::new(100, 250);
        assert_eq!(queue.push(event(1), EVENT_BYTES), PushOutcome::Queued);
        assert_eq!(queue.push(event(2), EVENT_BYTES), PushOutcome::Queued);
        assert_eq!(
            queue.push(event(3), EVENT_BYTES),
            PushOutcome::BecameLagging
        );
        assert_eq!(queue.queued_bytes(), 0);
        queue.restart_after_lag();
        assert_eq!(queue.push(event(4), EVENT_BYTES), PushOutcome::Queued);
        assert_eq!(queue.queued_bytes(), EVENT_BYTES);
        let _ = queue.take();
        assert_eq!(queue.queued_bytes(), 0);
    }

    fn sequences(take: QueueTake) -> Vec<i64> {
        match take {
            QueueTake::Events(events) => {
                events.iter().map(|queued| queued.sequence.get()).collect()
            }
            other => panic!("expected events, got {other:?}"),
        }
    }

    #[test]
    fn events_up_to_the_capacity_are_queued_in_order() {
        let queue = SubscriberQueue::new(3, BYTES_ENOUGH);
        for sequence in 1..=3 {
            assert_eq!(
                queue.push(event(sequence), EVENT_BYTES),
                PushOutcome::Queued
            );
        }
        assert_eq!(sequences(queue.take()), vec![1, 2, 3]);
        assert!(matches!(queue.take(), QueueTake::Empty));
    }

    #[test]
    fn one_event_past_the_capacity_empties_the_queue_and_marks_it_lagging_once() {
        let queue = SubscriberQueue::new(3, BYTES_ENOUGH);
        for sequence in 1..=3 {
            queue.push(event(sequence), EVENT_BYTES);
        }
        assert_eq!(
            queue.push(event(4), EVENT_BYTES),
            PushOutcome::BecameLagging
        );
        assert_eq!(queue.len(), 0);
        assert_eq!(
            queue.push(event(5), EVENT_BYTES),
            PushOutcome::DroppedWhileLagging
        );
        assert_eq!(queue.len(), 0);
        assert!(matches!(queue.take(), QueueTake::Lagging));
    }

    #[test]
    fn the_queue_never_holds_more_than_its_capacity() {
        let queue = SubscriberQueue::new(4, BYTES_ENOUGH);
        for sequence in 1..=100 {
            queue.push(event(sequence), EVENT_BYTES);
            assert!(queue.len() <= 4);
            if sequence % 10 == 0 {
                queue.restart_after_lag();
            }
        }
    }

    #[test]
    fn after_a_restart_only_later_events_are_queued() {
        let queue = SubscriberQueue::new(1, BYTES_ENOUGH);
        queue.push(event(1), EVENT_BYTES);
        queue.push(event(2), EVENT_BYTES);
        queue.restart_after_lag();
        queue.push(event(3), EVENT_BYTES);
        assert_eq!(sequences(queue.take()), vec![3]);
    }
}

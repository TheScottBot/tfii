//! The applications waiting to be read, in the order they will be read.
//!
//! First in, first read, each at most once. A read given up for a focus goes
//! to the back, behind every application already waiting, so one slow
//! application cannot hold up those after it however often focuses arrive.
//! Bounded by the applications tracked.

use std::collections::{BTreeSet, VecDeque};

use crate::window_system::ProcessIdentifier;

#[derive(Debug, Default)]
pub struct ReadQueue {
    order: VecDeque<ProcessIdentifier>,
    waiting: BTreeSet<ProcessIdentifier>,
}

impl ReadQueue {
    /// Adds an application at the back, unless it already waits.
    pub fn insert(&mut self, process_id: ProcessIdentifier) {
        if self.waiting.insert(process_id) {
            self.order.push_back(process_id);
        }
    }

    pub fn extend(&mut self, process_ids: impl IntoIterator<Item = ProcessIdentifier>) {
        for process_id in process_ids {
            self.insert(process_id);
        }
    }

    /// Takes the application to read next.
    pub fn pop_front(&mut self) -> Option<ProcessIdentifier> {
        let process_id = self.order.pop_front()?;
        self.waiting.remove(&process_id);
        Some(process_id)
    }

    pub fn remove(&mut self, process_id: ProcessIdentifier) {
        if self.waiting.remove(&process_id) {
            self.order.retain(|waiting| *waiting != process_id);
        }
    }

    pub fn clear(&mut self) {
        self.order.clear();
        self.waiting.clear();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

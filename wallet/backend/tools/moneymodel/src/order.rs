// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps that overlap (testing.md §5.4, `VER-043`): an order must exist that fits their times
//! and in which the model gives the same answers.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::{Answer, Model, Op};

/// One step as it was seen. `began` and `ended` are ticks of one counter.
#[derive(Clone, Debug)]
pub struct Record {
    /// The step.
    pub op: Op,
    /// Its answer.
    pub answer: Answer,
    /// Tick before the call.
    pub began: u64,
    /// Tick after the answer.
    pub ended: u64,
}

/// No order was found.
#[derive(Debug)]
pub struct Unordered {
    /// Whether the search stopped at its limit: then nothing is known, and the run fails.
    pub limit: bool,
    /// The most steps that could be ordered.
    pub ordered: usize,
    /// The first step that the longest order could not take.
    pub at: Option<Record>,
    /// What the model allowed for it.
    pub allowed: Vec<Answer>,
}

struct Frame {
    model: Model,
    /// The candidate taken here and the next one to try.
    next: usize,
    taken: usize,
}

fn mark(done: &[bool], model: &Model) -> u64 {
    let mut hasher = DefaultHasher::new();
    done.hash(&mut hasher);
    model.hash(&mut hasher);
    hasher.finish()
}

/// Finds an order of `records` from `start` and gives the model after it. At most `limit`
/// steps of the model are tried.
///
/// # Errors
/// [`Unordered`] if there is no order, or the limit was reached.
pub fn find_order(
    start: &Model,
    records: &[Record],
    limit: usize,
) -> Result<Model, Box<Unordered>> {
    let mut sorted = records.to_vec();
    sorted.sort_by_key(|r| r.ended);
    let mut done = vec![false; sorted.len()];
    let mut low = 0;
    let mut seen = BTreeSet::new();
    let mut tried = 0_usize;
    let mut worst = Box::new(Unordered {
        limit: false,
        ordered: 0,
        at: None,
        allowed: Vec::new(),
    });
    let mut stack = vec![Frame {
        model: start.clone(),
        next: 0,
        taken: usize::MAX,
    }];
    while let Some(frame) = stack.last_mut() {
        while done.get(low).copied().unwrap_or(false) {
            low = low.saturating_add(1);
        }
        // Sorted by end: the first step that is not done ends first. One that began after that
        // end cannot come before it.
        let Some(first_end) = sorted.get(low).map(|r| r.ended) else {
            return Ok(frame.model.clone());
        };
        let from = frame.next.max(low);
        let found = (from..sorted.len()).find(|&i| {
            let open = !done.get(i).copied().unwrap_or(true);
            open && sorted.get(i).is_some_and(|r| r.began < first_end)
        });
        let Some(i) = found else {
            let back = frame.taken;
            stack.pop();
            if let Some(flag) = done.get_mut(back) {
                *flag = false;
                low = low.min(back);
            }
            continue;
        };
        frame.next = i.saturating_add(1);
        let Some(record) = sorted.get(i) else {
            continue;
        };
        tried = tried.saturating_add(1);
        if tried > limit {
            worst.limit = true;
            return Err(worst);
        }
        let mut model = frame.model.clone();
        if let Err(allowed) = model.take(&record.op, &record.answer) {
            let ordered = stack.len();
            if ordered > worst.ordered || worst.at.is_none() {
                (worst.ordered, worst.allowed) = (ordered, allowed);
                worst.at = Some(record.clone());
            }
            continue;
        }
        if let Some(flag) = done.get_mut(i) {
            *flag = true;
        }
        if seen.insert(mark(&done, &model)) {
            stack.push(Frame {
                model,
                next: 0,
                taken: i,
            });
        } else if let Some(flag) = done.get_mut(i) {
            *flag = false;
        }
    }
    Err(worst)
}

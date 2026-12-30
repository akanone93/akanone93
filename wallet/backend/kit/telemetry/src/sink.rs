// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Where telemetry goes. A sink never blocks and may lose lines; it says how many.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

/// A receiver of lines.
pub trait Sink: Send + Sync {
    /// Takes a line or drops it, at once.
    fn offer(&self, line: String);
}

#[derive(Default)]
struct Held {
    lines: VecDeque<String>,
    dropped: u64,
}

/// A bounded queue between the work and whoever sends the lines on.
pub struct Buffer {
    most: usize,
    held: Mutex<Held>,
}

impl Buffer {
    /// A buffer of at most this many lines.
    #[must_use]
    pub fn new(most: usize) -> Self {
        Self {
            most,
            held: Mutex::default(),
        }
    }

    /// The waiting lines, which are then gone, and how many were dropped since the last call.
    pub fn drain(&self) -> (Vec<String>, u64) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let lines = held.lines.drain(..).collect();
        (lines, core::mem::take(&mut held.dropped))
    }
}

impl Sink for Buffer {
    fn offer(&self, line: String) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if held.lines.len() < self.most {
            held.lines.push_back(line);
        } else {
            held.dropped = held.dropped.saturating_add(1);
        }
    }
}

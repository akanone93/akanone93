// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one function that registers a step boundary.
#![cfg(feature = "crash")]
#![allow(clippy::unwrap_used, reason = "tests may stop")]

use std::panic::Location;
use std::sync::{Arc, Mutex};

use kit_flow::{Boundaries, Boundary, Moment, Watch};

#[derive(Default)]
struct Seen(Mutex<Vec<(Boundary, u32)>>);

impl Watch for Seen {
    fn reached(&self, boundary: Boundary, place: &'static Location<'static>) {
        self.0.lock().unwrap().push((boundary, place.line()));
    }
}

// Verifies: VER-050.
#[test]
fn a_watched_boundary_is_told_with_the_place_of_the_call() {
    let seen = Arc::new(Seen::default());
    let boundaries = Boundaries::watched(seen.clone());
    let boundary = Boundary::new("test.Flow", "send", Moment::BeforeSending);
    let line = line!() + 1;
    boundaries.step_boundary(boundary);
    Boundaries::default().step_boundary(boundary);
    assert_eq!(*seen.0.lock().unwrap(), [(boundary, line)]);
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Floods, pools, external systems and the edge.
#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects, clippy::panic)]

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use kit_errors::GeneralError;
use kit_ids::Instant;
use kit_request::{
    Asker, Counter, Edge, EdgeLimits, Expensive, Floods, Outside, OutsideFault, Pool,
    RequestLimits, SharedCount, Window, Work,
};

fn at(millis: i64) -> Instant {
    Instant::from_unix_millis(1_900_000_000_000 + millis).unwrap()
}

fn floods(instances: u32, shared: Option<Arc<dyn SharedCount>>) -> Floods {
    let instances = NonZeroU32::new(instances).unwrap();
    Floods::new(RequestLimits::default(), 100, instances, shared).unwrap()
}

fn asker<'a>(address: &'a str, device: &'a str, person: Option<&'a str>) -> Asker<'a> {
    Asker {
        address,
        device: Some(device),
        person,
        institution: "i",
    }
}

fn accepted(floods: &Floods, asker: &Asker<'_>, tries: u32, now: Instant) -> u32 {
    let one = |_: &u32| floods.admit(asker, now).is_ok();
    u32::try_from((0..tries).filter(one).count()).unwrap()
}

// Verifies: SCR-056.
#[test]
fn requests_are_refused_above_each_setting_with_a_time_to_wait() {
    let floods = floods(1, None);
    let person = asker("a", "d", Some("p"));
    assert_eq!(accepted(&floods, &person, 200, at(0)), 120);
    let Err(GeneralError::TooManyRequests { after }) = floods.admit(&person, at(0)) else {
        panic!("accepted");
    };
    assert!(
        after > Duration::ZERO && after <= Duration::from_secs(66),
        "{after:?}"
    );
    // Before sign-in a phone has 20.
    assert_eq!(accepted(&floods, &asker("a2", "d2", None), 50, at(0)), 20);
    // Never more than the limit in any 60 s, also across the edge of a window.
    assert_eq!(accepted(&floods, &person, 10, at(59_999)), 0);
    assert_eq!(accepted(&floods, &person, 200, at(66_000)), 120);
}

struct Gone;

impl SharedCount for Gone {
    fn add(&self, _: &str, _: Duration, _: u32, _: Instant) -> Option<u64> {
        None
    }
}

// Verifies: SCR-056.
#[test]
fn without_the_shared_count_an_instance_counts_its_share() {
    let floods = floods(4, Some(Arc::new(Gone)));
    let person = asker("a", "d", Some("p"));
    assert_eq!(accepted(&floods, &person, 200, at(0)), 30);
}

// Verifies: SCR-056.
#[test]
fn settings_out_of_bounds_are_refused() {
    let limits = RequestLimits {
        per_person: 601,
        ..RequestLimits::default()
    };
    assert!(Floods::new(limits, 100, NonZeroU32::MIN, None).is_none());
    assert!(Floods::new(RequestLimits::default(), 501, NonZeroU32::MIN, None).is_none());
}

// Verifies: SCR-142.
#[test]
fn expensive_work_has_its_own_count_per_person() {
    let floods = floods(1, None);
    let tries = |kind, who| {
        (0..50)
            .filter(|_| floods.expensive(kind, who, at(0)).is_ok())
            .count()
    };
    assert_eq!(tries(Expensive::PinCheck, "p"), 10);
    assert_eq!(tries(Expensive::Search, "p"), 30);
    assert_eq!(tries(Expensive::Document, "p"), 20);
    assert_eq!(tries(Expensive::PinCheck, "q"), 10);
}

// Verifies: SCR-056.
#[test]
fn a_full_counter_counts_new_keys_together() {
    let counter = Counter::new(2);
    let window = Window {
        limit: 1,
        span: Duration::from_secs(60),
    };
    assert!(counter.take(&1, window, 1, at(0)).is_ok());
    assert!(counter.take(&2, window, 1, at(0)).is_ok());
    assert!(counter.take(&3, window, 1, at(0)).is_ok());
    assert!(counter.take(&4, window, 1, at(0)).is_err());
    assert!(counter.take(&4, window, 1, at(100_000)).is_ok());
}

// Verifies: SCR-056, SCR-142.
#[test]
fn a_full_counter_does_not_forget_a_long_window_for_a_short_one() {
    let counter = Counter::new(1);
    let long = Window {
        limit: 1,
        span: Duration::from_secs(600),
    };
    let short = Window {
        limit: 1,
        span: Duration::from_secs(1),
    };
    assert!(counter.take(&1, long, 1, at(0)).is_ok());
    assert!(counter.take(&2, short, 1, at(30_000)).is_ok());
    assert!(counter.take(&1, long, 1, at(30_000)).is_err());
}

// Verifies: SCR-141, QLT-024.
#[test]
fn work_is_shed_in_order_and_a_fifth_stays_for_what_is_urgent() {
    let pool = Pool::new(20, 19).unwrap();
    let mut held = Vec::new();
    let order = [
        (Work::Report, 8),
        (Work::Insight, 9),
        (Work::Search, 10),
        (Work::History, 11),
        (Work::Marketplace, 12),
        (Work::Quote, 13),
        (Work::Ordinary, 16),
    ];
    for (place, (work, most)) in order.iter().enumerate() {
        while let Ok(slot) = pool.enter(&format!("c{}", held.len()), *work) {
            held.push(slot);
        }
        assert_eq!(held.len(), *most, "{work:?}");
        for (earlier, _) in order.iter().take(place) {
            assert!(pool.enter("x", *earlier).is_err(), "{earlier:?}");
        }
    }
    let urgent = [Work::SignIn, Work::EmergencyStop, Work::ConfirmedMovement];
    for work in urgent.iter().cycle().take(4) {
        held.push(pool.enter(&format!("c{}", held.len()), *work).unwrap());
    }
    let full = pool.enter("x", Work::ConfirmedMovement);
    assert!(matches!(full, Err(GeneralError::TooManyRequests { .. })));
    held.pop();
    assert!(pool.enter("x", Work::ConfirmedMovement).is_ok());
}

// Verifies: SCR-141.
#[test]
fn one_caller_does_not_take_all_places() {
    assert!(Pool::new(10, 10).is_none());
    assert!(Pool::new(4, 1).is_none());
    let pool = Pool::new(10, 3).unwrap();
    let held: Vec<_> = (0..9)
        .filter_map(|_| pool.enter("one", Work::SignIn).ok())
        .collect();
    assert_eq!(held.len(), 3);
    assert!(pool.enter("two", Work::SignIn).is_ok());
}

// Verifies: QLT-023.
#[tokio::test(start_paused = true)]
async fn a_hanging_system_does_not_delay_another() {
    let time = Duration::from_secs(5);
    let outside = Outside::default()
        .with("slow", 1, 1, time)
        .with("fine", 1, 0, time);
    let hang = || outside.call("slow", std::future::pending::<()>());
    let other = async {
        let third = outside.call("slow", async {}).await;
        assert_eq!(third, Err(OutsideFault::Full));
        assert_eq!(outside.call("fine", async { 1 }).await, Ok(1));
    };
    let (first, second, ()) = tokio::join!(hang(), hang(), other);
    // The one that was sent is unknown; the one that waited was never sent.
    assert_eq!(first, Err(OutsideFault::Unknown));
    assert_eq!(second, Err(OutsideFault::Full));
    let none = outside.call("none", async {}).await;
    assert_eq!(none, Err(OutsideFault::NotListed));
}

// Verifies: SCR-140.
#[tokio::test(start_paused = true)]
async fn the_edge_refuses_before_any_part_is_called() {
    let limits = EdgeLimits {
        connections: 10,
        per_address: 2,
        header: 100,
        body: 200,
    };
    let edge = Edge::new(limits).unwrap();
    let held = [edge.connect("a").unwrap(), edge.connect("a").unwrap()];
    assert!(edge.connect("a").is_err());
    assert!(edge.connect("b").is_ok());
    drop(held);
    assert!(edge.connect("a").is_ok());
    assert!(edge.size(100, 200).is_ok());
    assert!(edge.size(101, 0).is_err() && edge.size(0, 201).is_err());
    let slow = edge.arrive(std::future::pending::<()>()).await;
    assert_eq!(slow, Err(GeneralError::DeadlineExceeded));
}

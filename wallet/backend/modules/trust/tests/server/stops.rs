// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program ends at each step boundary of a flow; the work is run again with the same keys
//! and must end as if it had never stopped (`VER-050`).

use core::future::Future;
use core::task::Poll;
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, Location};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use kit_flow::{Boundaries, Boundary, Watch};

use crate::world::World;

/// Ends the program at the boundary of this number, counted from 1, and once only; zero never.
#[derive(Default)]
pub(crate) struct Watching {
    left: AtomicU32,
    seen: Mutex<BTreeSet<&'static str>>,
}

impl Watch for Watching {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        self.seen.lock().unwrap().insert(boundary.step);
        let left = self.left.load(Ordering::SeqCst);
        self.left.store(left.saturating_sub(1), Ordering::SeqCst);
        assert!(left != 1, "stopped at {}", boundary.step);
    }
}

impl Watching {
    pub(crate) fn attach<P: trust::Ports>(module: &mut trust::TrustModule<P>) -> Arc<Self> {
        let watch = Arc::new(Self::default());
        module.watched_by(Boundaries::watched(watch.clone()));
        watch
    }
}

/// Nothing where the work ended at a boundary; its future is dropped with all it held.
async fn unless_stopped(work: impl Future<Output = ()>) -> Option<()> {
    let mut work = std::pin::pin!(work);
    std::future::poll_fn(|cx| {
        match std::panic::catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(cx))) {
            Ok(Poll::Ready(())) => Poll::Ready(Some(())),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(None),
        }
    })
    .await
}

/// What was left to a worker that ended is due again after its time.
pub(crate) fn time_passes(world: &World) {
    let past = "transaction_timestamp() - interval '1 min'";
    world.force(
        "request",
        &format!("UPDATE trust.request SET claimed_at = {past}"),
    );
    world.due();
    world.force(
        "report_step",
        "UPDATE trust.report_step SET next_at = now() WHERE state = 'repeating'",
    );
    world.force("choice", "UPDATE trust.choice SET send_next_at = now()");
    world.force(
        "protection",
        "UPDATE trust.protection SET lift_next_at = now(),
             unsettled_until = least(unsettled_until, now() - interval '1 s')
             WHERE stop_state = 'lifting'",
    );
}

/// Stops the work at each boundary in turn, in a fresh world each time. Returns the steps that
/// were stopped at.
pub(crate) async fn at_every_boundary(
    prepare: impl AsyncFn() -> World,
    work: impl AsyncFn(&World),
    end: impl Fn(&World) -> String,
) -> BTreeSet<&'static str> {
    let clean = prepare().await;
    work(&clean).await;
    let wanted = end(&clean);
    let mut reached = BTreeSet::new();
    for nth in 1.. {
        let world = prepare().await;
        world.watch.seen.lock().unwrap().clear();
        world.watch.left.store(nth, Ordering::SeqCst);
        if unless_stopped(work(&world)).await.is_some() {
            break;
        }
        let at = world.watch.seen.lock().unwrap().clone();
        time_passes(&world);
        work(&world).await;
        assert_eq!(
            end(&world),
            wanted,
            "stopped at boundary {nth}, passed {at:?}"
        );
        reached.extend(at);
    }
    reached
}

impl World {
    /// Whether the work ended at the boundary of this number.
    pub(crate) async fn stopped_at(&self, nth: u32, work: impl Future<Output = ()>) -> bool {
        self.watch.left.store(nth, Ordering::SeqCst);
        let ended = unless_stopped(work).await.is_none();
        self.watch.left.store(0, Ordering::SeqCst);
        ended
    }
}

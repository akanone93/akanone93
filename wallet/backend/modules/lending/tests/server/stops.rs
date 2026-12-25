// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stop at every step boundary, then the repeat.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_flow::{Boundaries, Boundary, Watch};
use serde_json::Value;

use crate::applications::{request, start, submit, withdraw};
use crate::world::{World, app};

/// Ends the program at the given step boundary, counted from 1, and once only.
pub(crate) struct StopAt(pub(crate) AtomicU32);

impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        let left = self.0.load(Ordering::SeqCst);
        self.0.store(left.saturating_sub(1), Ordering::SeqCst);
        assert!(left != 1, "stopped before {}", boundary.step);
    }
}

/// Runs one call, stopped at each step boundary in turn and then repeated with the same key,
/// until a run passes every boundary. Each time the database ends as after one whole run.
async fn stopped_everywhere(name: &'static str, prepare: fn(&World), body: fn() -> Value) {
    let shape = "SELECT (SELECT count(*) FROM lending.request)::text || ' ' \
         || (SELECT string_agg(state || ':' || version || ':' || saved_steps, ',' \
             ORDER BY state, version) FROM lending.application) || ' ' \
         || (SELECT count(*) FROM lending.notice WHERE sent) || ' ' \
         || (SELECT count(*) FROM lending.kit_outbox) || ' ' \
         || (SELECT coalesce(string_agg(state || ':' || outstanding, ','), '') \
             FROM lending.loan)";
    let mut whole = None;
    let mut stops = 0_u32;
    for nth in (0..40).rev().map(|n| 40_u32.saturating_sub(n)) {
        let world = World::staged("").await;
        prepare(&world);
        // The first run has no stop and says how everything has to end.
        if whole.is_none() {
            world.keyed(1, name, body()).await.unwrap();
            whole = Some(world.db.ask(shape));
            continue;
        }
        let mut watched = world.module.clone();
        let watch = Arc::new(StopAt(AtomicU32::new(nth.saturating_sub(1))));
        watched.watched_by(Boundaries::watched(watch));
        let stopped = World::with(&world, watched);
        let mut first = tokio::task::JoinSet::new();
        first.spawn(async move { stopped.keyed(1, name, body()).await });
        let done = first.join_next().await.unwrap();
        let repeat = world.keyed(1, name, body()).await;
        assert!(repeat.is_ok(), "{name} after stop {nth}: {repeat:?}");
        world.module.tidy(&mut world.context()).await.unwrap();
        assert_eq!(Some(world.db.ask(shape)), whole, "{name}, stop {nth}");
        assert!(
            world.outside.get().sent.len() <= 1,
            "{name} sent twice, stop {nth}"
        );
        if done.is_ok() {
            assert!(stops > 0, "{name} has no boundary");
            return;
        }
        stops = stops.saturating_add(1);
    }
    panic!("{name} never ran through");
}

// Verifies: LND-011, LND-016, LND-035, LND-042.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_and_the_repeat_have_one_effect() {
    stopped_everywhere("StartApplication", |_| {}, || start("second")).await;
    stopped_everywhere("SaveStep", |_| {}, || request(&app(1), 200_000, 6)).await;
    stopped_everywhere("WithdrawApplication", |_| {}, || withdraw(&app(1))).await;
    stopped_everywhere(
        "AcceptOffer",
        |world| world.offered(1, "true"),
        || {
            serde_json::json!({"applicationId": app(1), "contractHash": "0".repeat(64),
                "amount": {"currencyCode": "XAF", "minorUnits": "100000"}})
        },
    )
    .await;
    stopped_everywhere(
        "SubmitApplication",
        |world| world.outside.get().missing = Some(vec!["income".to_owned()]),
        || submit(&app(1)),
    )
    .await;
}

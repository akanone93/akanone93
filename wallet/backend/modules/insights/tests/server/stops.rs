// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A program that dies at any step of a flow and is asked again ends where it would have ended:
//! one effect, nothing half done.

use core::panic::Location;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use kit_contract::testing::PERSON;
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::ConsentId;

use serde_json::{Value, json};

use crate::others::{RECORD, entry, entry_id};
use crate::world::{World, a_result, person};

pub(crate) struct Dies {
    left: AtomicU32,
}

impl Watch for Dies {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        let left = self.left.fetch_sub(1, Ordering::SeqCst);
        assert!(left != 0, "the program dies at {boundary:?}");
    }
}

/// The world whose module dies at its boundary number `step`.
pub(crate) fn mortal(world: &World, step: u32) -> World {
    let dies = Arc::new(Dies {
        left: AtomicU32::new(step),
    });
    let mut watched = world.clone();
    watched.module = world.module.clone().watched_by(Boundaries::watched(dies));
    watched
}

// Verifies: INS-003, INS-004.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_deletion_that_stops_at_any_step_is_finished_once() {
    let mut died = 0;
    for step in 0.. {
        let world = World::new().await;
        let mut context = world.context();
        world
            .module
            .consent_given(&mut context, person())
            .await
            .unwrap();
        world
            .as_module(&a_result(PERSON, 0, "00000000-0000-4000-8000-000000000001"))
            .unwrap();
        let watched = mortal(&world, step);
        let first = tokio::spawn(async move {
            let mut context = watched.context();
            let record = ConsentId::parse(RECORD).unwrap();
            watched
                .module
                .consent_ended(&mut context, person(), Some(record))
                .await
                .unwrap();
        });
        let lived = first.await.is_ok();
        // The event comes again, and the sweep runs.
        let record = ConsentId::parse(RECORD).unwrap();
        world
            .module
            .consent_ended(&mut context, person(), Some(record))
            .await
            .unwrap();
        world.module.sweep(&mut context, None, 10).await.unwrap();
        assert_eq!(
            world.one("SELECT count(*) FROM insight.request"),
            "0",
            "step {step}"
        );
        assert_eq!(world.state(PERSON), "off", "step {step}");
        assert_eq!(world.events("resultsDeleted"), "1", "step {step}");
        if lived {
            break;
        }
        died += 1;
    }
    assert!(died > 0, "the deletion has no boundary");
}

/// A history that brings one budget over both thresholds.
async fn started() -> World {
    let world = World::new().await;
    world.synced(Vec::new()).await;
    world
        .ask("SetBudget", 1, crate::budgets::budget("total", 100))
        .await
        .unwrap();
    world
        .others
        .said()
        .history
        .extend([entry(1, 60, "2026-12-02"), entry(2, 60, "2026-12-03")]);
    world
}

// Verifies: INS-017, INS-031.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_calculation_that_stops_at_any_step_counts_each_entry_and_warns_once() {
    let mut died = 0;
    for step in 0.. {
        let world = started().await;
        let watched = mortal(&world, step);
        let first = tokio::spawn(async move {
            let mut context = watched.context();
            watched
                .module
                .sync(&mut context, person(), 5)
                .await
                .unwrap();
        });
        let lived = first.await.is_ok();
        world.synced(Vec::new()).await;
        assert_eq!(
            world.one("SELECT count(*) FROM insight.entry"),
            "2",
            "step {step}"
        );
        assert_eq!(world.events("categoryAssigned"), "2", "step {step}");
        assert_eq!(world.events("budgetReached"), "2", "step {step}");
        if lived {
            break;
        }
        died += 1;
    }
    assert!(died > 0, "the calculation has no boundary");
}

// Verifies: INS-013, INS-030.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_change_that_stops_at_any_step_happens_once_under_its_key() {
    let flows = [
        (
            "SetCategory",
            json!({ "entryId": entry_id(1), "category": "food.drinks", "etag": "1" }),
        ),
        ("SetBudget", crate::budgets::budget("food", 500)),
        ("DeleteBudget", Value::Null),
    ];
    for (name, request) in flows {
        let mut died = 0;
        for step in 0.. {
            let world = started().await;
            world.synced(Vec::new()).await;
            let request = if request.is_null() {
                let id = world.one("SELECT id FROM insight.budget");
                json!({ "budgetId": id, "etag": "1" })
            } else {
                request.clone()
            };
            let watched = mortal(&world, step);
            let body = request.clone();
            let first = tokio::spawn(async move { watched.ask(name, 7, body).await.unwrap() });
            let lived = first.await.is_ok();
            let one = world.ask(name, 7, request.clone()).await.unwrap();
            assert_eq!(world.ask(name, 7, request).await.unwrap(), one);
            let versions = world.one(
                "SELECT (SELECT coalesce(sum(etag), 0) FROM insight.entry)
                    + (SELECT coalesce(sum(etag), 0) FROM insight.budget)",
            );
            // Two entries and one budget, and one change.
            assert_eq!(versions, "4", "{name} at step {step}");
            if lived {
                break;
            }
            died += 1;
        }
        assert!(died > 0, "{name} has no boundary");
    }
}

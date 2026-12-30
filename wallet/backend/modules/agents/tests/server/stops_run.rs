// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One flow run with a stop at each boundary, and what it left.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::PartyId;

use crate::stops::Flow;
use crate::world::{ME, World};

/// Ends the program at the given step boundary, counted from 1, and once only.
struct StopAt(AtomicU32, Reached);

pub(crate) type Reached = Arc<Mutex<BTreeSet<(String, String)>>>;

impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        let named = (boundary.flow.to_owned(), boundary.step.to_owned());
        self.1.lock().unwrap().insert(named);
        let left = self.0.load(Ordering::SeqCst);
        self.0.store(left.saturating_sub(1), Ordering::SeqCst);
        assert!(left != 1, "stopped at {} {}", boundary.flow, boundary.step);
    }
}

/// Everything that counts as an effect, without the generated IDs.
fn shape(world: &World) -> (String, BTreeSet<String>) {
    let database = world.db.ask(
        "SELECT concat_ws(' | ', \
         (SELECT string_agg(concat_ws(':', party_id, state, payout_account_ref IS NULL, \
             training_passed_at IS NOT NULL, deposit_wallet_id, cardinality(contract_approved_by), \
             deposit_returned_at IS NOT NULL, training_reminded_for IS NOT NULL), \
             ',' ORDER BY party_id) FROM agents.agent), \
         (SELECT string_agg(concat_ws(':', agent_id, state, float_wallet_id, float_restricted, \
             float_warned), ',' ORDER BY number) FROM agents.outlet), \
         (SELECT count(*) || ':' || count(unbound_at) FROM agents.outlet_device), \
         (SELECT count(*) || ':' || count(voided_at) FROM agents.outlet_code), \
         (SELECT count(*) FROM agents.visit), \
         (SELECT string_agg(concat_ws(':', party_id, active), ',' ORDER BY party_id) \
             FROM agents.assistant), \
         (SELECT count(*) FROM agents.training_attempt), \
         (SELECT count(*) FROM agents.request), \
         (SELECT count(*) FROM agents.class_notice), \
         (SELECT count(*) FROM agents.kit_outbox), \
         (SELECT string_agg(concat_ws(':', party_id, close_state), ',' ORDER BY party_id) \
             FROM agents.shift), \
         (SELECT count(*) || ':' || count(done_at) FROM agents.errand), \
         (SELECT string_agg(concat_ws(':', kind, state, movement_id, handover, reviewed), ',' ORDER BY quote_id) \
             FROM agents.cash_service), \
         (SELECT count(*) FROM agents.cash_entry), \
         (SELECT string_agg(concat_ws(':', amount_minor, movement_id), ',') \
             FROM agents.commission_payout), \
         (SELECT string_agg(state, ',') FROM agents.rebalance), \
         (SELECT string_agg(concat_ws(':', wallet_id, state, amount_minor, approval_no), ',' \
             ORDER BY wallet_id) FROM agents.termination_payout), \
         (SELECT string_agg(concat_ws(':', kind, outlet_id), ',' ORDER BY kind, outlet_id) \
             FROM agents.signal), \
         (SELECT string_agg(state, ',') FROM agents.registration), \
         (SELECT count(*) FROM agents.card_handout), \
         (SELECT count(*) || ':' || coalesce(sum(net_minor), 0) FROM agents.float_flow), \
         (SELECT count(*) || ':' || coalesce(sum(net_minor), 0) FROM agents.commission))",
    );
    // What is told outside, once each; an ID of this run is left out.
    let calls = world.outside.state().calls.clone();
    let told = calls
        .iter()
        .map(|call| {
            let told = call.split(" agt_").next().unwrap_or_default();
            let told = if told.starts_with("quote ") {
                "quote"
            } else {
                told
            };
            let told = if told.starts_with("pay ") {
                "pay"
            } else {
                told
            };
            let told = told.split(" { request").next().unwrap_or_default();
            let told = told.split(" { amount").next().unwrap_or_default();
            let told = told.split(" { shift").next().unwrap_or_default();
            without_ids(told.split(" { due").next().unwrap_or_default())
        })
        .collect();
    (database, told)
}

/// A generated UUID differs from run to run.
fn without_ids(told: &str) -> String {
    told.split(' ')
        .map(|word| {
            let inner = word.trim_matches('"');
            let generated = inner.len() == 36 && inner.matches('-').count() == 4;
            if generated { "id" } else { word }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

async fn run(flow: &Flow, stop: u32, reached: &Reached) -> (Arc<World>, bool) {
    let mut world = World::new().await;
    world.outside.state().application = Some(agents::Application {
        party: PartyId::parse(ME).unwrap(),
        open_agent_application: true,
    });
    world.outside.state().score = 90;
    (flow.prepare)(&world);
    let watch = Arc::new(StopAt(AtomicU32::new(stop), Arc::clone(reached)));
    world.module.watched_by(Boundaries::watched(watch.clone()));
    let world = Arc::new(world);
    let mut alone = tokio::task::JoinSet::new();
    alone.spawn((flow.call)(Arc::clone(&world)));
    let first = alone.join_next().await.unwrap();
    // Only the call is stopped, never what takes up the rest.
    watch.0.store(0, Ordering::SeqCst);
    let stopped = match first {
        Ok(()) => false,
        Err(failed) => {
            let panic = failed.into_panic();
            let message = panic.downcast_ref::<String>().cloned().unwrap_or_default();
            assert!(
                message.starts_with("stopped at"),
                "{}: {message}",
                flow.name
            );
            (flow.call)(Arc::clone(&world)).await;
            true
        }
    };
    let done = world.module.tend(&mut world.context(), 10).await;
    assert!(done.is_ok(), "{}", flow.name);
    (world, stopped)
}

/// Every stop of one flow; what differs from the whole run.
pub(crate) async fn every_stop(flow: &'static Flow, reached: Reached) -> Vec<String> {
    let mut wrong = Vec::new();
    let whole = shape(&run(flow, 0, &reached).await.0);
    let mut stops = 0_u32;
    loop {
        let (world, stopped) = run(flow, stops + 1, &reached).await;
        if !stopped {
            break;
        }
        stops += 1;
        let left = shape(&world);
        if left != whole {
            wrong.push(format!(
                "{} stop {stops}: {left:?} not {whole:?}",
                flow.name
            ));
        }
        assert!(stops < 40, "{} never runs through", flow.name);
    }
    if stops == 0 {
        wrong.push(format!("{} has no boundary", flow.name));
    }
    wrong
}

/// The boundaries the source names; those of one change are named by their operation.
pub(crate) fn named_in_source() -> BTreeSet<(String, String)> {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut named = BTreeSet::new();
    for file in std::fs::read_dir(source).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        for call in text.split("Boundary::new(").skip(1) {
            let mut quoted = call.split('"');
            if quoted.next().is_some_and(|before| before.trim().is_empty())
                && let (Some(flow), Some(_), Some(step)) =
                    (quoted.next(), quoted.next(), quoted.next())
            {
                named.insert((flow.to_owned(), step.to_owned()));
            }
        }
    }
    named
}

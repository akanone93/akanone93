// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stop at every step boundary of every flow with several steps, then the repeat and the run
//! that takes up what is left: the same state as after one whole run.

use core::future::Future;
use core::pin::Pin;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::testing::Ask;
use kit_contract::{Approval, Caller};
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::seed;
use crate::world::{ME, World};

/// Ends the program at the given step boundary, counted from 1, and once only.
struct StopAt(AtomicU32);

impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        let left = self.0.load(Ordering::SeqCst);
        self.0.store(left.saturating_sub(1), Ordering::SeqCst);
        assert!(left != 1, "stopped at {} {}", boundary.flow, boundary.step);
    }
}

type Run = Pin<Box<dyn Future<Output = ()> + Send>>;

/// One flow: its situation and the call that runs it, which a repeat runs again.
struct Flow {
    name: &'static str,
    prepare: fn(&World),
    call: fn(Arc<World>) -> Run,
}

fn send(world: Arc<World>, ask: Ask, name: &'static str, request: Value) -> Run {
    Box::pin(async move {
        let done = world.send(ask, name, 1, request).await;
        assert!(done.is_ok(), "{name}: {done:?}");
    })
}

fn owner(name: &str, approval: &[Approval]) -> Ask {
    World::ask(name, Caller::Agent, approval)
}

fn staff(name: &str) -> Ask {
    World::ask(
        name,
        Caller::Staff,
        &[Approval::Permission, Approval::Reason],
    )
}

fn outlet() -> String {
    seed::outlet(1)
}

fn network(world: &World) {
    world.network();
}

/// One agent in training, with an outlet that lacks only the last step.
fn training(world: &World, passed: bool, device: bool) {
    world.agent(ME, "training");
    let mut rows = vec![seed::outlet_row(1, ME)];
    rows.extend(seed::equip_rows(1));
    rows.pop();
    if !device {
        rows.remove(1);
    }
    if !passed {
        rows.push("UPDATE agents.agent SET training_passed_at = NULL".to_owned());
    }
    world.by_hand(&rows);
}

const FLOWS: &[Flow] = &[
    Flow {
        name: "Apply",
        prepare: |_| {},
        call: |world| {
            let request = json!({"applicationId": "app_01m8qedc00e008000000000001",
                "classCode": "retail", "payoutAccountRef": "xac_01m8qedc00e008000000000001",
                "wishedOutlets": [{"publicName": "a", "addressText": "b", "location":
                    {"latitude": "9.0100", "longitude": "38.7600", "accuracyMetres": 10,
                        "measuredAt": "2026-12-01T09:15:04.120Z"}}]});
            send(world, owner("Apply", &[]), "Apply", request)
        },
    },
    Flow {
        name: "ApproveContract",
        prepare: |world| {
            world.network();
            world.by_hand(&[format!(
                "UPDATE agents.agent SET super_agent_id = '{ME}' WHERE party_id LIKE '%r'"
            )]);
        },
        call: |world| {
            let ask = World::ask(
                "ApproveContract",
                Caller::Staff,
                &[Approval::FourEyes, Approval::Reason],
            )
            .another();
            let request = json!({"agentId": "pty_01jv000000e00800000000000r",
                "contractVersion": "v1", "reasonCode": "checked"});
            send(world, ask, "ApproveContract", request)
        },
    },
    Flow {
        name: "SubmitTest",
        prepare: |world| training(world, false, true),
        call: |world| {
            let request = json!({"courseVersion": "v1",
                "answers": [{"questionCode": "q1", "answerCode": "a"}]});
            send(world, owner("SubmitTest", &[]), "SubmitTest", request)
        },
    },
    Flow {
        name: "BindDevice",
        prepare: |world| training(world, true, false),
        call: |world| {
            let request = json!({"outletId": outlet(), "deviceId": seed::DEVICE,
                "action": "AGENT_DEVICE_ACTION_BIND"});
            let ask = owner("BindDevice", &[Approval::Approve]);
            send(world, ask, "BindDevice", request)
        },
    },
    Flow {
        name: "RecordVisit",
        prepare: |world| training(world, true, true),
        call: |world| {
            let request = json!({"agentId": ME, "outletId": outlet(),
                "kind": "AGENT_VISIT_KIND_ROUTINE", "result": "AGENT_VISIT_RESULT_PLANNED",
                "plannedDate": "2026-12-01", "reasonCode": "visit"});
            send(world, staff("RecordVisit"), "RecordVisit", request)
        },
    },
    Flow {
        name: "ReplaceOutletCode",
        prepare: |world| training(world, true, true),
        call: |world| {
            let ask = owner("ReplaceOutletCode", &[Approval::Approve]);
            let request = json!({"outletId": outlet()});
            send(world, ask, "ReplaceOutletCode", request)
        },
    },
    Flow {
        name: "SetOutletStatus",
        prepare: network,
        call: |world| {
            let request = json!({"outletId": outlet(), "action": "AGENT_OUTLET_ACTION_SUSPEND",
                "reasonCode": "risk_case"});
            send(world, staff("SetOutletStatus"), "SetOutletStatus", request)
        },
    },
    Flow {
        name: "SetAgentStatus",
        prepare: network,
        call: |world| {
            let request = json!({"agentId": ME, "action": "AGENT_STATUS_ACTION_SUSPEND",
                "reasonCode": "risk_case"});
            send(world, staff("SetAgentStatus"), "SetAgentStatus", request)
        },
    },
    Flow {
        name: "AddOutlet",
        prepare: network,
        call: |world| {
            let request = json!({"publicName": "a", "addressText": "b", "location":
                {"latitude": "9.0100", "longitude": "38.7600", "accuracyMetres": 10,
                    "measuredAt": "2026-12-01T09:15:04.120Z"}});
            let ask = owner("AddOutlet", &[Approval::Approve]);
            send(world, ask, "AddOutlet", request)
        },
    },
    Flow {
        name: "AddAssistant",
        prepare: network,
        call: |world| {
            let request = json!({"outletId": outlet(), "partyId": kit_contract::testing::COMPANY,
                "rights": ["AGENT_RIGHT_CASH"],
                "limitPerService": {"currencyCode": "ETB", "minorUnits": "1"},
                "limitPerDay": {"currencyCode": "ETB", "minorUnits": "2"}});
            let ask = owner("AddAssistant", &[Approval::Approve]);
            send(world, ask, "AddAssistant", request)
        },
    },
    Flow {
        name: "RemoveAssistant",
        prepare: network,
        call: |world| {
            let request =
                json!({"outletId": outlet(), "partyId": kit_contract::testing::OTHER_PERSON});
            let ask = owner("RemoveAssistant", &[Approval::Approve]);
            send(world, ask, "RemoveAssistant", request)
        },
    },
    Flow {
        name: "EndPayoutAccount",
        prepare: network,
        call: |world| {
            let request = json!({"destinationId": "dst1"});
            send(
                world,
                owner("EndPayoutAccount", &[]),
                "EndPayoutAccount",
                request,
            )
        },
    },
    Flow {
        name: "PrepareFloatTransfer",
        prepare: funded,
        call: |world| {
            let mut request = money_request();
            request["toOutletId"] = json!(seed::outlet(2));
            let ask = owner("PrepareFloatTransfer", &[]);
            send(world, ask, "PrepareFloatTransfer", request)
        },
    },
    Flow {
        name: "PrepareFloatWithdrawal",
        prepare: funded,
        call: |world| {
            let ask = owner("PrepareFloatWithdrawal", &[]);
            send(world, ask, "PrepareFloatWithdrawal", money_request())
        },
    },
    Flow {
        name: "Advance",
        prepare: |world| {
            training(world, true, true);
            let mut values = seed::values();
            values.classes[0].deposit_minor = Some(500);
            world.outside.state().values = Some(values);
            world
                .outside
                .state()
                .balances
                .insert(seed::wallet(1).to_string(), 500);
        },
        call: |world| {
            Box::pin(async move {
                let party = PartyId::parse(ME).unwrap();
                let done = world.module.advance(&mut world.context(), party).await;
                assert!(done.is_ok());
            })
        },
    },
    Flow {
        name: "Tend",
        prepare: |world| {
            world.network();
            world.by_hand(&[format!(
                "UPDATE agents.outlet SET state = 'paused', state_until = now() \
                 WHERE outlet_id = '{}'",
                outlet()
            )]);
            world.by_hand(&[format!(
                "UPDATE agents.outlet SET float_restricted = true WHERE outlet_id = '{}'",
                seed::outlet(2)
            )]);
            world.by_hand(&[
                format!(
                    "UPDATE agents.agent SET training_due_at = now() + interval '1 day' \
                     WHERE party_id = '{ME}'"
                ),
                "UPDATE agents.agent SET state = 'approved' WHERE party_id LIKE '%r'".to_owned(),
                format!(
                    "UPDATE agents.agent SET state = 'terminating', deposit_wallet_id = '{}' \
                     WHERE party_id LIKE '%r'",
                    seed::wallet(9)
                ),
            ]);
            let mut values = seed::values();
            values.narrowings = vec![agents::Narrowing {
                class_code: "retail".to_owned(),
                services: vec![agents::Kind::CashOut],
                from: seed::now(),
            }];
            world.outside.state().values = Some(values);
        },
        call: |world| {
            Box::pin(async move {
                let done = world.module.tend(&mut world.context(), 10).await;
                assert!(done.is_ok());
            })
        },
    },
    Flow {
        name: "Shifts",
        prepare: |world| {
            world.network();
            world.by_hand(&[seed::shift_row(1, ME)]);
        },
        call: |world| {
            Box::pin(async move {
                let done = world.module.tend(&mut world.context(), 10).await;
                assert!(done.is_ok());
            })
        },
    },
    Flow {
        name: "CashIn",
        prepare: crate::cash_in::counter,
        call: |world| {
            let ask = owner("PrepareCashIn", &[]);
            send(world, ask, "PrepareCashIn", crate::cash_in::deposit(500))
        },
    },
    Flow {
        name: "CashInEnded",
        prepare: |world| {
            crate::cash_in::counter(world);
            world.by_hand(&[crate::cash_in::service_row("cash_in")]);
        },
        call: |world| {
            Box::pin(async move {
                let quote = crate::cash_in::QUOTE_ROW;
                let quote = json!({"quote": {"quoteId": quote}});
                crate::cash_in::ended(&world, &quote, true).await;
                let done = world.module.tend(&mut world.context(), 10).await;
                assert!(done.is_ok());
            })
        },
    },
    Flow {
        name: "HandOver",
        prepare: |world| {
            world.network();
            world.by_hand(&crate::stage::completed_cash_out(crate::stage::CUSTOMER));
            world.by_hand(
                &["UPDATE agents.errand SET due_at = '2026-12-01T09:00:00Z' \
                             WHERE kind = 'handover_due'"
                    .to_owned()],
            );
        },
        call: |world| {
            Box::pin(async move {
                let done = world.module.tend(&mut world.context(), 10).await;
                assert!(done.is_ok());
            })
        },
    },
    Flow {
        name: "Payout",
        prepare: |world| {
            world.network();
            world.by_hand(&[crate::cash_in::service_row("cash_in")]);
            world.by_hand(&[
                "UPDATE agents.cash_service SET business_date = '2026-11-30'".to_owned(),
            ]);
            world.by_hand(&[format!(
                "SELECT agents.movement_ended('{}', '{}', true, '2026-12-01T09:15:04.120Z', 600)",
                crate::cash_in::QUOTE_ROW,
                crate::cash_in::MOVEMENT
            )]);
        },
        call: |world| {
            Box::pin(async move {
                let done = world.module.tend(&mut world.context(), 10).await;
                assert!(done.is_ok());
            })
        },
    },
    Flow {
        name: "Rebalancing",
        prepare: |world| {
            world.network();
            world.by_hand(&crate::rebalance::request_rows(2, Some(1)));
            world.by_hand(&["SELECT agents.errand('rb_late', request_id::text, '', \
                             '2026-12-01T09:00:00Z') FROM agents.rebalance"
                .to_owned()]);
        },
        call: |world| {
            Box::pin(async move {
                let done = world.module.tend(&mut world.context(), 10).await;
                assert!(done.is_ok());
            })
        },
    },
    Flow {
        name: "WatchFloat",
        prepare: network,
        call: |world| {
            Box::pin(async move {
                let id = kit_ids::OutletId::parse(&outlet()).unwrap();
                let done = world.module.watch_float(&mut world.context(), id).await;
                assert!(done.is_ok());
            })
        },
    },
];

fn funded(world: &World) {
    world.network();
    let balance = seed::wallet(1).to_string();
    world.outside.state().balances.insert(balance, 1_000_000);
}

fn money_request() -> Value {
    json!({"outletId": outlet(), "amount": {"currencyCode": "ETB", "minorUnits": "100"},
        "fix": {"latitude": "9.0100", "longitude": "38.7600", "accuracyMetres": 10,
            "measuredAt": "2026-12-01T09:15:04.120Z", "source": "AGENT_LOCATION_SOURCE_DEVICE"}})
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
         (SELECT string_agg(state, ',') FROM agents.rebalance))",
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
            told.split(" { due").next().unwrap_or_default().to_owned()
        })
        .collect();
    (database, told)
}

async fn run(flow: &Flow, stop: u32) -> (Arc<World>, bool) {
    let mut world = World::new().await;
    world.outside.state().application = Some(agents::Application {
        party: PartyId::parse(ME).unwrap(),
        open_agent_application: true,
    });
    world.outside.state().score = 90;
    (flow.prepare)(&world);
    let watch = Arc::new(StopAt(AtomicU32::new(stop)));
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

// Verifies: AGT-001, AGT-003, AGT-008, AGT-011, AGT-113.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_and_the_repeat_have_one_effect() {
    let mut wrong = Vec::new();
    for flow in FLOWS {
        let whole = shape(&run(flow, 0).await.0);
        let mut stops = 0_u32;
        loop {
            let (world, stopped) = run(flow, stops + 1).await;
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
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

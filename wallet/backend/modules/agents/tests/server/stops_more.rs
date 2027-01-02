// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The flows of the hooks, the assisted services, supervision and the end of a contract, for
//! the stop test.

use std::sync::Arc;

use kit_contract::{Approval, Caller, Module};
use kit_ids::{ApplicationId, DeviceId, Instant, MovementId, OutletId, PartyId};
use serde_json::json;

use crate::assisted::{card, print};
use crate::cash_in::{MOVEMENT, counter, deposit};
use crate::seed;
use crate::served::{quoted, with_sender};
use crate::stage::CUSTOMER;
use crate::stops::{Flow, Run, network, owner, send};
use crate::world::{ME, World};

fn outlet_id() -> OutletId {
    OutletId::parse(&seed::outlet(1)).unwrap()
}

/// The counter of the first outlet with every counter service, and money in its float.
fn helping(world: &World) {
    counter(world);
    world.by_hand(&["UPDATE agents.outlet SET services = \
                     '{cash_in,cash_out,card_handout,balance_print,registration}'"
        .to_owned()]);
}

fn tended(world: Arc<World>) -> Run {
    Box::pin(async move {
        for _ in 0..2 {
            let done = world.module.tend(&mut world.context(), 10).await;
            assert!(done.is_ok());
        }
    })
}

fn hook<F, D>(world: Arc<World>, call: F) -> Run
where
    F: FnOnce(Arc<World>) -> D + Send + 'static,
    D: core::future::Future<Output = bool> + Send + 'static,
{
    Box::pin(async move { assert!(call(world).await) })
}

/// An agent whose end is approved, with money in a float and in the deposit.
fn ending(world: &World) {
    world.network();
    world.by_hand(&[
        format!(
            "UPDATE agents.agent SET state = 'terminating', deposit_minor = 500, \
             deposit_currency = 'ETB', deposit_wallet_id = '{}', \
             payout_account_ref = 'xac_01m8qedc00e008000000000001' WHERE party_id = '{ME}'",
            seed::wallet(9)
        ),
        format!(
            "UPDATE agents.termination SET account_ref = 'xac_01m8qedc00e008000000000001', \
             approved_by = '{{stf_01m8qedc00e008000000000001,stf_01m8qedc00e008000000000002}}', \
             approval_no = 1 WHERE agent_row = (SELECT row_id FROM agents.agent \
             WHERE party_id = '{ME}')"
        ),
    ]);
    let mut outside = world.outside.state();
    outside.balances.insert(seed::wallet(1).to_string(), 900);
    outside.balances.insert(seed::wallet(9).to_string(), 500);
}

pub(crate) const FLOWS: &[Flow] = &[
    Flow {
        name: "CashOut",
        prepare: helping,
        call: |world| {
            let request = crate::cash_out::at_counter(600);
            send(
                world,
                owner("PrepareCashOut", &[]),
                "PrepareCashOut",
                request,
            )
        },
    },
    Flow {
        name: "CashInOther",
        prepare: helping,
        call: |world| {
            let mut request = deposit(500);
            request["payer"] = json!("AGENT_PAYER_OTHER");
            request["payerName"] = json!("n");
            request["payerDocumentType"] = json!("national_id");
            request["payerDocumentNumber"] = json!("123");
            send(world, owner("PrepareCashIn", &[]), "PrepareCashIn", request)
        },
    },
    Flow {
        name: "ServeFromFloat",
        prepare: crate::served::serving,
        call: |world| {
            let ask = World::ask("ServeFromFloat", Caller::System, &[Approval::Session]);
            let mut request = with_sender(quoted("CLAIM_TRANSFER"));
            request["receiptPhone"] = json!("+251911000000");
            let ask = ask.from_module(Module::Transfers);
            send(world, ask, "ServeFromFloat", request)
        },
    },
    Flow {
        name: "ServiceWaits",
        prepare: |world| {
            crate::served::serving(world);
            world.by_hand(&[crate::served::waiting_row()]);
        },
        call: |world| {
            hook(world, |world| async move {
                let (quote, movement) = crate::served::ids();
                let mut context = world.context();
                let done = world.module.service_waits(&mut context, quote, movement);
                done.await.is_ok()
            })
        },
    },
    Flow {
        name: "OwnDeal",
        prepare: |world| {
            helping(world);
            world.outside.state().customer = Some(PartyId::parse(ME).unwrap());
        },
        call: |world| {
            hook(world, |world| async move {
                let done = world.agent_does("PrepareCashIn", 1, deposit(500)).await;
                done.is_err()
            })
        },
    },
    Flow {
        name: "UnconfirmedCash",
        prepare: |world| {
            world.network();
            world.by_hand(&crate::stage::completed_cash_out(CUSTOMER));
            world.by_hand(&["SELECT agents.errand('review', quote_id, '', \
                             '2026-12-01T09:00:00Z') FROM agents.cash_service"
                .to_owned()]);
        },
        call: tended,
    },
    Flow {
        name: "Deposit",
        prepare: |world| {
            world.agent(ME, "approved");
            world.by_hand(&["UPDATE agents.agent SET deposit_minor = 500, \
                             deposit_currency = 'ETB'"
                .to_owned()]);
        },
        call: |world| {
            hook(world, |world| async move {
                let party = PartyId::parse(ME).unwrap();
                world
                    .module
                    .advance(&mut world.context(), party)
                    .await
                    .is_ok()
            })
        },
    },
    Flow {
        name: "PrintBalance",
        prepare: helping,
        call: |world| {
            let ask = owner("PrintBalance", &[]);
            send(world, ask, "PrintBalance", print("123456"))
        },
    },
    Flow {
        name: "CardHandout",
        prepare: helping,
        call: |world| {
            let ask = owner("RecordCardHandout", &[]);
            send(world, ask, "RecordCardHandout", card("100001"))
        },
    },
    Flow {
        name: "Registration",
        prepare: helping,
        call: |world| {
            hook(world, |world| async move {
                let application = ApplicationId::parse("app_01m8qedc00e008000000000004").unwrap();
                let customer = PartyId::parse(CUSTOMER).unwrap();
                let mut context = world.context();
                let module = &world.module;
                let done = module.first_used(&mut context, application, customer, outlet_id());
                done.await.is_ok()
            })
        },
    },
    Flow {
        name: "Complaint",
        prepare: network,
        call: |world| {
            hook(world, |world| async move {
                let mut context = world.context();
                // A repeat of a signal is one more signal; it counts, it moves nothing.
                let seen = world.db.ask("SELECT count(*) FROM agents.signal");
                seen != "0"
                    || world
                        .module
                        .complaint(&mut context, outlet_id())
                        .await
                        .is_ok()
            })
        },
    },
    Flow {
        name: "Supervision",
        prepare: |world| {
            world.network();
            world.by_hand(&[format!(
                "INSERT INTO agents.signal (kind, outlet_id, at) SELECT 'complaint', '{}', \
                 '2026-12-01T09:00:00Z' FROM generate_series(1, 4)",
                seed::outlet(1)
            )]);
        },
        call: tended,
    },
    Flow {
        name: "FloatMoved",
        prepare: network,
        call: |world| {
            hook(world, |world| async move {
                let movement = MovementId::parse(MOVEMENT).unwrap();
                let at = Instant::from_unix_millis(seed::NOW).unwrap();
                let mut context = world.context();
                let module = &world.module;
                let done = module.float_moved(&mut context, outlet_id(), movement, at, 500);
                done.await.is_ok()
            })
        },
    },
    Flow {
        name: "Reversed",
        prepare: network,
        call: |world| {
            hook(world, |world| async move {
                let movement = MovementId::parse(MOVEMENT).unwrap();
                let mut context = world.context();
                let done = world.module.movement_reversed(&mut context, movement);
                done.await.is_ok()
            })
        },
    },
    Flow {
        name: "Onboarding",
        prepare: network,
        call: |world| {
            hook(world, |world| async move {
                let application = ApplicationId::parse("app_01jv000000e00800000000000r").unwrap();
                let mut context = world.context();
                let module = &world.module;
                let done = module.onboarding_ended(&mut context, application, true);
                done.await.is_ok()
            })
        },
    },
    Flow {
        name: "DeviceRemoved",
        prepare: network,
        call: |world| {
            hook(world, |world| async move {
                let device = DeviceId::parse(seed::DEVICE).unwrap();
                let mut context = world.context();
                let done = world.module.device_removed(&mut context, device);
                done.await.is_ok()
            })
        },
    },
    Flow {
        name: "Close",
        prepare: network,
        call: |world| {
            hook(world, |world| async move {
                let party = PartyId::parse(kit_contract::testing::OTHER_PERSON).unwrap();
                let mut context = world.context();
                world.module.close_party(&mut context, party).await == Ok(true)
            })
        },
    },
    Flow {
        name: "Terminate",
        prepare: network,
        call: |world| {
            let approval = [Approval::FourEyes, Approval::Reason];
            let ask = World::ask("Terminate", Caller::Staff, &approval);
            let request = json!({"agentId": ME, "reasonCode": "requested"});
            send(world, ask, "Terminate", request)
        },
    },
    Flow {
        name: "Ending",
        prepare: ending,
        call: tended,
    },
    Flow {
        name: "EndingFailed",
        prepare: |world| {
            ending(world);
            world.outside.state().yes.insert("payout_fails");
        },
        call: tended,
    },
    Flow {
        name: "EndingUnverified",
        prepare: |world| {
            ending(world);
            world.outside.state().yes.insert("unverified");
        },
        call: tended,
    },
];

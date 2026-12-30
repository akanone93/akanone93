// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module over its database passes the checks of its interface, for the operations that it
//! has built.

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::{Cause, DbError};
use transfers::*;

use crate::world::{Engine, ME, NEWCOMER, Names, World, payee_id};

const BUILT: [&str; 8] = [
    "ResolveReceiver",
    "ListPayees",
    "AddPayee",
    "RemovePayee",
    "CheckPayee",
    "Prepare",
    "SetInstantPayments",
    "ListEvidence",
];

kit_db::queries! {
    module = "transfer", list = COUNTS;
    read Effects = "tests/queries/effects.sql": () -> (i64);
}

async fn situation(given: &str) -> World {
    let world = World::new().await;
    world.payee(9, NEWCOMER, 6, true);
    match given {
        "a payee is saved" => {
            world.payee(1, ME, 2, true);
            world.payee(2, ME, 6, true);
            world.around.state().people.push(Person {
                party_id: NEWCOMER.to_owned(),
                name: "Abeba Bekele".to_owned(),
                phones: Vec::new(),
                wallet: None,
            });
        }
        "the payee is blocked" | "the payee is removed" => {
            world.payee(1, ME, 2, true);
            let state = given.rsplit(' ').next().unwrap();
            world.owner(&format!(
                "UPDATE transfer.payee SET state = '{state}' WHERE id = '{}'",
                payee_id(1)
            ));
        }
        "the lookup limit is reached" => {
            for n in 0..10_u32 {
                world.owner(&format!(
                    "INSERT INTO transfer.lookup (party_id, value_hash) \
                     VALUES ('{ME}', sha256('{n}'))"
                ));
            }
        }
        "the network gives no answer" => {
            let mut state = world.around.state();
            state.names = Names::Down;
            state.rules.stop_on_timeout = true;
        }
        "instant payments are off" => world.owner(&format!(
            "INSERT INTO transfer.preference (party_id, instant_out) VALUES ('{ME}', false)"
        )),
        "a movement of a quote" => evidence(&world),
        _ => {}
    }
    if given.is_empty() {
        world.payee(1, ME, 2, true);
    }
    world.owner(&format!(
        "INSERT INTO transfer.preference (party_id, findable_by) VALUES \
         ('{}', 'nobody') ON CONFLICT (party_id) DO NOTHING",
        crate::world::HIDDEN
    ));
    world.around.state().engine = Engine::Carries;
    world
}

/// One prepared payment with its movement.
fn evidence(world: &World) {
    world.payee(1, ME, 2, true);
    world.owner(&format!(
        "INSERT INTO transfer.name_check (id, payee_id, party_id, result, target_hash) VALUES \
         ('00000000-0000-4000-8000-0000000000c1', '{0}', '{ME}', 'match', sha256('t')); \
         UPDATE transfer.payee SET last_check_id = '00000000-0000-4000-8000-0000000000c1' \
         WHERE id = '{0}'; \
         INSERT INTO transfer.prepared (quote_id, party_id, payee_id, check_id, confirmed, \
         movement_type, amount, currency) VALUES ('qte_01m8qedc00e008000000000001', '{ME}', \
         '{0}', '00000000-0000-4000-8000-0000000000c1', false, 'p2p_transfer', 50000, 'ETB'); \
         INSERT INTO transfer.movement_link (quote_id, movement_id) VALUES \
         ('qte_01m8qedc00e008000000000001', 'mov_01m8qedc00e008000000000001')",
        payee_id(1)
    ));
}

struct Real {
    world: World,
    before: usize,
}

async fn effects(world: &World) -> usize {
    let mut context = world.context();
    let count = context.read_boxed(|tx| Box::pin(async move { tx.optional::<Effects>(()).await }));
    let count: Result<_, DbError> = count.await;
    usize::try_from(count.unwrap().unwrap().0).unwrap()
}

enum Stop {
    Halted(Halted),
    Database,
}

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

macro_rules! calls {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = $door.world.module.$method(&mut context, &admitted, request);
        let answer = answer.await.map_err(|no| no.pass())?;
        Ok(leave(&answer))
    }};
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let module = &$door.world.module;
        let mut context = $door.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = module.$method(tx, admitted, request).await;
                    answer.map_err(|no| Stop::Halted(no.pass().into()))
                })
            })
            .await
            .map_err(|stop| match stop {
                Stop::Halted(halted) => halted,
                Stop::Database => unreachable!("the database did not answer"),
            })?;
        Ok(leave(&answer))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "ResolveReceiver" => calls!(self, call, request, ResolveReceiver, resolve_receiver),
            "ListPayees" => calls!(self, call, request, ListPayees, list_payees),
            "AddPayee" => calls!(self, call, request, AddPayee, add_payee),
            "CheckPayee" => calls!(self, call, request, CheckPayee, check_payee),
            "Prepare" => calls!(self, call, request, Prepare, prepare),
            "ListEvidence" => calls!(self, call, request, ListEvidence, list_evidence),
            "RemovePayee" => writes!(self, call, request, RemovePayee, remove_payee),
            "SetInstantPayments" => {
                writes!(
                    self,
                    call,
                    request,
                    SetInstantPayments,
                    set_instant_payments
                )
            }
            other => unreachable!("not built: {other}"),
        }
    }
}

struct Database;

impl Bench for Database {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = situation(given).await;
        let before = effects(&world).await;
        Real { world, before }
    }

    async fn effects(&self, door: &Real) -> usize {
        effects(&door.world).await.saturating_sub(door.before)
    }
}

// Verifies: TRF-002, TRF-007, TRF-008, TRF-010, TRF-029 (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    let elsewhere = [
        "1807", "1810", "1811", "1812", "1820", "1821", "1822", "1830", "1831", "1832", "1833",
        "WLT-1834", "1840", "1841", "1842",
    ];
    let findings = Box::pin(suite::run_only(&Database, &BUILT, &elsewhere)).await;
    assert_eq!(findings, Vec::<String>::new());
}

impl kit_contract::suite::Stops for Database {
    fn stop_at(&self, door: &Real, nth: u32) {
        door.world.stop.arm(nth);
    }

    async fn restart(&self, _: &Real) {}
}

// Verifies: VER-051, VER-053 (F).
#[tokio::test(flavor = "multi_thread")]
async fn every_change_survives_a_stop_at_each_of_its_boundaries() {
    let built = |operation: &&Operation| BUILT.contains(&operation.name);
    let table: Vec<Operation> = OPERATIONS.iter().filter(built).copied().collect();
    let bench = &Database;
    let run = kit_contract::suite::stops(bench, table.leak(), transfers::CASES);
    let stopped = Box::pin(run).await;
    assert_eq!(stopped.findings, Vec::<String>::new());
    // Where a change runs in the transaction of its caller, that one is the boundary.
    assert!(stopped.stops >= 16, "{stopped:?}");
}

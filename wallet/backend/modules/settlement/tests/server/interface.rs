// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module over its database passes the checks of its interface. The batches of the samples are written by the owner of the database.

#![allow(clippy::panic, reason = "a test may stop at a broken answer")]

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Declared, Door, Halted, Operation, enter, leave};
use kit_db::{Cause, DbError};
use kit_ids::Instant;
use settlement::*;

use crate::database::owner;
use crate::world::{MERCHANT, PARTY, World, agreement, entry, fresh_movement, line};

kit_db::queries! {
    module = "settlement", list = COUNTS;
    read Effects = "tests/queries/effects.sql": () -> (i64);
}

fn batch(world: &World, end: u32, state: &str) {
    // A batch with a warning was released by two people.
    let (decided, first, second) = match state {
        "held" => ("NULL", "NULL", "NULL"),
        "approved" => ("'staff'", "'stf_a'", "'stf_b'"),
        _ => ("'rule'", "NULL", "NULL"),
    };
    let warnings = match state {
        "held" | "approved" => "{first_payout}",
        _ => "{}",
    };
    let movement = "'mov_01m8qedc00e008000000000001'";
    let (attempt, movement, paid) = match state {
        "paid" => (1, movement, "'2026-12-01T09:15:04.120Z'"),
        "paying" => (1, "NULL", "NULL"),
        _ => (0, "NULL", "NULL"),
    };
    let id = format!("stb_01m8qedc00e00800000000000{end}");
    let row = format!(
        "INSERT INTO settlement.batch (cause_id, id, number, counterparty, currency, \
         agreement_id, agreement_version, party_id, account_id, kind, seq_from, seq_to, \
         cut_at, closed_at, business_date, gross, fees, taxes, refunds, chargebacks, \
         reserve_released, debt_recovered, reserve_kept, payout, line_count, lines_hash, \
         warnings, money_step, state, decided_by, first_signer, second_signer, attempt, \
         movement_id, paid_at) \
         SELECT gen_random_uuid(), '{id}', 1, counterparty, currency, agreement_id, 1, \
         party_id, account_id, 'regular', 1001, 1217, '2026-11-30T23:00:00Z', \
         '2026-11-30T23:00:00Z', '2026-11-30', 8640000, 129600, 19440, 150000, 65000, \
         310000, 40000, 424548, 8121412, 217, decode(repeat('a1', 32), 'hex'), \
         '{warnings}', 100000000, '{state}', {decided}, {first}, {second}, {attempt}, \
         {movement}, {paid} FROM settlement.counterparty"
    );
    owner(world, "batch", &row);
    if attempt == 0 {
        return;
    }
    let outcome = match state {
        "paid" => "completed",
        _ => "pending",
    };
    let row = format!(
        "INSERT INTO settlement.payout (cause_id, batch_id, attempt, amount, currency, \
         pay_to, destination_id, outcome, movement_id) VALUES (gen_random_uuid(), '{id}', 1, \
         8121412, 'ETB', 'account', 'dst-1', '{outcome}', {movement})"
    );
    owner(world, "payout", &row);
}

/// The line and the part of the reserve of the paid batch of the samples.
fn contents(world: &World) {
    let line = "INSERT INTO settlement.batch_line (cause_id, batch_id, account_id, \
         account_seq, movement_id, kind, reference, order_reference, shop_id, gross, fee, \
         tax, net, posted_at) SELECT gen_random_uuid(), id, account_id, 1001, \
         'mov_01m8qedc00e008000000000011', 'payment', 'K7QM-4T2X-9PW', 'ORDER-77', \
         'sto_01m8qedc00e008000000000001', 40000, 600, 90, 39310, now() - interval '9 days' \
         FROM settlement.batch";
    owner(world, "batch_line", line);
    let reserve = "INSERT INTO settlement.reserve_item (cause_id, batch_id, counterparty, \
         currency, amount, release_on) SELECT gen_random_uuid(), id, counterparty, currency, \
         424548, '2027-02-28' FROM settlement.batch";
    owner(world, "reserve_item", reserve);
    world.parts.state().reserve = 424_548;
}

/// The batches and accounts that the sample needs.
fn stored(world: &World, given: &str) {
    crate::samples::stored(world, given);
    if given != "no payout account is active" {
        let row = format!(
            "INSERT INTO settlement.payout_account (cause_id, counterparty, destination_id, \
             party_id) VALUES (gen_random_uuid(), '{MERCHANT}', 'dst-1', '{PARTY}')"
        );
        owner(world, "payout_account", &row);
    }
    match given {
        "a batch is held" => batch(world, 2, "held"),
        "a batch is approved" => batch(world, 2, "approved"),
        "a payout is under way" => batch(world, 3, "paying"),
        _ => {
            batch(world, 1, "paid");
            contents(world);
        }
    }
}

/// The register, the ledger and `movement` as the sample needs them.
fn around(world: &World, given: &str) {
    let waiting = |id: &str| {
        let mut account = entry(id, MERCHANT, PARTY);
        account.active = false;
        account.usable_from = Instant::parse("2026-12-03T09:15:04.120Z").ok();
        account
    };
    crate::samples::around(world, given);
    let mut parts = world.parts.state();
    // Thirteen payments are not yet in a batch.
    if given != "nothing is unsettled" {
        parts.lines = vec![line(1218, 500_000, 7500, 1125)];
        parts
            .lines
            .extend((1219..=1230).map(|seq| line(seq, 0, 0, 0)));
    }
    parts.suspended = given == "the merchant is held";
    "2026-12-01".clone_into(&mut parts.today);
    parts.unknown_account = Some("xac_01m8qedc00e008000000000090".to_owned());
    let new = "xac_01m8qedc00e008000000000001";
    parts.accounts.insert(new.to_owned(), waiting(new));
    if given == "the payout account still waits" {
        parts.accounts.insert("dst-1".to_owned(), waiting("dst-1"));
    }
    if given.is_empty() {
        let movement_id = fresh_movement();
        parts.script.push_back(Payment::Pending { movement_id });
    }
}

async fn situation(given: &str) -> World {
    let world = World::new().await;
    let mut agreed = agreement(100, 50_000);
    (agreed.to_wallet, agreed.destination_id) = (false, None);
    agreed.instant = given != "payout at once is not agreed";
    let mut context = world.context();
    let done = world.module.put_agreement(&mut context, &agreed).await;
    done.unwrap().unwrap();
    stored(&world, given);
    around(&world, given);
    let next = Instant::parse("2099-12-01T23:00:00.000Z").unwrap();
    world.parts.state().next_payout = Some(next.unix_millis());
    world
}

async fn effects(world: &World) -> usize {
    let mut context = world.context();
    let count = context.read_boxed(|tx| Box::pin(async move { tx.optional::<Effects>(()).await }));
    let count: Result<_, DbError> = count.await;
    usize::try_from(count.unwrap().unwrap().0).unwrap()
}

struct Real {
    world: World,
    before: usize,
}

/// Why a transaction of a call was not completed.
enum Stop {
    Halted(Halted),
    Database,
}

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

impl Stop {
    fn halted(self) -> Halted {
        match self {
            Self::Halted(halted) => halted,
            Self::Database => panic!("the database did not answer"),
        }
    }
}

macro_rules! calls {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = $door.world.module.$method(&mut context, &admitted, request);
        let answer = answer.await.map_err(|no| Halted::from(no.pass()))?;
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
            .map_err(Stop::halted)?;
        Ok(leave(&answer))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "ListBatches" => calls!(self, call, request, ListBatches, list_batches),
            "GetBatch" => calls!(self, call, request, GetBatch, get_batch),
            "PreparePayOutNow" => {
                calls!(self, call, request, PreparePayOutNow, prepare_pay_out_now)
            }
            "PayOutNow" => calls!(self, call, request, PayOutNow, pay_out_now),
            "SetPayoutAccount" => {
                calls!(self, call, request, SetPayoutAccount, set_payout_account)
            }
            "ApproveBatch" => writes!(self, call, request, ApproveBatch, approve_batch),
            "HoldBatch" => writes!(self, call, request, HoldBatch, hold_batch),
            "ExportBatch" => calls!(self, call, request, ExportBatch, export_batch),
            "ListPositions" => calls!(self, call, request, ListPositions, list_positions),
            "GetPosition" => calls!(self, call, request, GetPosition, get_position),
            "PayCounterparty" => calls!(self, call, request, PayCounterparty, pay_counterparty),
            "ImportStatement" => calls!(self, call, request, ImportStatement, import_statement),
            "ListStatements" => calls!(self, call, request, ListStatements, list_statements),
            "GetStatement" => calls!(self, call, request, GetStatement, get_statement),
            "GetReconciliation" => {
                calls!(self, call, request, GetReconciliation, get_reconciliation)
            }
            "ListExceptions" => calls!(self, call, request, ListExceptions, list_exceptions),
            "GetException" => calls!(self, call, request, GetException, get_exception),
            "ResolveException" => {
                calls!(self, call, request, ResolveException, resolve_exception)
            }
            "StartReconciliation" => {
                writes!(
                    self,
                    call,
                    request,
                    StartReconciliation,
                    start_reconciliation
                )
            }
            other => panic!("not built: {other}"),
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
        effects(&door.world).await - door.before
    }
}

/// The checks of every `n`th operation, so that they run side by side.
async fn part(n: usize) {
    let names: Vec<&str> = OPERATIONS.iter().map(|o| o.name).collect();
    let own = |(at, name): (usize, &str)| {
        (at % 4 == n && name != "EndPayoutAccount").then(|| name.to_owned())
    };
    let names: Vec<String> = names.into_iter().enumerate().filter_map(own).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    // The errors whose samples belong to another part.
    let cases: Vec<serde_json::Value> = serde_json::from_str(CASES).unwrap();
    let own = |code: &str| {
        cases.iter().any(|case| {
            case["refusal"]["code"] == format!("WLT-{code}").as_str()
                && names.contains(&case["operation"].as_str().unwrap())
        })
    };
    let all: Vec<String> = (1250..=1264).map(|code: u32| code.to_string()).collect();
    let all: Vec<&str> = all
        .iter()
        .map(String::as_str)
        .filter(|code| !own(code))
        .collect();
    let findings = Box::pin(suite::run_only(&Database, &names, &all)).await;
    assert_eq!(findings, Vec::<String>::new());
}

// Verifies: STL-002, STL-010, STL-021, STL-027, STL-028, STL-035 (C), STL-045 (S), STL-046 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface_part_1() {
    part(0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface_part_2() {
    part(1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface_part_3() {
    part(2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface_part_4() {
    part(3).await;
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
    let built = |operation: &&Operation| operation.name != "EndPayoutAccount";
    let table: Vec<Operation> = OPERATIONS.iter().filter(built).copied().collect();
    let bench = &Database;
    let run = kit_contract::suite::stops(bench, table.leak(), settlement::CASES);
    let stopped = Box::pin(run).await;
    assert_eq!(stopped.findings, Vec::<String>::new());
    // Where a change runs in the transaction of its caller, that one is the boundary.
    assert!(stopped.stops >= 19, "{stopped:?}");
}

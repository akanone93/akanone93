// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module over its database passes the checks of its interface, for the operations that
//! it has built. The IDs of the samples stand for the rows that each stage makes.

use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Caller, Declared, Door, Halted, Operation, Wire, enter, leave};
use kit_db::{Cause, DbError};
use kit_ids::MovementId;
use payments::*;
use serde_json::{Value, json};
use std::sync::atomic::Ordering;
use tokio::sync::OnceCell;

use crate::interface_debits::{DEBITS, debits};
use crate::interface_programs::{PROGRAMS, answered, ask, programs};
use crate::stubs::{biller, money};
use crate::world::World;

const BUILT: [&str; 27] = [
    "ListBillers",
    "ListProducts",
    "SetBillerState",
    "GetBill",
    "ReportBillMismatch",
    "PrepareBill",
    "PrepareAirtime",
    "ListPurchases",
    "GetBillerStatistics",
    "GetToken",
    "SendToken",
    "SaveBiller",
    "ListSavedBillers",
    "RemoveBiller",
    "SaveFavourite",
    "RemoveFavourite",
    "ListDebits",
    "AnswerDebitMandate",
    "BlockDebits",
    "AllowDebits",
    "ReclaimDebit",
    "AllowProgram",
    "ListPrograms",
    "ListProgramPayments",
    "AnswerProgramPayment",
    "EndProgram",
    "PayByProgram",
];
const WALLET: &str = "wal_01m8qedc00e008000000000001";
const TOKEN: &str = "11112222333344445555";

pub(crate) fn case_uuid(end: &str) -> String {
    format!("00000000-0000-4000-8000-0000000000{end}")
}

pub(crate) fn case_id(prefix: &str, n: u8) -> String {
    format!("{prefix}_01m8qedc00e00800000000000{n}")
}

/// A stage; its rows are made at the first call, only those that the operation needs.
struct Real {
    world: World,
    given: String,
    made: OnceCell<Made>,
}

struct Made {
    /// `(the ID of a sample, the ID of this stage)`.
    names: Vec<(String, String)>,
    before: usize,
}

struct Stage<'a> {
    world: &'a World,
    names: Vec<(String, String)>,
}

fn billers() -> Vec<ImportedBiller> {
    let changed = |code: &str, kind: &str, token: bool, reads: bool| {
        let mut imported = biller(code, "Water Office");
        let mut shown = imported.shown.write();
        shown["kind"] = json!(kind);
        shown["returnsToken"] = json!(token);
        shown["readsBill"] = json!(reads);
        imported.shown = PaymentBiller::accept(shown).unwrap();
        imported
    };
    vec![
        changed("water", "PAYMENT_KIND_BILL", false, true),
        changed("pack", "PAYMENT_KIND_BILL", false, true),
        changed("op_one", "PAYMENT_KIND_AIRTIME", false, false),
        changed("power", "PAYMENT_KIND_PREPAID", true, false),
    ]
}

fn said(world: &World) {
    world.stub.set(|s| {
        s.billers = billers();
        s.products = vec![ImportedProduct {
            biller_code: "pack".to_owned(),
            product_id: "pack_1".to_owned(),
            names: vec![("en".to_owned(), "Water Office".to_owned())],
            price: money(5_000),
            validity: None,
        }];
        for number in ["+999911000001", "+999911000002", "+999911000003"] {
            let operator = Operator {
                number: number.to_owned(),
                code: "op_one".to_owned(),
            };
            s.operators.insert(number.to_owned(), operator);
        }
        let due = |account: &str, number: &str| {
            let reference = format!("account={account}");
            let bill = Bill {
                reference: reference.clone(),
                bill_no: Some(number.to_owned()),
                amount_due: money(42_000),
                due_date: Some("2026-12-04".to_owned()),
            };
            (reference, BillFound::Due(bill))
        };
        s.bills.extend([
            due("12345678", "778"),
            due("87654321", "778"),
            due("55555555", "780"),
            due("44444444", "781"),
        ]);
        let nothing = "account=22222222".to_owned();
        s.bills.insert(nothing, BillFound::NothingDue);
        // An answer about another reference is no answer.
        let (_, other) = due("99999999", "1");
        s.bills.insert("account=33333333".to_owned(), other);
        s.holders.insert("account=11111111".to_owned(), None);
        let holder = Holder {
            reference: "account=44444444".to_owned(),
            name: Some("Abebe".to_owned()),
        };
        s.holders
            .insert("account=44444444".to_owned(), Some(holder));
    });
}

impl Stage<'_> {
    fn real(&self, sample: &str) -> String {
        let found = self.names.iter().find(|(s, _)| s == sample);
        found.map(|(_, r)| r.clone()).unwrap()
    }

    async fn check(&mut self, sample: &str, account: &str) {
        let biller = self.real(&case_id("bil", 1));
        let found = crate::bills::check(self.world, &biller, account).await;
        let lookup = found.unwrap().bill.lookup_id.as_str().to_owned();
        self.names.push((case_uuid(sample), lookup));
    }

    /// A prepaid purchase that completed; `token` is what the biller then has for it.
    async fn prepaid(&mut self, sample: &str, n: u8, another: bool, token: bool) {
        let world = self.world;
        let biller = world
            .db
            .ask("SELECT id FROM payment.biller WHERE external_code = 'power'");
        let mut ctx = world.context();
        let account = format!("7000000{n}");
        let asked = crate::bills::request(&biller, &account);
        let admitted = if another {
            world.other::<op::GetBill>()
        } else {
            world.call::<op::GetBill>(Caller::Customer)
        };
        let found = world.module.get_bill(&mut ctx, &admitted, asked).await;
        let lookup = found.unwrap().bill.lookup_id.as_str().to_owned();
        let value = json!({"lookupId": lookup, "amount": money(900).write(),
            "source": {"walletId": WALLET}});
        let request = PrepareBillRequest::accept(value).unwrap();
        let admitted = if another {
            world.other::<op::PrepareBill>()
        } else {
            world.call::<op::PrepareBill>(Caller::Customer)
        };
        let prepared = world
            .module
            .prepare_bill(&mut ctx, &admitted, request)
            .await;
        let prepared = prepared.map_err(|e| format!("{e:?}")).unwrap();
        let movement = format!("mov_01m8qedc00e0080000000000{n:02}");
        let seen = MovementSeen {
            quote_id: prepared.quote.quote_id,
            movement_id: MovementId::parse(&movement).unwrap(),
            movement_type: "prepaid_purchase".to_owned(),
            amount: money(900),
            source_party: None,
            news: MovementNews::Completed,
        };
        world.module.movement_event(&mut ctx, seen).await.unwrap();
        if token {
            let issued = IssuedToken {
                token: TOKEN.to_owned(),
                units: Some(("35.5".to_owned(), "kwh".to_owned())),
                deductions: vec![PaymentDeduction {
                    code: kit_contract::Code::parse("tax").unwrap(),
                    amount: money(500),
                }],
            };
            let payment = BillerPayment {
                movement_id: movement.clone(),
                biller_ref: None,
                official_receipt_no: None,
                token: Some(issued),
            };
            world.stub.set(|s| s.payments.insert(movement, payment));
        }
        let purchase = prepared.purchase_id.as_str().to_owned();
        self.names.push((case_uuid(sample), purchase));
    }

    async fn saved(&mut self, n: u8, account: &str) {
        let biller = self.real(&case_id("bil", 1));
        let value = json!({"billerId": biller, "values": [{"key": "account", "value": account}],
            "reminders": true});
        let request = SaveBillerRequest::accept(value).unwrap();
        let admitted = self.world.call::<op::SaveBiller>(Caller::Customer);
        let mut ctx = self.world.context();
        let saved = self.world.module.save_biller(&mut ctx, &admitted, request);
        let saved = saved.await.map_err(|e| format!("{e:?}")).unwrap();
        let id = saved.saved.saved_id.to_string();
        self.names.push((case_id("sbl", n), id));
    }

    async fn favourite(&mut self, sample: &str, number: &str) {
        let request = SaveFavouriteRequest::accept(json!({"number": number})).unwrap();
        let admitted = self.world.call::<op::SaveFavourite>(Caller::Customer);
        let mut ctx = self.world.context();
        let saved = self
            .world
            .module
            .save_favourite(&mut ctx, &admitted, request);
        let saved = saved.await.map_err(|e| format!("{e:?}")).unwrap();
        let id = saved.favourite.favourite_id.as_str().to_owned();
        self.names.push((case_uuid(sample), id));
    }
}

const LOOKED: [&str; 2] = ["ReportBillMismatch", "PrepareBill"];
const PAID: [&str; 2] = ["GetToken", "SendToken"];

async fn situation(world: &World, given: &str, operation: &str) -> Made {
    let mut ctx = world.context();
    assert!(world.module.refresh_catalogue(&mut ctx).await.unwrap());
    let ids = world.db.ask(
        "SELECT string_agg(id, ',' ORDER BY external_code DESC) FROM payment.biller \
              WHERE external_code IN ('water', 'pack')",
    );
    let (water, pack) = ids.split_once(',').unwrap();
    let names = vec![
        (case_id("bil", 1), water.to_owned()),
        (case_id("bil", 2), pack.to_owned()),
    ];
    let mut stage = Stage { world, names };
    if LOOKED.contains(&operation) {
        looked(&mut stage).await;
    }
    if DEBITS.contains(&operation) {
        stage.names.extend(debits(world, operation).await);
    }
    if PROGRAMS.contains(&operation) {
        stage.names.extend(programs(world, operation).await);
    }
    if PAID.contains(&operation) {
        stage.prepaid("c4", 4, false, true).await;
        stage.prepaid("c5", 5, false, true).await;
        stage.prepaid("c6", 6, false, false).await;
        stage.prepaid("c9", 7, true, true).await;
        world.module.collect_payments(&mut ctx, 10).await.unwrap();
    }
    if operation == "ListPurchases" || operation == "GetBillerStatistics" {
        paid_and_failed(&mut stage).await;
    }
    if operation == "RemoveBiller" || operation == "ListSavedBillers" {
        stage.saved(1, "12345678").await;
        stage.saved(2, "87654321").await;
    }
    if operation == "RemoveFavourite" || operation == "ListSavedBillers" {
        stage.favourite("f1", "+999911000001").await;
        stage.favourite("f2", "+999911000003").await;
    }
    arrange(&stage, given).await;
    Made {
        names: stage.names,
        before: effects(world),
    }
}

/// One bill paid and one that the biller refused; the own party stands in the samples.
async fn paid_and_failed(stage: &mut Stage<'_>) {
    let world = stage.world;
    let news = [MovementNews::Completed, MovementNews::Failed];
    for (n, (sample, news)) in (1_u8..).zip(["b1", "b2"].into_iter().zip(news)) {
        let account = ["12345678", "87654321"][usize::from(n - 1)];
        stage.check(sample, account).await;
        let lookup = stage.real(&case_uuid(sample));
        let value = json!({"lookupId": lookup, "source": {"walletId": WALLET}});
        let request = PrepareBillRequest::accept(value).unwrap();
        let admitted = world.call::<op::PrepareBill>(Caller::Customer);
        let mut ctx = world.context();
        let prepared = world
            .module
            .prepare_bill(&mut ctx, &admitted, request)
            .await;
        let prepared = prepared.map_err(|e| format!("{e:?}")).unwrap();
        let seen = MovementSeen {
            quote_id: prepared.quote.quote_id,
            movement_id: MovementId::parse(&format!("mov_01m8qedc00e0080000000000{n:02}")).unwrap(),
            movement_type: "bill_payment".to_owned(),
            amount: money(42_000),
            source_party: None,
            news,
        };
        world.module.movement_event(&mut ctx, seen).await.unwrap();
    }
    let own = world.db.ask("SELECT min(party_id) FROM payment.purchase");
    stage
        .names
        .push(("pty_01jv000000e00800000000000s".to_owned(), own));
}

/// Four checks: two to use, one too old and one with a holder name.
async fn looked(stage: &mut Stage<'_>) {
    stage.check("b1", "12345678").await;
    stage.check("b2", "87654321").await;
    stage.check("b3", "55555555").await;
    let old = stage.real(&case_uuid("b3"));
    stage.world.age(
        "payment.bill_lookup",
        &format!(
            "UPDATE payment.bill_lookup SET checked_at = checked_at - interval '2 hours', \
             expires_at = expires_at - interval '2 hours' WHERE id = '{old}'"
        ),
    );
    stage.check("b4", "44444444").await;
}

async fn arrange(stage: &Stage<'_>, given: &str) {
    let world = stage.world;
    let mut ctx = world.context();
    match given {
        "the check limit is reached" => {
            world.stub.rules.lock().unwrap().lookups_per_hour = 5;
            let biller = stage.real(&case_id("bil", 1));
            for _ in 0..5 {
                let _ = crate::bills::check(world, &biller, "12345678").await;
            }
        }
        "the bill is being paid" => {
            let lookup = stage.real(&case_uuid("b1"));
            let value = json!({"lookupId": lookup, "source": {"walletId": WALLET}});
            let request = PrepareBillRequest::accept(value).unwrap();
            let admitted = world.call::<op::PrepareBill>(Caller::Customer);
            let done = world.module.prepare_bill(&mut ctx, &admitted, request);
            done.await.map_err(|e| format!("{e:?}")).unwrap();
        }
        "the resends of the day are used" => {
            world.stub.rules.lock().unwrap().resends_per_day = 1;
            let purchase = stage.real(&case_uuid("c4"));
            let request = SendTokenRequest::accept(json!({"purchaseId": purchase})).unwrap();
            let admitted = world.call::<op::SendToken>(Caller::Customer);
            let done = world.module.send_token(&mut ctx, &admitted, request);
            done.await.map_err(|e| format!("{e:?}")).unwrap();
        }
        "the program got its answer" => {
            answered(world, &stage.real(&case_uuid("f1"))).await;
        }
        "a program waits for its answer" => {
            let other = ask(world).await;
            assert!(!other.is_empty(), "a payment waits");
        }
        "" => {}
        other => unreachable!("no such stage: {other}"),
    }
}

/// The rows that the module has added or changed.
fn effects(world: &World) -> usize {
    let count = "SELECT coalesce(sum(added + changed + removed), 0) FROM kit.changes \
                 WHERE relation LIKE 'payment.%'";
    world.db.ask(count).parse().unwrap()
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
        leave(&answer)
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
        leave(&answer)
    }};
}

impl Real {
    async fn carry(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        Ok(match operation {
            "ListBillers" => calls!(self, call, request, ListBillers, list_billers),
            "ListProducts" => calls!(self, call, request, ListProducts, list_products),
            "SetBillerState" => writes!(self, call, request, SetBillerState, set_biller_state),
            "GetBill" => calls!(self, call, request, GetBill, get_bill),
            "ReportBillMismatch" => {
                writes!(
                    self,
                    call,
                    request,
                    ReportBillMismatch,
                    report_bill_mismatch
                )
            }
            "PrepareBill" => calls!(self, call, request, PrepareBill, prepare_bill),
            "PrepareAirtime" => calls!(self, call, request, PrepareAirtime, prepare_airtime),
            "ListPurchases" => calls!(self, call, request, ListPurchases, list_purchases),
            "GetBillerStatistics" => {
                calls!(
                    self,
                    call,
                    request,
                    GetBillerStatistics,
                    get_biller_statistics
                )
            }
            "GetToken" => calls!(self, call, request, GetToken, get_token),
            "SendToken" => calls!(self, call, request, SendToken, send_token),
            "SaveBiller" => calls!(self, call, request, SaveBiller, save_biller),
            "ListSavedBillers" => {
                calls!(self, call, request, ListSavedBillers, list_saved_billers)
            }
            "SaveFavourite" => calls!(self, call, request, SaveFavourite, save_favourite),
            "RemoveBiller" => writes!(self, call, request, RemoveBiller, remove_biller),
            "RemoveFavourite" => {
                writes!(self, call, request, RemoveFavourite, remove_favourite)
            }
            "ListDebits" => calls!(self, call, request, ListDebits, list_debits),
            "AnswerDebitMandate" => {
                calls!(
                    self,
                    call,
                    request,
                    AnswerDebitMandate,
                    answer_debit_mandate
                )
            }
            "BlockDebits" => writes!(self, call, request, BlockDebits, block_debits),
            "AllowDebits" => writes!(self, call, request, AllowDebits, allow_debits),
            "AllowProgram" => calls!(self, call, request, AllowProgram, allow_program),
            "ListPrograms" => calls!(self, call, request, ListPrograms, list_programs),
            "ListProgramPayments" => {
                calls!(
                    self,
                    call,
                    request,
                    ListProgramPayments,
                    list_program_payments
                )
            }
            "AnswerProgramPayment" => {
                calls!(
                    self,
                    call,
                    request,
                    AnswerProgramPayment,
                    answer_program_payment
                )
            }
            "EndProgram" => writes!(self, call, request, EndProgram, end_program),
            "PayByProgram" => calls!(self, call, request, PayByProgram, pay_by_program),
            "ReclaimDebit" => calls!(self, call, request, ReclaimDebit, reclaim_debit),
            other => unreachable!("not built: {other}"),
        })
    }
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        // The stage is set without a stop.
        let nth = self.world.stop.disarm();
        let made = self
            .made
            .get_or_init(|| situation(&self.world, &self.given, operation))
            .await;
        self.world.stop.arm(nth);
        let swap = |value: Value, to_real: bool| {
            let mut text = value.to_string();
            for (sample, real) in &made.names {
                let (from, to) = if to_real {
                    (sample, real)
                } else {
                    (real, sample)
                };
                text = text.replace(&format!("\"{from}\""), &format!("\"{to}\""));
            }
            serde_json::from_str(&text).unwrap()
        };
        let request = Body::new(swap(request.into_value(), true));
        let answer = self.carry(call, operation, request).await?;
        Ok(Body::new(swap(answer.into_value(), false)))
    }
}

struct Database;

impl Bench for Database {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let world = World::new().await;
        said(&world);
        world.stub.rules.lock().unwrap().resends_per_day = 5;
        // The keys of the rows of a stage are not those of the samples.
        world.keys.store(0x1000_0000, Ordering::Relaxed);
        Real {
            world,
            given: given.to_owned(),
            made: OnceCell::new(),
        }
    }

    async fn effects(&self, door: &Real) -> usize {
        let before = door.made.get().map_or(0, |made| made.before);
        effects(&door.world).saturating_sub(before)
    }
}

// Verifies: PMT-005, PMT-010, PMT-022, PMT-034, PMT-040 (C).
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    // The codes of merchants and automatic payment, which are not built.
    let elsewhere = ["1862", "1863", "1864", "1868", "1869", "1870", "1871"];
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
    let run = kit_contract::suite::stops(bench, table.leak(), payments::CASES);
    let stopped = Box::pin(run).await;
    assert_eq!(stopped.findings, Vec::<String>::new());
    // Where a change runs in the transaction of its caller, that one is the boundary.
    assert!(stopped.stops >= 26, "{stopped:?}");
}

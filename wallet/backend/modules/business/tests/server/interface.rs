// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module passes the suite of its interface; the operations of later parts answer
//! `FeatureDisabled`.

use core::fmt::Write as _;
use core::future::{Future, ready};

use business::{
    BusinessApi, BusinessError, BusinessNameCheck, BusinessSignIn, CASES, OPERATIONS,
    OutsideAccount, op,
};
use kit_contract::suite::Bench;
use kit_contract::testing::{Ask, PERSON};
use kit_contract::{Body, Call, Door, Halted, Masked, Operation, Refusal, Wire as _, enter, leave};
use kit_db::{Cause, DbError};
use kit_errors::GeneralError;
use serde_json::Value;

use crate::world::{TWO, World, company, id, member, order, supplier, team, uuid, waiting};

macro_rules! reads {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $world.context();
        let done = $world
            .module
            .$method(&mut context, &admitted, request)
            .await;
        Ok(leave(&done?))
    }};
}

enum Stop {
    Refused(Refusal<BusinessError>),
    Database,
}

impl From<DbError> for Stop {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

/// The change stands in the transaction of the caller, which a refusal takes back.
macro_rules! writes {
    ($world:ident, $call:ident, $request:ident, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let module = &$world.module;
        let mut context = $world.context();
        let outcome = context
            .transaction_boxed(
                Cause::operation(concat!("business.", stringify!($op))),
                |tx| {
                    let (admitted, request) = (&admitted, request.clone());
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, request).await;
                        done.map_err(Stop::Refused)
                    })
                },
            )
            .await;
        match outcome {
            Ok(answer) => Ok(leave(&answer)),
            Err(Stop::Refused(refusal)) => Err(refusal.into()),
            Err(Stop::Database) => {
                let error = GeneralError::StoppedForSafety;
                Err(Refusal::<BusinessError>::from(error).into())
            }
        }
    }};
}

impl World {
    pub(crate) async fn call(
        &self,
        call: &Call,
        name: &str,
        request: Body,
    ) -> Result<Body, Halted> {
        match name {
            "ListAccounts" => reads!(self, call, request, ListAccounts, list_accounts),
            "GetAccount" => reads!(self, call, request, GetAccount, get_account),
            "ListUsers" => reads!(self, call, request, ListUsers, list_users),
            "GetAudit" => reads!(self, call, request, GetAudit, get_audit),
            "ListSignIns" => reads!(self, call, request, ListSignIns, list_sign_ins),
            "AddUser" => writes!(self, call, request, AddUser, add_user),
            "ChangeUser" => writes!(self, call, request, ChangeUser, change_user),
            "RemoveUser" => writes!(self, call, request, RemoveUser, remove_user),
            "SetSubstitute" => writes!(self, call, request, SetSubstitute, set_substitute),
            "SuspendUser" => writes!(self, call, request, SuspendUser, suspend_user),
            "ConfirmUsers" => writes!(self, call, request, ConfirmUsers, confirm_users),
            "SetOptions" => writes!(self, call, request, SetOptions, set_options),
            "AcceptInvitation" => reads!(self, call, request, AcceptInvitation, accept_invitation),
            "TryRules" => reads!(self, call, request, TryRules, try_rules),
            "SetRules" => writes!(self, call, request, SetRules, set_rules),
            "DecideChange" => reads!(self, call, request, DecideChange, decide_change),
            "WithdrawChange" => writes!(self, call, request, WithdrawChange, withdraw_change),
            "PreparePayment" => reads!(self, call, request, PreparePayment, prepare_payment),
            "ListWaiting" => reads!(self, call, request, ListWaiting, list_waiting),
            "ListOrders" => reads!(self, call, request, ListOrders, list_orders),
            "GetOrder" => reads!(self, call, request, GetOrder, get_order),
            "ListChanges" => reads!(self, call, request, ListChanges, list_changes),
            "DecideApproval" => reads!(self, call, request, DecideApproval, decide_approval),
            "WithdrawOrder" => reads!(self, call, request, WithdrawOrder, withdraw_order),
            "AddComment" => writes!(self, call, request, AddComment, add_comment),
            "UploadFile" => reads!(self, call, request, UploadFile, upload_file),
            "CheckFile" => reads!(self, call, request, CheckFile, check_file),
            "CorrectLine" => reads!(self, call, request, CorrectLine, correct_line),
            "SubmitFile" => reads!(self, call, request, SubmitFile, submit_file),
            "StopFile" => reads!(self, call, request, StopFile, stop_file),
            "RepeatFailedLines" => {
                writes!(self, call, request, RepeatFailedLines, repeat_failed_lines)
            }
            "ListFiles" => reads!(self, call, request, ListFiles, list_files),
            "GetFile" => reads!(self, call, request, GetFile, get_file),
            "ListSuppliers" => reads!(self, call, request, ListSuppliers, list_suppliers),
            "AddSupplier" => reads!(self, call, request, AddSupplier, add_supplier),
            "ChangeSupplier" => reads!(self, call, request, ChangeSupplier, change_supplier),
            "RemoveSupplier" => reads!(self, call, request, RemoveSupplier, remove_supplier),
            "ConfirmSupplier" => writes!(self, call, request, ConfirmSupplier, confirm_supplier),
            "ListInvoices" => reads!(self, call, request, ListInvoices, list_invoices),
            "GetInvoice" => reads!(self, call, request, GetInvoice, get_invoice),
            "ListUnmatched" => reads!(self, call, request, ListUnmatched, list_unmatched),
            "CreateInvoice" => writes!(self, call, request, CreateInvoice, create_invoice),
            "ChangeInvoice" => writes!(self, call, request, ChangeInvoice, change_invoice),
            "SendInvoice" => reads!(self, call, request, SendInvoice, send_invoice),
            "CancelInvoice" => reads!(self, call, request, CancelInvoice, cancel_invoice),
            "CreateCreditNote" => reads!(self, call, request, CreateCreditNote, create_credit_note),
            "MatchPayment" => writes!(self, call, request, MatchPayment, match_payment),
            "OpenInvoice" => reads!(self, call, request, OpenInvoice, open_invoice),
            "CreateCollection" => writes!(self, call, request, CreateCollection, create_collection),
            "ChangeCollection" => writes!(self, call, request, ChangeCollection, change_collection),
            "CloseCollection" => writes!(self, call, request, CloseCollection, close_collection),
            "ListCollections" => reads!(self, call, request, ListCollections, list_collections),
            "GetCollection" => reads!(self, call, request, GetCollection, get_collection),
            "RequestExport" => writes!(self, call, request, RequestExport, request_export),
            "GetExport" => reads!(self, call, request, GetExport, get_export),
            "SetDelivery" => writes!(self, call, request, SetDelivery, set_delivery),
            "CreateTechnicalUser" => writes!(
                self,
                call,
                request,
                CreateTechnicalUser,
                create_technical_user
            ),
            "RevokeTechnicalUser" => writes!(
                self,
                call,
                request,
                RevokeTechnicalUser,
                revoke_technical_user
            ),
            "ListDeliveries" => reads!(self, call, request, ListDeliveries, list_deliveries),
            "ListTechnicalUsers" => reads!(
                self,
                call,
                request,
                ListTechnicalUsers,
                list_technical_users
            ),
            "ApiCreatePayment" => reads!(self, call, request, ApiCreatePayment, api_create_payment),
            "ApiUploadFile" => reads!(self, call, request, ApiUploadFile, api_upload_file),
            "ApiGetStatus" => reads!(self, call, request, ApiGetStatus, api_get_status),
            "GetPosition" => reads!(self, call, request, GetPosition, get_position),
            "SetAlertFloor" => writes!(self, call, request, SetAlertFloor, set_alert_floor),
            "RequestClosure" => reads!(self, call, request, RequestClosure, request_closure),
            "SetAccountStatus" => {
                writes!(self, call, request, SetAccountStatus, set_account_status)
            }
            "ResetAdministrator" => {
                reads!(self, call, request, ResetAdministrator, reset_administrator)
            }
            _ => Err(Refusal::<BusinessError>::from(GeneralError::NotFound).into()),
        }
    }
}

struct Real;

/// The situation that a sample names.
pub(crate) async fn situation(given: &str) -> World {
    let world = World::empty().await;
    let (k, h) = (id("pty", "k"), id("pty", "h"));
    let mut rows = team();
    // Two more companies that have invited the signed-in person.
    for (end, organisation) in [("k", id("pty", "t")), ("h", id("pty", "v"))] {
        rows.push_str(&company(end, &organisation, "team", &[&id("pty", "w")]));
        rows.push_str(&member(end, PERSON, "invited", false));
    }
    for (number, proposer, item) in [
        (1, &*k, "p"),
        (2, &*k, "q"),
        (3, PERSON, "r"),
        (4, PERSON, "s"),
    ] {
        rows.push_str(&waiting(number, proposer, &id("pty", item)));
    }
    let k = id("pty", "k");
    let creator = if given == "the creator decides" {
        PERSON
    } else {
        &k
    };
    let state = match given {
        "the order is executing" => "executing",
        _ => "waiting",
    };
    let fixed = r#"{"total":2,"groupA":1,"groupB":0,"fixedOrder":true}"#;
    let requirement = match given {
        "group A has not yet approved" => fixed,
        _ => TWO,
    };
    rows.push_str(&order(1, creator, state, requirement));
    rows.push_str(&order(2, &k, "waiting", TWO));
    rows.push_str(&order(3, &k, "waiting", TWO));
    // The kit's sample confirmations name the hash of zeros.
    write!(
        rows,
        "UPDATE business.orders SET movement_type = 'payment_send', content_hash =
         CASE WHEN id = '{}' THEN '{}' ELSE '{}' END;",
        uuid(3),
        "0".repeat(64),
        "ab".repeat(32)
    )
    .unwrap();
    // Suppliers 1 and 2 are still proposed, 3 can be paid.
    let proposer = if given == "the proposer confirms" {
        PERSON
    } else {
        &k
    };
    let first = match given {
        "the supplier waits" => "waiting_period",
        _ => "proposed",
    };
    rows.push_str(&(supplier(1, "b", proposer, first) + fixed_time(first)));
    rows.push_str(&supplier(2, "c", &k, "proposed"));
    rows.push_str(&supplier(3, "d", &k, "active"));
    write!(
        rows,
        "INSERT INTO business.option (account_id, key, value, cause_id)
         VALUES ('{}', 'business.approvalLifetime', 3600, gen_random_uuid());",
        id("biz", "a")
    )
    .unwrap();
    if given == "a user without the right" {
        write!(
            rows,
            "UPDATE business.member SET rights = '[]' WHERE party_id = '{PERSON}';"
        )
        .unwrap();
    }
    rows.push_str(&record(&world));
    saved_accounts(&world);
    match given {
        "the content has changed" => {
            rows.push_str("UPDATE business.orders SET content_version = 2;");
        }
        "a change already waits" => rows.push_str(&waiting(6, &h, &k)),
        "the last administrator" => {
            rows += &("UPDATE business.member SET state = 'suspended' WHERE party_id IN "
                .to_owned()
                + &format!("('{PERSON}', '{h}');"));
        }
        "the invitation has ended" => rows.push_str(
            "UPDATE business.member SET invited_until = transaction_timestamp()
             WHERE state = 'invited';",
        ),
        "a suspended company" => rows
            .push_str("UPDATE business.account SET state = 'suspended', suspended_by = 'staff';"),
        _ => {}
    }
    rows.push_str(&crate::billing_world::samples(given));
    rows.push_str(elsewhere(&world, given));
    world.seed(&rows);
    world
}

/// A sign-in and an action, as the samples of the record name them.
fn record(world: &World) -> String {
    let seen = serde_json::json!({ "at": "2026-12-01T09:15:04.120Z",
        "deviceKind": "doc.sample" });
    world.others.said().engine.sign_ins = vec![BusinessSignIn::accept(seen).unwrap()];
    format!(
        "INSERT INTO business.audit (account_id, actor, action, subject, at, cause_id)
         VALUES ('{0}', '{PERSON}', 'doc.sample', '{0}', '2026-12-01T09:15:04.120Z',
         gen_random_uuid());",
        id("biz", "a")
    )
}

/// The bank accounts that `parties` knows.
fn saved_accounts(world: &World) {
    for end in ["a", "h"] {
        let account = OutsideAccount {
            masked: Masked::parse("****1234").unwrap(),
            hash: [end.as_bytes()[0]; 32],
            name_check: BusinessNameCheck::Match,
        };
        let mut said = world.others.said();
        said.engine.accounts.insert(id("xac", end), account);
    }
}

/// Where only another part holds something open, as the samples of a closing name it.
fn elsewhere(world: &World, given: &str) -> &'static str {
    if given != "only money is elsewhere" {
        return "";
    }
    let item = kit_contract::EntityRef::parse(&id("xac", "a")).unwrap();
    world.others.said().engine.obligations = vec![item];
    "UPDATE business.orders SET state = 'done';
     UPDATE business.invoice SET state = 'cancelled';
     UPDATE business.collection SET state = 'closed';"
}

struct Staged {
    world: World,
    before: usize,
}

impl Door for Staged {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        self.world.call(call, name, request).await
    }
}

impl Bench for Real {
    type Door = Staged;

    fn stage(&self, given: &str) -> impl Future<Output = Staged> + Send {
        let given = given.to_owned();
        async move {
            let world = situation(&given).await;
            let before = world.changes();
            Staged { world, before }
        }
    }

    fn effects(&self, door: &Staged) -> impl Future<Output = usize> + Send {
        ready(door.world.changes() - door.before)
    }
}

/// A supplier that waits is usable at the fixed time which the sample of the refusal names.
fn fixed_time(state: &str) -> &'static str {
    match state {
        "waiting_period" => "UPDATE business.supplier SET usable_from = '2030-01-01T09:00:00Z';",
        _ => "",
    }
}

/// The operations of later parts, one list for each; a list only gets shorter.
// Built and tested in `files`; the samples of the suite name uploads that nobody could make.
const UNSAMPLED: [&str; 13] = [
    // Built and tested in `software`; the samples name users and movements that nobody made.
    "CreateTechnicalUser",
    "RevokeTechnicalUser",
    "ListTechnicalUsers",
    "ApiCreatePayment",
    "ApiGetStatus",
    "UploadFile",
    "CheckFile",
    "CorrectLine",
    "SubmitFile",
    "ListFiles",
    "GetFile",
    "StopFile",
    "RepeatFailedLines",
];
// Suppliers, invoices and collections.
const SUPPLIERS_AND_INVOICES: [&str; 0] = [];
// Exports, position, company software, security and closing.
const THE_REST: [&str; 1] = ["ApiUploadFile"];

fn later() -> Vec<&'static str> {
    let mut all = SUPPLIERS_AND_INVOICES.to_vec();
    all.extend(THE_REST);
    all
}

// Verifies: DLV-004, DLV-006.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_suite() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let mut later = later();
    later.extend(UNSAMPLED);
    let skipped: Vec<String> = cases
        .iter()
        .filter(|case| later.contains(&case["operation"].as_str().unwrap()))
        .map(|case| format!("{}: ", case["name"].as_str().unwrap()))
        .chain(later.iter().map(|name| format!("business.{name}: ")))
        // The refusals that only a later part can give.
        .collect();
    let mut findings = Box::pin(business::suite::run(&Real)).await;
    findings.retain(|finding| !skipped.iter().any(|name| finding.starts_with(name)));
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

// Verifies: DLV-004.
#[tokio::test(flavor = "multi_thread")]
async fn the_operations_of_later_parts_are_switched_off() {
    let world = World::empty().await;
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    for name in later() {
        let case = cases
            .iter()
            .find(|c| c["operation"] == name && c.get("answer").is_some())
            .unwrap();
        let operation = Operation::find(OPERATIONS, name).unwrap();
        let access = operation.access.first().unwrap();
        let mut ask = Ask::by(operation, access);
        if access.needs.contains(&kit_contract::Approval::ApprovePlus) {
            ask = ask.showing(&[kit_contract::Approval::ApprovePlus]);
        }
        let done = world.ask(&ask, name, 1, case["request"].clone()).await;
        assert_eq!(done, Err("WLT-0013".to_owned()), "{name}");
    }
}

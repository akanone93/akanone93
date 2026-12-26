// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A program that dies at any step of a flow and is asked again ends where it would have ended:
//! one effect.

use core::panic::Location;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use business::{Application, BusinessNameCheck, OutsideAccount};
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};
use kit_contract::{Approval, Caller, Masked};
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::PartyId;
use serde_json::json;

use crate::orders::{decides, vote};
use crate::world::{World, caller, company, id, member, of_kind, uuid, waiting};

pub(crate) struct Dies {
    pub(crate) left: AtomicU32,
}

impl Watch for Dies {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        let left = self.left.fetch_sub(1, Ordering::SeqCst);
        assert!(left != 0, "the program dies at {boundary:?}");
    }
}

#[derive(Clone, Copy, Debug)]
enum Flow {
    Onboarded,
    Accept,
    Decide,
    Reset,
    Writes,
    Work,
    Orders,
    Closing,
    Leave,
}

async fn start(flow: Flow) -> World {
    let world = World::empty().await;
    let others = id("pty", "w");
    match flow {
        Flow::Onboarded => {
            let found = Application {
                organisation: PartyId::parse(COMPANY).unwrap(),
                owners: vec![PartyId::parse(PERSON).unwrap()],
                region: None,
            };
            world
                .others
                .said()
                .applications
                .insert(id("app", "a"), found);
        }
        Flow::Accept => world.seed(
            &(company("a", COMPANY, "team", &[&others]) + &member("a", PERSON, "invited", false)),
        ),
        _ => world.seed(
            &(company("a", COMPANY, "team", &[PERSON])
                + &member("a", OTHER_PERSON, "active", true)
                + &member("a", &id("pty", "k"), "active", false)
                + &waiting(1, OTHER_PERSON, &id("pty", "m"))),
        ),
    }
    world
}

/// Carries the flow out once, or again after a death.
async fn run(world: World, flow: Flow) {
    let account = id("biz", "a");
    match flow {
        Flow::Onboarded => {
            let organisation = PartyId::parse(COMPANY).unwrap();
            let mut context = world.context();
            let app = id("app", "a");
            let done = world
                .module
                .company_onboarded(&mut context, &app, organisation);
            done.await.unwrap();
        }
        Flow::Accept => {
            let request = json!({ "accountId": account });
            world.does("AcceptInvitation", 1, request).await.unwrap();
        }
        Flow::Decide => {
            let ask = caller("DecideChange").showing(&[Approval::ApprovePlus]);
            let request = json!({ "changeId": uuid(1), "contentHash": "ab".repeat(32),
                "decision": "BUSINESS_DECISION_APPROVE" });
            world.ask(&ask, "DecideChange", 1, request).await.unwrap();
        }
        Flow::Reset => {
            let request = json!({ "accountId": account, "partyId": id("pty", "n"),
                "proofRef": id("nte", "a") });
            world.does("ResetAdministrator", 1, request).await.unwrap();
        }
        Flow::Writes => writes(&world, &account).await,
        Flow::Orders => orders(&world).await,
        Flow::Leave => {
            let request = json!({ "partyId": OTHER_PERSON });
            let done = world.second("RemoveUser", 1, request).await.unwrap();
            assert_eq!(done["state"], "BUSINESS_USER_STATE_REMOVED");
            let mut context = world.context();
            world.module.run_due(&mut context).await.unwrap();
        }
        Flow::Closing => {
            world.does("RequestClosure", 1, json!({})).await.unwrap();
            let request = json!({ "partyId": COMPANY, "closureId": id("cas", "a") });
            crate::closing::closure(&world, "Close", request)
                .await
                .unwrap();
        }
        Flow::Work => {
            let request = json!({ "partyId": id("pty", "k") });
            world.does("SuspendUser", 1, request).await.unwrap();
            let mut context = world.context();
            world.module.run_due(&mut context).await.unwrap();
        }
    }
}

/// Two orders: one approved by two and released, one withdrawn; a supplier and a payment.
async fn orders(world: &World) {
    let creator = id("pty", "k");
    let order = world.awaits("a", &creator).await.unwrap();
    let other = world.awaits("c", &creator).await.unwrap();
    decides(world, false, 1, vote(&order, "APPROVE"))
        .await
        .unwrap();
    decides(world, true, 2, vote(&order, "APPROVE"))
        .await
        .unwrap();
    let request = json!({ "orderId": other });
    let ask = caller("WithdrawOrder").another();
    let done = world.ask(&ask, "WithdrawOrder", 3, request.clone()).await;
    // The second administrator takes back what somebody else prepared.
    done.unwrap();
    let comment = json!({ "orderId": order, "commentRef": id("nte", "a") });
    world.does("AddComment", 4, comment).await.unwrap();
    let account = OutsideAccount {
        masked: Masked::parse("****1234").unwrap(),
        hash: [1; 32],
        name_check: BusinessNameCheck::Match,
    };
    world
        .others
        .said()
        .engine
        .accounts
        .insert(id("xac", "a"), account);
    let request = json!({ "externalRef": id("xac", "a") });
    let supplier = world.does("AddSupplier", 5, request).await.unwrap();
    let request = json!({ "supplierId": supplier["supplier"]["supplierId"] });
    world
        .second("ConfirmSupplier", 6, request.clone())
        .await
        .unwrap();
    let payment = json!({ "sourceWallet": id("wal", "a"), "targetId": id("xac", "h"),
        "amount": { "currencyCode": "XAF", "minorUnits": "1000" } });
    world.does("PreparePayment", 7, payment).await.unwrap();
    world.does("RemoveSupplier", 8, request).await.unwrap();
    let mut context = world.context();
    world.module.run_orders(&mut context).await.unwrap();
    world.module.run_suppliers(&mut context).await.unwrap();
}

/// The flows of one transaction each.
async fn writes(world: &World, account: &str) {
    let user = json!({ "partyId": id("pty", "n"), "rights": [] });
    let asked = world.does("AddUser", 1, user).await.unwrap();
    let back = json!({ "changeId": asked["changeId"] });
    world.does("WithdrawChange", 2, back).await.unwrap();
    let change = json!({ "partyId": id("pty", "k"), "rights": [] });
    world.does("ChangeUser", 3, change).await.unwrap();
    let removal = json!({ "partyId": OTHER_PERSON });
    world.does("RemoveUser", 4, removal).await.unwrap();
    let status = json!({ "accountId": account,
        "decision": "BUSINESS_ACCOUNT_DECISION_SUSPEND" });
    let staff = of_kind("SetAccountStatus", Caller::Staff);
    world
        .ask(&staff, "SetAccountStatus", 5, status)
        .await
        .unwrap();
    let mut context = world.context();
    let organisation = PartyId::parse(COMPANY).unwrap();
    let module = &world.module;
    module
        .party_restricted(&mut context, organisation, true)
        .await
        .unwrap();
}

/// What the database must hold after the flow has happened once.
fn once(flow: Flow) -> (&'static str, &'static str) {
    match flow {
        Flow::Onboarded => (
            "SELECT concat_ws(' ', (SELECT count(*) FROM business.account),
             (SELECT count(*) FROM business.member WHERE relation_id IS NOT NULL),
             (SELECT cardinality(wallet_ids) FROM business.account))",
            "1 1 1",
        ),
        Flow::Accept => (
            "SELECT count(*) FROM business.audit WHERE action = 'user.joined'",
            "1",
        ),
        Flow::Decide => (
            "SELECT count(*) FROM business.audit WHERE action = 'change.applied'",
            "1",
        ),
        Flow::Reset => (
            "SELECT count(*) FROM business.audit WHERE action = 'administrator.reset'",
            "2",
        ),
        Flow::Writes => (
            "SELECT string_agg(action, ' ' ORDER BY action) FROM business.audit",
            "account.suspended change.asked change.asked change.asked change.withdrawn \
             op.add_user op.change_user op.remove_user op.withdraw_change",
        ),
        Flow::Orders => (
            "SELECT concat_ws(' ',
             (SELECT string_agg(state, ',' ORDER BY content_id) FROM business.orders),
             (SELECT count(*) FROM business.vote), (SELECT count(*) FROM business.comment),
             (SELECT string_agg(state, ',') FROM business.supplier))",
            "executing,withdrawn 2 1 removed",
        ),
        Flow::Closing => (
            "SELECT concat_ws(' ', (SELECT state FROM business.account),
             (SELECT count(*) FROM business.audit WHERE action = 'account.closed'))",
            "closed 1",
        ),
        Flow::Leave => (
            "SELECT concat_ws(' ',
             (SELECT count(*) FROM business.member WHERE state = 'removed'),
             (SELECT count(*) FROM business.audit WHERE action = 'user.left'),
             (SELECT state FROM business.change))",
            "1 1 withdrawn",
        ),
        Flow::Work => (
            "SELECT concat_ws(' ', count(*), count(*) FILTER (WHERE done)) FROM business.task",
            "1 1",
        ),
    }
}

/// Runs the flow once for each of its boundaries, dies there and repeats it.
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn survives(flow: Flow) {
    let mut died = 0;
    for step in 0.. {
        let world = start(flow).await;
        let mortal = Arc::new(Dies {
            left: AtomicU32::new(step),
        });
        let mut watched = world.clone();
        watched.module = world.module.clone().watched_by(Boundaries::watched(mortal));
        let first = tokio::spawn(run(watched, flow)).await;
        if first.is_ok() {
            break;
        }
        died += 1;
        run(world.clone(), flow).await;
        let (question, wanted) = once(flow);
        assert_eq!(world.one(question), wanted, "{flow:?} at step {step}");
    }
    assert!(died > 0, "{flow:?} has no boundary");
}

// Verifies: BUS-001.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_company_survives_a_stop_at_every_step() {
    survives(Flow::Onboarded).await;
}

// Verifies: BUS-005.
#[tokio::test(flavor = "multi_thread")]
async fn an_acceptance_survives_a_stop_at_every_step() {
    survives(Flow::Accept).await;
}

// Verifies: BUS-005, BUS-009.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_survives_a_stop_at_every_step() {
    survives(Flow::Decide).await;
    survives(Flow::Reset).await;
}

// Verifies: BUS-003, BUS-008.
#[tokio::test(flavor = "multi_thread")]
async fn changes_and_the_work_after_them_survive_a_stop_at_every_step() {
    survives(Flow::Writes).await;
    survives(Flow::Work).await;
    survives(Flow::Leave).await;
}

// Verifies: BUS-022, BUS-029.
#[tokio::test(flavor = "multi_thread")]
async fn orders_and_suppliers_survive_a_stop_at_every_step() {
    survives(Flow::Orders).await;
}

// Verifies: BUS-120.
#[tokio::test(flavor = "multi_thread")]
async fn a_closing_survives_a_stop_at_every_step() {
    survives(Flow::Closing).await;
}

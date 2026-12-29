// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Merchants, their state and the people who work for them.

use kit_contract::testing::PERSON;
use kit_ids::{ApplicationId, PartyId};
use serde_json::{Value, json};

use crate::help::told;
use crate::seed::{APPLICATION, CASHIER, MANAGER, ME, MERCHANT, PAID, SHOP, TILL};
use crate::stage::{money, stage};
use crate::world::World;

fn trader(name: &str) -> Value {
    json!({"kind": "MERCHANT_KIND_SOLE_TRADER", "applicationId": APPLICATION, "category": "5411",
        "publicName": name, "currency": "ETB", "shopName": "Main shop",
        "addressText": "Street 1", "language": "en"})
}

async fn identified(world: &World) {
    let application = ApplicationId::parse(APPLICATION).unwrap();
    let mut context = world.context();
    told(
        world
            .module
            .application_ended(&mut context, application, true)
            .await,
    )
    .unwrap();
}

// Verifies: MER-001 (I, E), MER-005 (E, I), MER-084 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_trader_sells_after_check_contract_and_two_persons_of_the_staff() {
    let world = World::new().await;
    let made = world
        .does(ME, "Apply", 1, trader("Corner Shop"))
        .await
        .unwrap();
    let id = made["merchant"]["id"].as_str().unwrap().to_owned();
    let ask = |field: &str, value: &str| {
        let mut ask = json!({"merchantId": id, "etag": world.etag()});
        ask[field] = json!(value);
        ask
    };
    // Nobody approves what was not checked, and no contract without the approval before it.
    let contract = ask("reasonCode", "checked");
    let early = world.staff("ApproveContract", 2, contract).await;
    assert_eq!(early, Err("WLT-0006".to_owned()));
    identified(&world).await;
    identified(&world).await;
    let mut signed = ask("version", "v1");
    signed["documentRef"] = json!("00000000-0000-4000-8000-000000000011");
    world.does(ME, "AcceptContract", 3, signed).await.unwrap();
    let mut decided = ask("reasonCode", "checked");
    decided["decision"] = json!("MERCHANT_DECISION_APPROVE");
    world.staff("DecideApplication", 4, decided).await.unwrap();
    let mut named = ask("reasonCode", "checked");
    named["decision"] = json!("MERCHANT_DECISION_APPROVE");
    world.staff("ApproveName", 9, named).await.unwrap();
    world.outside.state().silent.insert("open_wallet");
    let waits = world
        .staff("ApproveContract", 5, ask("reasonCode", "checked"))
        .await;
    let state = world.db.ask("SELECT state FROM merchants.merchant");
    assert_eq!(state, "approved", "{waits:?}");
    assert_eq!(world.published("registered"), 0);
    world.outside.state().silent.clear();
    assert!(world.tends().await && world.tends().await);
    assert_eq!(
        world.db.ask("SELECT state FROM merchants.merchant"),
        "active"
    );
    assert_eq!(
        (world.published("registered"), world.asked("open_wallet")),
        (1, 1)
    );
    let merchant = kit_ids::MerchantId::parse(&id).unwrap();
    let terms = world.module.terms(&mut world.context(), merchant).await;
    assert_eq!(told(terms).unwrap().timing, "delayed");
}

// Verifies: MER-002 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_small_seller_sells_at_once_unless_risk_asks() {
    let ask = |name: &str| {
        let mut ask = trader(name);
        ask["kind"] = json!("MERCHANT_KIND_MICRO");
        ask.as_object_mut().unwrap().remove("applicationId");
        ask
    };
    let world = World::new().await;
    world
        .does(ME, "Apply", 1, ask("Corner Shop"))
        .await
        .unwrap();
    assert_eq!(
        world.db.ask("SELECT state FROM merchants.merchant"),
        "active"
    );
    assert_eq!(world.published("registered"), 1);
    let world = World::new().await;
    world.outside.state().turned.insert("known");
    assert!(
        world
            .does(ME, "Apply", 1, ask("Corner Shop"))
            .await
            .is_err()
    );
    for silent in ["known", "wants_review", "has_right"] {
        world.outside.state().silent.insert(silent);
    }
    assert_eq!(
        world.does(ME, "Apply", 2, ask("Corner Shop")).await,
        Err("WLT-0010".to_owned())
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM merchants.merchant"), "0");
    let world = World::new().await;
    world.outside.state().turned.insert("wants_review");
    let made = world
        .does(ME, "Apply", 1, ask("Corner Shop"))
        .await
        .unwrap();
    assert_ne!(made["merchant"]["state"], "MERCHANT_STATE_ACTIVE");
    assert_eq!(world.asked("open_wallet"), 0);
}

// Verifies: MER-003 (I, E), MER-006 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn an_upgrade_and_a_change_of_category_wait_for_the_staff() {
    let world = stage("shop+paid".to_owned()).await;
    let up = json!({"merchantId": MERCHANT, "etag": world.etag(), "applicationId": APPLICATION,
        "kind": "MERCHANT_KIND_SOLE_TRADER"});
    let asked = world.does(ME, "Upgrade", 1, up).await.unwrap();
    assert_eq!(asked["merchant"]["kind"], "MERCHANT_KIND_MICRO");
    assert_eq!(asked["merchant"]["feePlan"], "micro");
    identified(&world).await;
    assert_eq!(world.db.ask("SELECT kind FROM merchants.merchant"), "micro");
    let decide = json!({"merchantId": MERCHANT, "etag": world.etag(), "reasonCode": "checked",
        "decision": "MERCHANT_DECISION_APPROVE"});
    world.staff("DecideApplication", 2, decide).await.unwrap();
    assert_eq!(world.db.ask("SELECT kind FROM merchants.merchant"), "micro");
    let mut contract = json!({"merchantId": MERCHANT, "etag": world.etag(), "version": "v1",
        "documentRef": "00000000-0000-4000-8000-000000000011"});
    world
        .does(ME, "AcceptContract", 5, contract.clone())
        .await
        .unwrap();
    contract = json!({"merchantId": MERCHANT, "etag": world.etag(), "reasonCode": "checked"});
    world.staff("ApproveContract", 6, contract).await.unwrap();
    let now = world
        .db
        .ask("SELECT id || kind || fee_plan FROM merchants.merchant");
    assert_eq!(now, format!("{MERCHANT}sole_tradersole_trader"));
    let into = json!({"merchantId": MERCHANT, "etag": world.etag(), "category": "7995",
        "evidence": ["00000000-0000-4000-8000-000000000014"]});
    let asked = world.does(ME, "ChangeCategory", 4, into).await.unwrap();
    assert_eq!(asked["merchant"]["category"], "5411");
    let decide = json!({"merchantId": MERCHANT, "etag": world.etag(), "reasonCode": "checked",
        "decision": "MERCHANT_DECISION_APPROVE"});
    world.staff("DecideApplication", 7, decide).await.unwrap();
    assert_eq!(world.standing(), "restricted");
    assert!(world.tends().await);
    assert_eq!(
        world.asked("RiskCase"),
        1,
        "{:?}",
        world.outside.state().calls
    );
}

// Verifies: MER-004 (U, S).
#[tokio::test(flavor = "multi_thread")]
async fn a_restricted_category_needs_papers_and_a_reason() {
    let world = World::new().await;
    let mut ask = trader("Corner Shop");
    ask["category"] = json!("7995");
    let made = world.does(ME, "Apply", 1, ask).await.unwrap();
    assert_eq!(
        made["merchant"]["categoryClass"],
        "MERCHANT_CATEGORY_CLASS_RESTRICTED"
    );
    identified(&world).await;
    let mut decide = json!({"merchantId": made["merchant"]["id"], "etag": world.etag(),
        "reasonCode": "checked", "decision": "MERCHANT_DECISION_APPROVE"});
    let bare = world.staff("DecideApplication", 2, decide.clone()).await;
    assert_eq!(bare, Err("WLT-0002".to_owned()));
    decide["evidence"] = json!(["00000000-0000-4000-8000-000000000013"]);
    world.staff("DecideApplication", 3, decide).await.unwrap();
}

// Verifies: MER-011 (E, S), MER-012 (S, I), MER-013 (S), MER-016 (S).
#[tokio::test(flavor = "multi_thread")]
async fn everybody_reaches_only_what_the_role_opens() {
    let world = stage("shop+till2+cashier+manager+paid".to_owned()).await;
    let list = json!({"merchantId": MERCHANT});
    let seen = |answer: Value| answer["payments"].as_array().map_or(0, Vec::len);
    assert_eq!(
        seen(
            world
                .does(ME, "ListPayments", 1, list.clone())
                .await
                .unwrap()
        ),
        1
    );
    assert_eq!(
        seen(
            world
                .does(MANAGER, "ListPayments", 1, list.clone())
                .await
                .unwrap()
        ),
        1
    );
    // The payment came before the shift of the cashier.
    let own = world.does(CASHIER, "ListPayments", 1, list.clone()).await;
    assert_eq!(own.map_or(0, seen), 0);
    let one = json!({"merchantId": MERCHANT, "paymentId": PAID});
    assert_eq!(
        world.does(CASHIER, "GetPayment", 1, one).await,
        Err("WLT-0004".to_owned())
    );
    // The rights in parties do not help a person whom this module does not know.
    let other = "pty_01jv000000e00800000000000x";
    assert_eq!(
        world.does(other, "ListPayments", 1, list.clone()).await,
        Err("WLT-0004".to_owned())
    );
    // And without them nobody passes.
    world.outside.state().turned.insert("has_right");
    assert_eq!(
        world.does(ME, "ListPayments", 1, list.clone()).await,
        Err("WLT-0004".to_owned())
    );
    world.outside.state().silent.insert("has_right");
    assert_eq!(
        world.does(ME, "ListPayments", 1, list).await,
        Err("WLT-0010".to_owned())
    );
}

fn hire(person: &str, role: &str, rights: &[&str], limit: i64) -> Value {
    json!({"merchantId": MERCHANT, "shopId": SHOP, "partyId": person, "role": role,
        "rights": rights, "refundLimit": money(limit), "refundDayLimit": money(limit)})
}

// Verifies: MER-011 (S), MER-016 (S).
#[tokio::test(flavor = "multi_thread")]
async fn nobody_gives_more_than_he_has() {
    let world = stage("shop+manager".to_owned()).await;
    let sell = "MERCHANT_RIGHT_SELL";
    let cashier = "MERCHANT_ROLE_CASHIER";
    let cases = [
        hire(CASHIER, "MERCHANT_ROLE_OWNER", &[sell], 0),
        hire(CASHIER, "MERCHANT_ROLE_MANAGER", &[sell], 0),
        hire(CASHIER, cashier, &[sell, "MERCHANT_RIGHT_REPORT"], 0),
        hire(CASHIER, cashier, &[sell], 5001),
        hire(MANAGER, cashier, &[sell], 0),
    ];
    for (key, ask) in (1..).zip(cases) {
        let done = world.does(MANAGER, "AddCashier", key, ask.clone()).await;
        assert_eq!(done, Err("WLT-0005".to_owned()), "{ask}");
    }
    assert!(
        world
            .does(
                ME,
                "AddCashier",
                1,
                hire(CASHIER, "MERCHANT_ROLE_OWNER", &[sell], 0)
            )
            .await
            .is_err()
    );
    world
        .does(
            MANAGER,
            "AddCashier",
            9,
            hire(CASHIER, cashier, &[sell], 100),
        )
        .await
        .unwrap();
    // Nobody ends the access of an owner.
    let end = json!({"merchantId": MERCHANT, "shopId": SHOP, "partyId": PERSON});
    assert!(world.does(MANAGER, "RemoveAccess", 10, end).await.is_err());
    // The relation in parties follows, once.
    assert!(world.tends().await && world.tends().await);
    assert_eq!(world.asked(&format!("party: \"{CASHIER}\"")), 1);
}

// Verifies: MER-014 (I, F), MER-015 (I, F), MER-073 (P).
#[tokio::test(flavor = "multi_thread")]
async fn a_shift_belongs_to_one_person_and_ends_with_the_access() {
    let world = stage("shop+cashier".to_owned()).await;
    let ask = json!({"merchantId": MERCHANT, "tillId": TILL});
    let shift = world
        .does(CASHIER, "OpenShift", 1, ask.clone())
        .await
        .unwrap();
    let again = world.does(CASHIER, "OpenShift", 2, ask.clone()).await;
    let open = || {
        world
            .db
            .ask("SELECT count(*) FROM merchants.shift WHERE closed_at IS NULL")
    };
    assert_eq!(open(), "1", "{again:?}");
    let code = json!({"merchantId": MERCHANT, "tillId": TILL, "amount": money(700)});
    world
        .does(CASHIER, "CreateDynamicCode", 3, code.clone())
        .await
        .unwrap();
    // Nobody but the person closes it by hand, and a closed one gives the same totals again.
    let close = json!({"merchantId": MERCHANT, "shiftId": shift["shift"]["id"],
        "cashEntered": money(900)});
    let first = world
        .does(CASHIER, "CloseShift", 4, close.clone())
        .await
        .unwrap();
    assert_eq!(
        world.does(CASHIER, "CloseShift", 4, close).await.unwrap(),
        first
    );
    world
        .does(CASHIER, "OpenShift", 5, ask.clone())
        .await
        .unwrap();
    // The person leaves: the shift ends and nothing opens any more.
    let person = PartyId::parse(CASHIER).unwrap();
    told(
        world
            .module
            .person_ended(&mut world.context(), person, None)
            .await,
    )
    .unwrap();
    assert_eq!(open(), "0");
    assert!(
        world
            .does(CASHIER, "CreateDynamicCode", 6, code)
            .await
            .is_err()
    );
    assert!(
        world
            .does(CASHIER, "OpenShift", 7, ask.clone())
            .await
            .is_err()
    );
    // A forgotten shift ends by itself and was not counted.
    world.does(ME, "OpenShift", 8, ask).await.unwrap();
    world.later(57_601);
    assert!(world.tends().await);
    assert_eq!(open(), "0");
    let counted = world
        .db
        .ask("SELECT counted FROM merchants.shift ORDER BY row_id DESC LIMIT 1");
    assert_eq!(counted, "f");
}

// Verifies: MER-015 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_leaves_its_till() {
    let world = stage("shop".to_owned()).await;
    let device = "dev_01jv000000e00800000000000d";
    let bind = json!({"merchantId": MERCHANT, "tillId": TILL, "deviceId": device});
    world.does(ME, "UpdateTill", 1, bind).await.unwrap();
    world
        .does(
            ME,
            "OpenShift",
            2,
            json!({"merchantId": MERCHANT, "tillId": TILL}),
        )
        .await
        .unwrap();
    told(
        world
            .module
            .device_removed(&mut world.context(), device)
            .await,
    )
    .unwrap();
    let left = world.db.ask(
        "SELECT (SELECT count(*) FROM merchants.shift WHERE closed_at IS NULL) \
         + (SELECT count(*) FROM merchants.till WHERE device_id IS NOT NULL)",
    );
    assert_eq!(left, "0");
}

// Verifies: MER-010 (I).
#[tokio::test(flavor = "multi_thread")]
async fn tills_have_an_end() {
    let world = stage("shop+till2".to_owned()).await;
    let ask = json!({"merchantId": MERCHANT, "shopId": SHOP});
    let all = Box::pin(futures_all(&world, &ask)).await;
    let made = all.iter().filter(|done| done.is_ok()).count();
    assert_eq!(made, 1, "{all:?}");
    assert!(
        all.iter()
            .filter_map(|d| d.as_ref().err())
            .all(|code| code == "WLT-2102")
    );
}

async fn futures_all(world: &World, ask: &Value) -> Vec<Result<Value, String>> {
    let (a, b, c) = tokio::join!(
        world.does(ME, "AddTill", 1, ask.clone()),
        world.does(ME, "AddTill", 2, ask.clone()),
        world.does(ME, "AddTill", 3, ask.clone()),
    );
    vec![a, b, c]
}

// Verifies: MER-020 (I), MER-021 (S).
#[tokio::test(flavor = "multi_thread")]
async fn payers_see_only_an_approved_name() {
    let world = stage("applied+rival".to_owned()).await;
    let name =
        |name: &str| json!({"merchantId": MERCHANT, "etag": world.etag(), "publicName": name});
    assert_eq!(
        world.does(ME, "ChangeName", 1, name("River Bakery")).await,
        Err("WLT-2104".to_owned())
    );
    assert_eq!(
        world.does(ME, "ChangeName", 2, name("Example Bank")).await,
        Err("WLT-2104".to_owned())
    );
    world
        .does(ME, "ChangeName", 3, name("River Bakerv"))
        .await
        .unwrap();
    world
        .does(ME, "ChangeName", 4, name("Rlver 8akery"))
        .await
        .unwrap();
    assert!(world.tends().await);
    assert!(
        world.asked("Review") >= 1,
        "{:?}",
        world.outside.state().calls
    );
    let world = stage("shop".to_owned()).await;
    let change = json!({"merchantId": MERCHANT, "etag": world.etag(), "publicName": "Lake Shop"});
    world.does(ME, "ChangeName", 5, change).await.unwrap();
    let shown = || world.db.ask("SELECT public_name FROM merchants.merchant");
    assert_eq!(shown(), "Corner Shop");
    let decide = json!({"merchantId": MERCHANT, "etag": world.etag(), "reasonCode": "checked",
        "decision": "MERCHANT_DECISION_REFUSE"});
    world.staff("ApproveName", 6, decide).await.unwrap();
    assert_eq!(shown(), "Corner Shop");
}

// Verifies: MER-012 (S).
#[tokio::test(flavor = "multi_thread")]
async fn staff_do_not_decide_about_their_own_shop() {
    let world = stage("shop".to_owned()).await;
    world.outside.state().turned.insert("own_record");
    let ask = json!({"merchantId": MERCHANT, "etag": world.etag(), "reasonCode": "checked",
        "status": "MERCHANT_STATE_SUSPENDED"});
    assert_eq!(
        world.staff("SetStatus", 1, ask).await,
        Err("WLT-0005".to_owned())
    );
    assert_eq!(world.standing(), "active");
}

// Verifies: MER-001 (I), MER-004 (S). Example: MER-004/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_second_merchant_and_a_forbidden_category_are_refused() {
    let world = stage("shop".to_owned()).await;
    let ask = |category: &str| {
        let mut ask = trader("River Bakery");
        ask["category"] = json!(category);
        ask
    };
    let made = || world.db.ask("SELECT count(*) FROM merchants.merchant");
    let before = made();
    assert_eq!(
        world.does(ME, "Apply", 1, ask("5411")).await,
        Err("WLT-2100".to_owned())
    );
    let world2 = stage("new".to_owned()).await;
    assert_eq!(
        world2.does(ME, "Apply", 1, ask("9999")).await,
        Err("WLT-2101".to_owned())
    );
    assert_eq!(
        world2.db.ask("SELECT count(*) FROM merchants.merchant"),
        "0"
    );
    assert_eq!(made(), before);
}

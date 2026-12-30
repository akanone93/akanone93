// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Disputes, risk and the end of a merchant.

use kit_ids::PartyId;
use merchants::{Disputed, MerchantState, Stand};
use serde_json::{Value, json};

use crate::help::{sale, told};
use crate::seed::{CASHIER, ME, MERCHANT, NOTICE, RIVAL, movement};
use crate::stage::{money, stage};
use crate::world::World;

async fn opened(words: &str) -> World {
    stage(words.to_owned()).await
}

fn disputed(number: u32) -> Disputed {
    Disputed {
        dispute: format!("dsp_01jv000000e0080000000000{number:02}"),
        movement: movement(number),
        reason: "goods_missing".to_owned(),
        amount: 500,
        deadline: None,
    }
}

// Verifies: MER-080 (I, E), MER-081 (F, I).
#[tokio::test(flavor = "multi_thread")]
async fn a_dispute_waits_for_the_merchant_until_the_deadline() {
    let world = opened("shop+paid").await;
    for _ in 0..2 {
        let news = disputed(1);
        told(
            world
                .module
                .dispute_opened(&mut world.context(), &news)
                .await,
        )
        .unwrap();
    }
    assert!(world.tends().await);
    assert_eq!(world.asked("kind: \"dispute\""), 1);
    let id = world.db.ask("SELECT id FROM merchants.dispute_notice");
    let file = |number: u32| {
        json!({"merchantId": MERCHANT, "noticeId": id,
            "evidence": [format!("00000000-0000-4000-8000-{number:012}")]})
    };
    world.does(ME, "SubmitEvidence", 1, file(15)).await.unwrap();
    world.does(ME, "SubmitEvidence", 2, file(16)).await.unwrap();
    assert!(world.tends().await);
    assert_eq!(
        world.asked("errand dispute"),
        2,
        "{:?}",
        world.outside.state().calls
    );
    world.later(604_801);
    assert_eq!(
        world.does(ME, "SubmitEvidence", 3, file(17)).await,
        Err("WLT-2110".to_owned())
    );
    let decide = async |won| {
        let news = disputed(1).dispute;
        told(
            world
                .module
                .dispute_decided(&mut world.context(), &news, won)
                .await,
        )
        .unwrap();
    };
    decide(false).await;
    decide(true).await;
    let end = world
        .db
        .ask("SELECT state || reserve_effect FROM merchants.dispute_notice");
    assert_eq!(end, "lost500");
    // One that nobody answered expires.
    let world = opened("shop+paid+dispute").await;
    world.later(604_801);
    assert!(world.tends().await);
    assert_eq!(
        world.db.ask("SELECT state FROM merchants.dispute_notice"),
        "expired"
    );
    let late = json!({"merchantId": MERCHANT, "noticeId": NOTICE});
    assert_eq!(
        world.does(ME, "AcceptDispute", 1, late).await,
        Err("WLT-2110".to_owned())
    );
}

// Verifies: MER-082 (U, I).
#[tokio::test(flavor = "multi_thread")]
async fn too_many_disputes_restrict_the_merchant() {
    let world = opened("shop").await;
    for number in 1..=3 {
        world.paid(number, None, 1000);
    }
    world.settle();
    for number in 1..=3 {
        assert_eq!(world.standing(), "active");
        told(
            world
                .module
                .dispute_opened(&mut world.context(), &disputed(number))
                .await,
        )
        .unwrap();
    }
    assert_eq!(
        (world.standing().as_str(), world.published("statusChanged")),
        ("restricted", 1)
    );
    assert!(world.tends().await);
    assert_eq!(
        (world.asked("RiskCase"), world.asked("kind: \"restricted\"")),
        (1, 1)
    );
}

// Verifies: MER-083 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn growth_relatives_and_refunds_are_reported_once_a_day() {
    let world = opened("shop+funds").await;
    let one = |number: u32, amount| {
        let mut one = sale(None, amount, Stand::Completed);
        one.reference = Some(crate::seed::reference(number));
        one
    };
    world.moves(1, one(1, 100_000)).await.unwrap();
    assert!(world.tends().await);
    assert_eq!(world.asked("RiskCase"), 0);
    world.moves(2, one(2, 1)).await.unwrap();
    world.moves(3, one(3, 1)).await.unwrap();
    for _ in 0..2 {
        world
            .module
            .watch_sales(&mut world.context())
            .await
            .unwrap();
    }
    assert!(world.tends().await);
    assert_eq!(world.asked("reason: \"growth\""), 1);
    world.outside.state().turned.insert("related");
    world.moves(4, one(4, 5)).await.unwrap();
    assert!(world.tends().await);
    assert_eq!(world.asked("reason: \"related\""), 1);
    let sums = world
        .db
        .ask("SELECT paid || ' ' || refunded FROM merchants.day_total");
    assert_eq!(sums, "100007 0");
}

// Verifies: MER-084 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_new_merchant_is_settled_later_for_some_days() {
    let world = opened("shop+paid").await;
    let merchant = kit_ids::MerchantId::parse(MERCHANT).unwrap();
    let timing = async || {
        told(world.module.terms(&mut world.context(), merchant).await)
            .unwrap()
            .timing
    };
    assert_eq!(timing().await, "delayed");
    world.later(604_799);
    assert!(world.tends().await);
    assert_eq!(timing().await, "delayed");
    world.later(604_801);
    assert!(world.tends().await && world.tends().await);
    assert_eq!(timing().await, "immediate");
    assert_eq!(world.published("statusChanged"), 1);
}

fn status(world: &World, state: &str) -> Value {
    json!({"merchantId": MERCHANT, "etag": world.etag(), "reasonCode": "checked",
        "status": format!("MERCHANT_STATE_{state}")})
}

// Verifies: MER-085 (F).
#[tokio::test(flavor = "multi_thread")]
async fn news_of_parties_only_make_it_worse() {
    let world = opened("shop").await;
    let reason = kit_contract::Code::parse("sanctions").unwrap();
    let party = PartyId::parse(ME).unwrap();
    let news = async |state| {
        let mut context = world.context();
        told(
            world
                .module
                .party_restricted(&mut context, party, state, &reason)
                .await,
        )
        .unwrap();
    };
    news(MerchantState::Suspended).await;
    news(MerchantState::Restricted).await;
    news(MerchantState::Suspended).await;
    assert_eq!(
        (world.standing().as_str(), world.published("statusChanged")),
        ("suspended", 1)
    );
    let old = status(&world, "ACTIVE");
    world.staff("SetStatus", 1, old.clone()).await.unwrap();
    // A decision on an old state is none.
    assert_eq!(
        world.staff("SetStatus", 2, old).await,
        Err("WLT-0006".to_owned())
    );
}

// Verifies: MER-087 (I, E).
#[tokio::test(flavor = "multi_thread")]
async fn a_merchant_ends_only_when_nothing_is_open() {
    let world = opened("shop+link+once+key+cashier").await;
    let close = || json!({"merchantId": MERCHANT, "etag": world.etag(), "reasonCode": "ends"});
    let owned = PartyId::parse(ME).unwrap();
    let open = world
        .module
        .obligations(&mut world.context(), owned)
        .await
        .unwrap();
    assert_eq!((open.len(), open[0].action.as_str()), (1, "close_merchant"));
    assert!(
        !world
            .module
            .close_party(&mut world.context(), owned)
            .await
            .unwrap()
    );
    world
        .claims(1, &sale(Some(crate::seed::LINK), 1000, Stand::Asking))
        .await
        .unwrap();
    assert_eq!(
        world.does(ME, "Close", 1, close()).await,
        Err("WLT-2112".to_owned())
    );
    world
        .moves(1, sale(Some(crate::seed::LINK), 1000, Stand::NotPaid))
        .await
        .unwrap();
    // Every kind of money that waits holds it.
    for part in ["reserve", "held", "wallet"] {
        {
            let mut outside = world.outside.state();
            outside.funds = merchants::Funds::default();
            match part {
                "reserve" => outside.funds.reserve = 1,
                "held" => outside.funds.held = 1,
                _ => outside.funds.wallet = 1,
            }
        }
        assert_eq!(
            world.does(ME, "Close", 1, close()).await,
            Err("WLT-2112".to_owned()),
            "{part}"
        );
    }
    world.outside.state().funds = merchants::Funds {
        unsettled: 70,
        ..Default::default()
    };
    let ask = close();
    let first = world.does(ME, "Close", 1, ask.clone()).await.unwrap();
    assert_eq!(world.does(ME, "Close", 1, ask).await.unwrap(), first);
    assert_eq!(
        (world.standing().as_str(), world.asked("pay_out")),
        ("closed", 1)
    );
    let left = world.db.ask(
        "SELECT (SELECT count(*) FROM merchants.code WHERE state = 'open') \
         + (SELECT count(*) FROM merchants.link WHERE state = 'open') \
         + (SELECT count(*) FROM merchants.api_key WHERE revoked_at IS NULL) \
         + (SELECT count(*) FROM merchants.person_access WHERE active \
             AND role <> 'owner')",
    );
    assert_eq!(left, "0");
    assert!(world.tends().await);
    assert_eq!(
        (world.asked("CloseWallet"), world.asked("held: true")),
        (1, 0),
        "{:?}",
        world.outside.state().calls
    );
    assert!(
        world
            .module
            .close_party(&mut world.context(), owned)
            .await
            .unwrap()
    );
    let ask = sale(crate::help::STATIC, 1000, Stand::Asking);
    assert_eq!(world.claims(9, &ask).await, Err("WLT-2105".to_owned()));
}

// Verifies: MER-087 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_cashier_leaves_every_shop_at_the_end() {
    let world = opened("shop+cashier").await;
    let person = PartyId::parse(CASHIER).unwrap();
    let open = world
        .module
        .obligations(&mut world.context(), person)
        .await
        .unwrap();
    assert_eq!((open.len(), open[0].action.as_str()), (1, "leave_shop"));
    world.outside.state().silent.insert("errand");
    let _tried = world.module.close_party(&mut world.context(), person).await;
    world.outside.state().silent.clear();
    assert!(
        world
            .module
            .close_party(&mut world.context(), person)
            .await
            .unwrap()
    );
    world.later(4000);
    assert!(world.tends().await);
    assert!(
        world.asked("held: false") >= 1 && world.asked("held: true") == 0,
        "{:?}",
        world.outside.state().calls
    );
    let left = world.module.obligations(&mut world.context(), person).await;
    assert_eq!(left.unwrap().len(), 0);
}

// Verifies: MER-071 (I), MER-097 (P).
#[tokio::test(flavor = "multi_thread")]
async fn the_owner_sees_batches_and_only_the_own_ones() {
    let world = opened("shop+cashier+paid").await;
    let ask = json!({"merchantId": MERCHANT, "batchId": "stb_01jv000000e00800000000000b"});
    let seen = world
        .does(ME, "GetSettlement", 1, ask.clone())
        .await
        .unwrap();
    assert_eq!(seen["lines"][0]["net"], money(988));
    assert!(
        world
            .does(CASHIER, "GetSettlement", 2, ask.clone())
            .await
            .is_err()
    );
    world.outside.state().turned.insert("batches_known");
    assert_eq!(
        world.does(ME, "GetSettlement", 3, ask).await,
        Err("WLT-0004".to_owned())
    );
}

// Verifies: MER-074 (U).
#[tokio::test(flavor = "multi_thread")]
async fn a_price_list_has_an_end() {
    let world = opened("shop").await;
    let list = |count: usize, etag: &str| {
        let items: Vec<Value> = (0..count)
            .map(|n| json!({"name": format!("Item {n}"), "amount": money(100)}))
            .collect();
        json!({"merchantId": MERCHANT, "etag": etag, "items": items})
    };
    let etag = || world.db.ask("SELECT price_etag FROM merchants.merchant");
    let first = etag();
    assert_eq!(
        world.does(ME, "PutPriceList", 1, list(3, &first)).await,
        Err("WLT-0002".to_owned())
    );
    world
        .does(ME, "PutPriceList", 2, list(2, &first))
        .await
        .unwrap();
    assert_eq!(
        world.does(ME, "PutPriceList", 3, list(1, &first)).await,
        Err("WLT-0006".to_owned())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_own_merchant_is_the_one_acted_for_and_no_other() {
    let world = opened("shop+rival").await;
    for whom in [None, Some(ME), Some(MERCHANT)] {
        let found = world.acting("GetOwnMerchant", whom, json!({})).await;
        assert_eq!(found, Ok(json!({"merchantId": MERCHANT})), "{whom:?}");
    }
    // Acting for somebody without a merchant does not fall back to the own one.
    let nobody = world
        .acting("GetOwnMerchant", Some(CASHIER), json!({}))
        .await;
    assert_eq!(nobody, Err("WLT-0004".to_owned()));
    // Finding a merchant gives no right in it.
    world.outside.state().turned.insert("has_right");
    let refused = world.acting("GetOwnMerchant", Some(RIVAL), json!({})).await;
    assert_eq!(refused, Err("WLT-0004".to_owned()));
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A program that dies at any step of a flow and is asked again with the same key ends where
//! it would have ended: one effect.

use core::panic::Location;
use core::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use kit_contract::Caller;
use kit_contract::testing::COMPANY;
use kit_flow::{Boundaries, Boundary, Watch};
use serde_json::{Value, json};

use crate::offers::{completed, coupon_terms, points_tenth, xaf};
use crate::world::{World, art, caller, id, partner_side};

struct Dies {
    left: AtomicU32,
}

impl Watch for Dies {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        let left = self.left.fetch_sub(1, Ordering::SeqCst);
        assert!(left != 0, "the program dies at {boundary:?}");
    }
}

/// Runs the flow once for each of its boundaries, dies there and repeats it. `effects` is a
/// question to the database with this one answer when the flow has happened once.
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn survives(
    start: impl AsyncFn() -> World,
    name: &'static str,
    request: Value,
    effects: &str,
) {
    let kind = match name {
        "ApplyAsPartner" | "SubmitVersion" => partner_side(name),
        "OpenMiniApp" | "RequestScopes" | "PreparePayment" | "ApproveMandate" | "EndMandate"
        | "RedeemPoints" => Caller::Customer,
        "ExchangeCode" | "RefundPayment" | "ChargeMandate" => Caller::Partner,
        _ => Caller::Staff,
    };
    let mut died = 0;
    for step in 0.. {
        let world = start().await;
        let mortal = Arc::new(Dies {
            left: AtomicU32::new(step),
        });
        let mut watched = world.clone();
        watched.module = world.module.clone().watched_by(Boundaries::watched(mortal));
        let (first_ask, body) = (caller(name, kind), request.clone());
        let first = tokio::spawn(async move { watched.ask(&first_ask, name, 1, body).await }).await;
        if let Ok(done) = first {
            done.unwrap();
            break;
        }
        died += 1;
        let ask = caller(name, kind);
        world.ask(&ask, name, 1, request.clone()).await.unwrap();
        world.ask(&ask, name, 1, request.clone()).await.unwrap();
        assert_eq!(world.one(effects), "1", "{name} at step {step}");
    }
    assert!(died > 0, "{name} has no boundary");
}

// Verifies: MKT-001, MKT-002.
#[tokio::test(flavor = "multi_thread")]
async fn an_application_survives_a_crash_at_every_step() {
    let request = json!({ "contractRef": "doc.contract", "dpaRef": "doc.dpa",
        "incidentContactsRef": "vault.contacts", "bankAccountRef": "vault.bank" });
    let effects = "SELECT count(*) FROM market.partner WHERE state = 'checking'";
    survives(World::empty, "ApplyAsPartner", request, effects).await;
}

// Verifies: MKT-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_submission_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.add_version("0a", 2, "draft", &art('b'));
        world
    };
    let request = json!({ "miniAppId": id("mna", "0a"), "versionNumber": 2, "revision": 1 });
    let effects = "SELECT count(*) FROM market.version WHERE state = 'testing'";
    survives(start, "SubmitVersion", request, effects).await;
}

// Verifies: MKT-018, MKT-020.
#[tokio::test(flavor = "multi_thread")]
async fn an_opening_and_a_restart_survive_a_crash_at_every_step() {
    let request = json!({ "miniAppId": id("mna", "0a") });
    let effects = "SELECT count(*) FROM market.request WHERE operation = 'OpenMiniApp'";
    survives(World::new, "OpenMiniApp", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.stopped();
        world
    };
    let request = json!({ "miniAppId": id("mna", "0a"), "reasonCode": "fixed" });
    let effects = "SELECT count(*) FROM market.version AS v
        JOIN market.mini_app AS a ON a.id = v.mini_app_id
        WHERE v.state = 'rolling_out' AND a.resumed_at IS NOT NULL";
    survives(start, "ResumeMiniApp", request, effects).await;
}

// Verifies: MKT-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_paid_place_survives_a_crash_at_every_step() {
    let request = json!({ "miniAppId": id("mna", "0a"), "endsAt": "2099-01-01T00:00:00.000Z",
        "etag": 0, "reasonCode": "sold" });
    let effects = "SELECT sum(etag) FROM market.paid_place";
    survives(World::new, "PutPaidPlace", request, effects).await;
}

// Verifies: MKT-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::empty().await;
        world.add_partner("0a", COMPANY, "checking");
        world
    };
    let money = json!({ "currencyCode": "XAF", "minorUnits": "100" });
    let request = json!({ "partnerId": id("ptn", "0a"), "decision": "MARKET_DECISION_APPROVE",
        "reasonCode": "complete", "feeCode": "partner.share",
        "limits": { "perPayment": money, "perDay": money, "perMandate": money } });
    let effects = "SELECT count(*) FROM market.partner WHERE state = 'active'";
    survives(start, "DecidePartner", request, effects).await;
}

// Verifies: MKT-030, MKT-033.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_and_its_exchange_survive_a_crash_at_every_step() {
    let request = json!({ "miniAppId": id("mna", "0a"), "versionNumber": 1,
        "scopes": ["MARKET_SCOPE_NAME"] });
    let effects = "SELECT count(*) FROM market.access_code";
    survives(World::new, "RequestScopes", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.granted();
        world
    };
    let effects = "SELECT count(*) FROM market.access_code WHERE used_at IS NOT NULL";
    survives(start, "ExchangeCode", json!({ "code": "tok-1" }), effects).await;
}

// Verifies: MKT-043, MKT-046.
#[tokio::test(flavor = "multi_thread")]
async fn a_sheet_and_a_refund_survive_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.payments("open");
        world
    };
    let request = json!({ "requestId": id("req", "0a") });
    let effects = "SELECT count(*) FROM market.payment_request WHERE state = 'reviewing'";
    survives(start, "PreparePayment", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.payments("paid");
        world
    };
    let request = json!({ "requestId": id("req", "0a"),
        "amount": { "currencyCode": "XAF", "minorUnits": "500" } });
    let effects = "SELECT count(*) FROM market.refund";
    survives(start, "RefundPayment", request, effects).await;
}

// Verifies: MKT-050, MKT-052.
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_and_its_charge_survive_a_crash_at_every_step() {
    let limited = async || {
        let world = World::new().await;
        world.with_limits(100_000);
        world
    };
    let money = json!({ "currencyCode": "XAF", "minorUnits": "500" });
    let request = json!({ "miniAppId": id("mna", "0a"), "maxPerCharge": money,
        "maxPerPeriod": money, "period": "MARKET_PERIOD_MONTH",
        "validTo": "2099-01-01T00:00:00.000Z" });
    let effects = "SELECT count(*) FROM market.mandate";
    survives(limited, "ApproveMandate", request, effects).await;
    let start = async || {
        let world = World::new().await;
        world.mandates(1000);
        world
    };
    let request = json!({ "mandateId": id("mnd", "0a"), "amount": money, "reference": "R-1" });
    let effects = "SELECT count(*) FROM market.charge";
    survives(start, "ChargeMandate", request, effects).await;
    let request = json!({ "mandateId": id("mnd", "0a") });
    let effects = "SELECT count(*) FROM market.mandate WHERE state = 'ended'";
    survives(start, "EndMandate", request, effects).await;
}

// Verifies: MKT-070.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        let terms = coupon_terms(Some("save-fifty"));
        world
            .others
            .said()
            .terms
            .insert("offer.common".to_owned(), terms);
        world
    };
    let request = json!({ "termsRef": "offer.common" });
    let effects = "SELECT count(*) FROM market.offer AS o
        JOIN market.coupon AS c ON c.offer_id = o.id";
    survives(start, "PutOffer", request, effects).await;
}

// Verifies: MKT-083.
#[tokio::test(flavor = "multi_thread")]
async fn a_redemption_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.others.said().rate = Some(crate::points::rate());
        world.lot("0a", 500, "1 year");
        world
    };
    let request = json!({ "points": "200" });
    let effects = "SELECT count(*) FROM market.redemption AS r, market.points_lot AS l
        WHERE r.points = 200 AND l.remaining = 300";
    survives(start, "RedeemPoints", request, effects).await;
}

// Verifies: MKT-092.
#[tokio::test(flavor = "multi_thread")]
async fn a_sheet_with_a_coupon_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.payments("open");
        world.coupon_offer("0c", "save-fifty", 50, "partner", 1);
        world
    };
    let request = json!({ "requestId": id("req", "0a"), "couponCode": "save-fifty" });
    let effects = "SELECT count(*) FROM market.payment_request
        WHERE state = 'reviewing' AND discount = 50";
    survives(start, "PreparePayment", request, effects).await;
}

/// Everything from the completed payment to the confirmed benefit and a refund of it.
async fn earns_and_gives_back(world: World) {
    let mut context = world.context();
    let module = &world.module;
    module
        .movement_completed(&mut context, &completed(1, 1_000))
        .await
        .unwrap();
    world.hold_passes();
    module.pay_benefits(&mut context).await.unwrap();
    let asked = world.others.said().rewards.clone();
    for ask in asked {
        module
            .movement_finished(&mut context, ask.movement, true, xaf(0))
            .await
            .unwrap();
    }
}

// Verifies: MKT-073, MKT-075.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_benefit_survives_a_crash_at_every_step() {
    let mut died = 0;
    for step in 0.. {
        let world = World::new().await;
        world.offer(1, "offer.points", points_tenth()).await;
        let mortal = Arc::new(Dies {
            left: AtomicU32::new(step),
        });
        let mut watched = world.clone();
        watched.module = world.module.clone().watched_by(Boundaries::watched(mortal));
        let first = tokio::spawn(earns_and_gives_back(watched)).await;
        if first.is_ok() {
            break;
        }
        died += 1;
        earns_and_gives_back(world.clone()).await;
        earns_and_gives_back(world.clone()).await;
        let effects = "SELECT (SELECT count(*) FROM market.benefit WHERE state = 'paid')
            || ' ' || (SELECT sum(remaining) FROM market.points_lot)
            || ' ' || (SELECT used || ' ' || reserved FROM market.offer)";
        assert_eq!(world.one(effects), "1 100 100 0", "at step {step}");
    }
    assert!(died > 0);
}

/// Runs a job once for each of its boundaries, dies there and runs it twice again; `effects`
/// then has this one answer.
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn job_survives<S, R>(start: S, run: R, effects: &str, expected: &str)
where
    S: AsyncFn() -> World,
    R: Fn(World) -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>>,
{
    let mut died = 0;
    for step in 0.. {
        let world = start().await;
        let mortal = Arc::new(Dies {
            left: AtomicU32::new(step),
        });
        let mut watched = world.clone();
        watched.module = world.module.clone().watched_by(Boundaries::watched(mortal));
        if tokio::spawn(run(watched)).await.is_ok() {
            assert_eq!(world.one(effects), expected, "unstopped");
            break;
        }
        died += 1;
        run(world.clone()).await;
        run(world.clone()).await;
        assert_eq!(world.one(effects), expected, "at step {step}");
    }
    assert!(died > 0);
}

// Verifies: MKT-081, MKT-085.
#[tokio::test(flavor = "multi_thread")]
async fn expiry_and_report_survive_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.others.said().rate = Some(crate::points::rate());
        world.lot("0a", 500, "-1 day");
        world.lot("0b", 200, "1 year");
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let mut context = world.context();
            world.module.expire_points(&mut context).await.unwrap();
            world.module.pay_benefits(&mut context).await.unwrap();
            world
                .module
                .report_points_value(&mut context)
                .await
                .unwrap();
        })
    };
    let effects = "SELECT (SELECT sum(remaining) FROM market.points_lot) || ' '
        || (SELECT count(*) FROM market.points_take)";
    job_survives(start, run, effects, "200 1").await;
}

// Verifies: MKT-074.
#[tokio::test(flavor = "multi_thread")]
async fn a_link_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.offer(1, "offer.points", points_tenth()).await;
        world.completes(&completed(1, 1_000)).await;
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let mut context = world.context();
            let linked = marketplace::Linked {
                source: crate::offers::movement(1),
                link: crate::offers::movement(2),
                amount: xaf(400),
            };
            world
                .module
                .movement_linked(&mut context, &linked)
                .await
                .unwrap();
        })
    };
    let effects = "SELECT b.value || ' ' || o.reserved FROM market.benefit AS b, market.offer AS o";
    job_survives(start, run, effects, "60 60").await;
}

// Verifies: MKT-110, MKT-112.
#[tokio::test(flavor = "multi_thread")]
async fn a_referral_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        let terms = marketplace::OfferTerms {
            movement_type: kit_contract::Code::parse("referral").unwrap(),
            ..crate::offers::cashback(30)
        };
        world.offer(1, "offer.referral", terms).await;
        world
            .customer_does("CreateReferral", 2, json!({}))
            .await
            .unwrap();
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let code = world.one("SELECT code FROM market.referral_link");
            let code = kit_contract::Token::parse(&code).unwrap();
            let friend = kit_ids::PartyId::parse(&crate::world::id("pty", "0x")).unwrap();
            let mut context = world.context();
            let module = &world.module;
            module
                .registered_through(&mut context, friend, &code)
                .await
                .unwrap();
            let done = crate::referrals::uses(&world, 1, friend, 500);
            module
                .movement_completed(&mut context, &done)
                .await
                .unwrap();
            module.settle_referrals(&mut context).await.unwrap();
            world.hold_passes();
            world.settles().await;
            module.settle_referrals(&mut context).await.unwrap();
        })
    };
    let effects = "SELECT (SELECT string_agg(state, ',') FROM market.referral) || ' '
        || (SELECT used || ' ' || reserved FROM market.offer)";
    job_survives(start, run, effects, "rewarded 60 0").await;
}

// Verifies: MKT-076.
#[tokio::test(flavor = "multi_thread")]
async fn marketing_survives_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        world.offer(1, "offer.points", points_tenth()).await;
        let person = kit_ids::PartyId::parse(kit_contract::testing::PERSON).unwrap();
        world.others.said().audience = vec![person];
        world.others.said().marketing.insert(person);
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let offer = world.one("SELECT id FROM market.offer");
            let offer = kit_ids::OfferId::parse(&offer).unwrap();
            let mut context = world.context();
            let module = &world.module;
            module
                .announce_offer(&mut context, offer, None)
                .await
                .unwrap();
            module.send_marketing(&mut context).await.unwrap();
        })
    };
    // Claimed once; never more than one message recorded as sent.
    let effects = "SELECT count(*) FILTER (WHERE state = 'sent') || ' ' || count(*)
        FROM market.marketing";
    job_survives(start, run, effects, "1 1").await;
}

// Verifies: MKT-122, MKT-123.
#[tokio::test(flavor = "multi_thread")]
async fn a_closure_and_the_end_of_a_partner_survive_a_crash_at_every_step() {
    use kit_contract::shared::closure::{self, ClosureParticipant};

    let start = async || {
        let world = World::new().await;
        world.payments("open");
        world.lot("0a", 500, "1 year");
        world.seed("market.mandate", &crate::keys::mandate_row());
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let mut context = world.context();
            let ask = kit_contract::testing::admitted::<closure::op::Close>(Caller::System);
            let request = closure::CloseRequest {
                party_id: kit_ids::PartyId::parse(kit_contract::testing::PERSON).unwrap(),
                closure_id: kit_ids::CaseId::parse(&id("cas", "0a")).unwrap(),
            };
            let module = &world.module;
            module
                .close(&mut context, &ask.unwrap(), request)
                .await
                .unwrap();
        })
    };
    let effects = "SELECT (SELECT sum(remaining) FROM market.points_lot) || ' '
        || (SELECT state FROM market.mandate) || ' '
        || (SELECT count(*) FROM market.points_take)";
    job_survives(start, run, effects, "0 ended 1").await;

    let start = async || {
        let world = World::new().await;
        world.payments("open");
        world.seed("market.mandate", &crate::keys::mandate_row());
        let partner = id("ptn", "0a");
        world.seed(
            "market.partner",
            &format!("UPDATE market.partner SET state = 'ended' WHERE id = '{partner}'"),
        );
        world
            .as_module(&format!("SELECT market.begin_end('{partner}', 60)"))
            .unwrap();
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let mut context = world.context();
            world.module.wind_down(&mut context).await.unwrap();
        })
    };
    let effects = "SELECT (SELECT state FROM market.mandate) || ' '
        || (SELECT count(*) FROM market.partner_end WHERE wound_down) || ' '
        || (SELECT count(*) FROM market.payment_request WHERE state = 'open')";
    job_survives(start, run, effects, "ended 1 0").await;
}

// Verifies: MKT-070, MKT-121.
#[tokio::test(flavor = "multi_thread")]
async fn the_cleaning_of_calls_and_a_cut_of_offers_survive_a_crash_at_every_step() {
    let start = async || {
        let world = World::new().await;
        let (print, partner) = ("ab".repeat(32), id("ptn", "0a"));
        world.seed(
            "market.partner_key",
            &format!(
                "INSERT INTO market.partner_key (fingerprint, partner_id, environment, cause_id)
                 VALUES ('{print}', '{partner}', 'live', gen_random_uuid())"
            ),
        );
        world.seed(
            "market.partner_call",
            &format!(
                "INSERT INTO market.partner_call (fingerprint, signed_at, request_key, cause_id)
                 VALUES ('{print}', transaction_timestamp() - interval '2 hours', 'k',
                     gen_random_uuid())"
            ),
        );
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            let mut context = world.context();
            world.module.forget_calls(&mut context).await.unwrap();
        })
    };
    let effects = "SELECT count(*) FROM market.partner_call";
    job_survives(start, run, effects, "0").await;

    let start = async || {
        let world = World::new().await;
        world.offer_row("0z");
        world.seed("market.offer", "UPDATE market.offer SET partner_id = NULL");
        world.seed(
            "market.offer",
            "INSERT INTO market.offer SELECT (jsonb_populate_record(o, jsonb_build_object('id',
                'ofr_01jv000000e00800000000b' || lpad(n::text, 3, '0')))).*
             FROM market.offer AS o, generate_series(1, 200) AS n",
        );
        world
    };
    let run = |world: World| -> core::pin::Pin<Box<dyn core::future::Future<Output = ()> + Send>> {
        Box::pin(async move {
            world.completes(&crate::offers::completed(1, 1_000)).await;
        })
    };
    let effects = "SELECT count(*) FROM market.benefit";
    job_survives(start, run, effects, "200").await;
}

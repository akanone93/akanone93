// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What points pay for, what is asked again without the customer, and marketing that is tried
//! again.

use kit_contract::testing::{OTHER_PERSON, PERSON};
use kit_ids::{OfferId, PartyId};
use marketplace::{Benefit, OfferTerms};
use serde_json::{Value, json};

use crate::offers::{cashback, completed, coupon_terms, movement, xaf, xpa};
use crate::points::rate;
use crate::world::{World, id};

fn person() -> PartyId {
    PartyId::parse(PERSON).unwrap()
}

async fn rich() -> World {
    let world = World::new().await;
    world.others.said().rate = Some(rate());
    world.lot("0a", 1_000, "1 year");
    world
}

async fn redeem(world: &World, key: u32, request: Value) -> Result<Value, String> {
    world.customer_does("RedeemPoints", key, request).await
}

fn fee_of(n: u64, points: i64) -> Value {
    json!({ "points": points.to_string(), "target": "MARKET_REDEEM_TARGET_FEE",
        "feeMovementId": movement(n).to_string() })
}

fn open_points(world: &World) -> String {
    world.one("SELECT sum(remaining) FROM market.points_lot")
}

// Verifies: MKT-075, MKT-082. Whichever comes first, no part of a fee comes back twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_fee_that_points_have_paid_is_not_repaid_by_an_offer() {
    let world = rich().await;
    let person = person();
    for n in [1, 2] {
        let fee = (movement(n), person);
        world.others.said().fees.insert(fee, xaf(200));
    }
    let terms = OfferTerms {
        benefit: Benefit::FreeFee { cap: Some(900) },
        ..cashback(1)
    };
    let offer = world.offer(1, "offer.fee", terms).await;
    redeem(&world, 2, fee_of(1, 150)).await.unwrap();
    let mut paid = completed(1, 500);
    paid.fee = xaf(200);
    world.completes(&paid).await;
    assert_eq!(world.budget(&offer), "0 50");
    // The offer was first: points cannot pay the same fee.
    let mut paid = completed(2, 500);
    paid.fee = xaf(200);
    world.completes(&paid).await;
    let late = redeem(&world, 3, fee_of(2, 100)).await;
    assert_eq!(late, Err("WLT-0002".to_owned()));
}

// Verifies: MKT-082.
#[tokio::test(flavor = "multi_thread")]
async fn points_pay_a_fee_once_and_only_the_own_one() {
    let world = rich().await;
    {
        let mut said = world.others.said();
        said.fees.insert((movement(1), person()), xaf(150));
        let other = PartyId::parse(OTHER_PERSON).unwrap();
        said.fees.insert((movement(2), other), xaf(150));
    }
    let invalid: Result<Value, String> = Err("WLT-0002".to_owned());
    let unknown = Err("WLT-0004".to_owned());
    // More than the fee, a fee of somebody else, a movement nobody knows.
    assert_eq!(redeem(&world, 1, fee_of(1, 151)).await, invalid);
    assert_eq!(redeem(&world, 2, fee_of(2, 100)).await, unknown);
    assert_eq!(redeem(&world, 3, fee_of(3, 100)).await, unknown);
    // A field that does not belong to the target, and targets that are not known.
    let odd = [
        json!({ "points": "100", "feeMovementId": movement(1).to_string() }),
        json!({ "points": "100", "target": "MARKET_REDEEM_TARGET_FEE" }),
        json!({ "points": "100", "target": "MARKET_REDEEM_TARGET_UNSPECIFIED" }),
        json!({ "points": "100", "target": "MARKET_REDEEM_TARGET_BANK" }),
    ];
    for (key, request) in (4..).zip(odd) {
        assert_eq!(
            redeem(&world, key, request.clone()).await,
            invalid,
            "{request}"
        );
    }
    assert_eq!(open_points(&world), "1000");
    let done = redeem(&world, 10, fee_of(1, 150)).await.unwrap();
    assert_eq!(done["value"]["minorUnits"], "150");
    assert_eq!(redeem(&world, 10, fee_of(1, 150)).await, Ok(done));
    assert_eq!(
        redeem(&world, 11, fee_of(1, 100)).await,
        invalid,
        "paid once"
    );
    // The same key for the own wallet is another content.
    let wallet = json!({ "points": "150" });
    assert_eq!(redeem(&world, 10, wallet).await, Err("WLT-0007".to_owned()));
    assert_eq!(open_points(&world), "850");
    let direct = world.as_module(&format!(
        "SELECT outcome FROM market.redeem_points('{}', '{PERSON}', 'c',
            '00000000-0000-0000-0000-000000000001', 100, 100, 'XPA', 100, 'XAF')",
        movement(9)
    ));
    assert!(direct.unwrap_err().contains("42501"));
}

fn partner_coupon(value: i64, budget: i64, per_person: u32) -> OfferTerms {
    let mut terms = coupon_terms(None);
    let Benefit::Coupon(mut worth, mut coupon) = terms.benefit else {
        unreachable!("a coupon offer");
    };
    worth.fixed = Some(value);
    coupon.borne_by_partner = true;
    terms.benefit = Benefit::Coupon(worth, coupon);
    terms.budget = xaf(budget);
    terms.person_count = per_person;
    terms
}

async fn coupon_offer(world: &World, key: u32, code: &str, terms: OfferTerms) -> String {
    world.others.said().terms.insert(code.to_owned(), terms);
    let request = json!({ "termsRef": code, "partnerId": id("ptn", "0a") });
    let answer = world.staff_do("PutOffer", key, request).await.unwrap();
    answer["offerId"].as_str().unwrap().to_owned()
}

fn coupon_for(offer: &str, points: i64) -> Value {
    json!({ "points": points.to_string(), "target": "MARKET_REDEEM_TARGET_COUPON",
        "offerId": offer })
}

// Verifies: MKT-082.
#[tokio::test(flavor = "multi_thread")]
async fn points_buy_a_coupon_that_works_only_once_they_are_booked() {
    let world = rich().await;
    let offer = coupon_offer(&world, 1, "offer.a", partner_coupon(100, 150, 5)).await;
    let unavailable = Err("WLT-2223".to_owned());
    // The rate shown is the price: not more and not less.
    assert_eq!(
        redeem(&world, 2, coupon_for(&offer, 101)).await,
        unavailable
    );
    let done = redeem(&world, 3, coupon_for(&offer, 100)).await.unwrap();
    assert_eq!(redeem(&world, 3, coupon_for(&offer, 100)).await, Ok(done));
    let asked = world.others.said().rewards.clone();
    assert_eq!((asked[0].money, asked[0].points), (None, Some(xpa(100))));
    let codes = world.others.said().codes.clone();
    assert!(codes.iter().all(|c| *c == codes[0]), "one code");
    let count = "SELECT count(*) FROM market.coupon";
    assert_eq!(world.one(count), "0", "not before the points are booked");
    // The budget of 150 holds one such coupon, booked or not.
    assert_eq!(
        redeem(&world, 4, coupon_for(&offer, 100)).await,
        unavailable
    );
    world.finished(asked[0].movement, true).await;
    world.finished(asked[0].movement, true).await;
    assert_eq!(world.one(count), "1");
    assert_eq!(
        redeem(&world, 5, coupon_for(&offer, 100)).await,
        unavailable
    );
    assert_eq!(open_points(&world), "900");
}

// Verifies: MKT-082, MKT-083. Nobody has to repeat for held points to reach their end.
#[tokio::test(flavor = "multi_thread")]
async fn a_redemption_without_an_answer_is_asked_again_by_the_job() {
    let world = rich().await;
    let offer = coupon_offer(&world, 1, "offer.a", partner_coupon(100, 1_000, 1)).await;
    world.others.said().engine_down = true;
    let silent = Err("WLT-0010".to_owned());
    assert_eq!(redeem(&world, 2, json!({ "points": "200" })).await, silent);
    assert_eq!(redeem(&world, 3, coupon_for(&offer, 100)).await, silent);
    let held: Vec<_> = world.others.said().rewards.clone();
    let mut context = world.context();
    assert!(world.module.pay_benefits(&mut context).await.is_err());
    world.others.said().engine_down = false;
    world.others.said().rewards.clear();
    assert_eq!(world.pays().await, 2);
    let again = world.others.said().rewards.clone();
    assert!(held.iter().all(|ask| again.contains(ask)), "same movements");
    assert_eq!(world.others.said().codes.len(), 1);
    // A refusal at the second try gives the points back.
    world.others.said().engine_down = true;
    assert_eq!(redeem(&world, 4, json!({ "points": "300" })).await, silent);
    assert_eq!(open_points(&world), "400");
    {
        let mut said = world.others.said();
        said.engine_down = false;
        said.no_cover = true;
    }
    world.pays().await;
    assert_eq!(open_points(&world), "700");
    assert_eq!(world.pays().await, 0);
}

// Verifies: MKT-076.
#[tokio::test(flavor = "multi_thread")]
async fn marketing_that_fails_is_tried_again_with_a_bound_and_after_a_new_check() {
    let world = World::new().await;
    let offer = world.offer(1, "offer.a", cashback(5)).await;
    let offer = OfferId::parse(&offer).unwrap();
    let other = PartyId::parse(OTHER_PERSON).unwrap();
    {
        let mut said = world.others.said();
        said.audience = vec![person(), other];
        said.audience.sort();
        said.marketing.extend([person(), other]);
        said.market_down = true;
    }
    let mut context = world.context();
    let module = &world.module;
    module
        .announce_offer(&mut context, offer, None)
        .await
        .unwrap();
    // Consent is asked anew: one of them has taken it back.
    world.others.said().marketing.remove(&other);
    assert_eq!(module.send_marketing(&mut context).await.unwrap(), 0);
    world.others.said().market_down = false;
    assert_eq!(module.send_marketing(&mut context).await.unwrap(), 1);
    assert_eq!(world.others.said().marketed, [(person(), offer)]);
    let states = "SELECT string_agg(state || tries, ',' ORDER BY state) FROM market.marketing";
    assert_eq!(world.one(states), "dropped2,sent3");

    // Three tries and no more.
    world.seed(
        "market.marketing",
        "UPDATE market.marketing SET state = 'waiting', tries = 3",
    );
    assert_eq!(module.send_marketing(&mut context).await.unwrap(), 0);
}

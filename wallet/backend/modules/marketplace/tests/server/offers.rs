// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Offers and grants: the budget, the hold, repeats, refunds and who may change what.

use kit_contract::testing::{OTHER_PERSON, PERSON};
use kit_contract::{Code, Token};
use kit_ids::{Instant, MovementId, PartyId, SeededRandom};
use kit_money::{Currency, Money};
use marketplace::{
    Benefit, Completed, CouponTerms, Linked, OfferTerms, Profile, RewardKind, Worth,
};
use serde_json::{Value, json};

use crate::world::{NOW, World, id};

pub(crate) fn xaf(minor: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), minor)
}

pub(crate) fn xpa(points: i64) -> Money {
    Money::new(Currency::parse_points("XPA").unwrap(), points)
}

fn fixed(value: i64) -> Worth {
    Worth {
        fixed: Some(value),
        share_ppm: None,
        cap: None,
    }
}

/// An offer that gives this cashback for every merchant payment.
pub(crate) fn cashback(value: i64) -> OfferTerms {
    OfferTerms {
        level: None,
        segment: None,
        tags: Vec::new(),
        from: Instant::parse("2020-01-01T00:00:00.000Z").unwrap(),
        to: Instant::parse("2099-01-01T00:00:00.000Z").unwrap(),
        budget: xaf(10_000),
        person_count: 1_000,
        person_amount: 1_000_000,
        movement_type: Code::parse("merchant_payment").unwrap(),
        min_amount: xaf(0),
        max_amount: None,
        benefit: Benefit::Cashback(fixed(value)),
        part_allowed: false,
        hold_days: None,
    }
}

/// An offer that gives a tenth of the amount as points.
pub(crate) fn points_tenth() -> OfferTerms {
    OfferTerms {
        budget: xpa(10_000),
        benefit: Benefit::Points(Worth {
            fixed: None,
            share_ppm: Some(100_000),
            cap: None,
        }),
        ..cashback(1)
    }
}

pub(crate) fn coupon_terms(code: Option<&str>) -> OfferTerms {
    let base = cashback(1);
    let terms = CouponTerms {
        common_code: code.map(|c| Token::parse(c).unwrap()),
        uses: 100,
        per_person: 1,
        from: base.from,
        to: base.to,
        borne_by_partner: false,
    };
    OfferTerms {
        benefit: Benefit::Coupon(fixed(50), terms),
        ..base
    }
}

/// Movement `n` of a payment of this amount by the person.
pub(crate) fn movement(n: u64) -> MovementId {
    let clock = kit_ids::FixedClock::new(Instant::parse(NOW).unwrap());
    MovementId::new(&clock, &SeededRandom::new(1_000 + n))
}

pub(crate) fn completed(n: u64, amount: i64) -> Completed {
    Completed {
        movement: movement(n),
        kind: Code::parse("merchant_payment").unwrap(),
        payer: PartyId::parse(PERSON).unwrap(),
        amount: xaf(amount),
        fee: xaf(0),
        at: Instant::parse(NOW).unwrap(),
        payee: None,
    }
}

impl World {
    /// Puts an offer with these terms under this code, as two members of staff.
    pub(crate) async fn offer(&self, key: u32, code: &str, terms: OfferTerms) -> String {
        self.others.said().terms.insert(code.to_owned(), terms);
        let answer = self
            .staff_do("PutOffer", key, json!({ "termsRef": code }))
            .await
            .unwrap();
        answer["offerId"].as_str().unwrap().to_owned()
    }

    pub(crate) async fn completes(&self, done: &Completed) {
        let mut context = self.context();
        self.module
            .movement_completed(&mut context, done)
            .await
            .unwrap();
    }

    pub(crate) async fn pays(&self) -> usize {
        let mut context = self.context();
        self.module.pay_benefits(&mut context).await.unwrap()
    }

    pub(crate) async fn finished(&self, movement: MovementId, done: bool) {
        let mut context = self.context();
        self.module
            .movement_finished(&mut context, movement, done, xaf(0))
            .await
            .unwrap();
    }

    pub(crate) async fn gives_back(&self, source: u64, link: u64, amount: i64) {
        let linked = Linked {
            source: movement(source),
            link: movement(link),
            amount: xaf(amount),
        };
        let mut context = self.context();
        self.module
            .movement_linked(&mut context, &linked)
            .await
            .unwrap();
    }

    /// The hold of every pending benefit ends.
    pub(crate) fn hold_passes(&self) {
        self.seed(
            "market.benefit",
            "UPDATE market.benefit SET due_at = transaction_timestamp() - interval '1 second'",
        );
    }

    /// Pays what is due and lets `movement` confirm each of it.
    pub(crate) async fn settles(&self) {
        self.pays().await;
        let asked: Vec<MovementId> = self
            .others
            .said()
            .rewards
            .iter()
            .map(|r| r.movement)
            .collect();
        for movement in asked {
            self.finished(movement, true).await;
        }
    }

    /// `used reserved` of an offer.
    pub(crate) fn budget(&self, offer: &str) -> String {
        self.one(&format!(
            "SELECT used || ' ' || reserved FROM market.offer WHERE id = '{offer}'"
        ))
    }
}

// Verifies: MKT-071, MKT-072. Example: MKT-071/a.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "tasks of their own run at one moment"
)]
async fn the_last_money_of_a_budget_goes_to_one_of_many_payments() {
    let world = World::new().await;
    let offer = world.offer(1, "offer.last", cashback(10)).await;
    world.seed(
        "market.offer",
        &format!("UPDATE market.offer SET used = 9990 WHERE id = '{offer}'"),
    );
    for chunk in 0..4_u64 {
        let many: Vec<_> = (0..25)
            .map(|n| {
                let world = world.clone();
                tokio::spawn(async move { world.completes(&completed(chunk * 25 + n, 200)).await })
            })
            .collect();
        for one in many {
            one.await.unwrap();
        }
    }
    assert_eq!(world.budget(&offer), "9990 10");
    let states = "SELECT string_agg(state || ' ' || n, ', ' ORDER BY state) FROM (SELECT state,
        count(*) AS n FROM market.benefit GROUP BY state) AS s";
    assert_eq!(world.one(states), "pending 1, refused 99");
    // Each of the others was told at once.
    assert_eq!(world.others.said().not_granted.len(), 99);
}

// Verifies: MKT-073, MKT-075. An event that comes twice, also at the same moment.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "tasks of their own run at one moment"
)]
async fn one_grant_for_one_movement_is_paid_after_the_hold_once() {
    let world = World::new().await;
    let offer = world.offer(1, "offer.once", cashback(10)).await;
    let (first, second) = (world.clone(), world.clone());
    let both = (
        tokio::spawn(async move { first.completes(&completed(1, 200)).await }),
        tokio::spawn(async move { second.completes(&completed(1, 200)).await }),
    );
    both.0.await.unwrap();
    both.1.await.unwrap();
    assert_eq!(world.budget(&offer), "0 10");
    assert_eq!(world.pays().await, 0, "the hold has not ended");
    world.hold_passes();
    world.others.said().engine_down = true;
    let mut context = world.context();
    assert!(world.module.pay_benefits(&mut context).await.is_err());
    // No answer: the budget stays reserved, and the same movement is asked again.
    assert_eq!(world.budget(&offer), "0 10");
    world.others.said().engine_down = false;
    world.pays().await;
    world.pays().await;
    let asked = world.others.said().rewards.clone();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0], asked[1]);
    assert_eq!(asked[0].kind, RewardKind::PromotionCredit);
    assert_eq!(asked[0].money, Some(xaf(10)));
    assert_eq!(world.budget(&offer), "0 10");
    world.finished(asked[0].movement, true).await;
    world.finished(asked[0].movement, true).await;
    world.finished(asked[0].movement, false).await;
    assert_eq!(world.budget(&offer), "10 0");
    assert_eq!(world.pays().await, 0);
    let events = "SELECT count(*) FROM market.kit_outbox WHERE kind LIKE 'market.benefitGranted%'";
    assert_eq!(world.one(events), "1");
}

// Verifies: MKT-074. Example: MKT-074/a.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_given_back_frees_the_budget_in_proportion() {
    let world = World::new().await;
    let money = world.offer(1, "offer.money", cashback(10)).await;
    let points = world.offer(2, "offer.points", points_tenth()).await;
    world.completes(&completed(1, 200)).await;
    world.completes(&completed(2, 200)).await;
    assert_eq!(world.budget(&points), "0 40");
    world.gives_back(1, 901, 200).await;
    world.gives_back(1, 901, 200).await;
    world.gives_back(2, 902, 50).await;
    // 10 * 150/200 and 20 * 150/200, rounded down.
    assert_eq!(world.budget(&money), "0 7");
    assert_eq!(world.budget(&points), "0 15");
    // A refund that is told before its payment counts as well.
    world.gives_back(3, 903, 200).await;
    world.completes(&completed(3, 200)).await;
    assert_eq!(world.budget(&money), "0 7");
    world.hold_passes();
    world.settles().await;
    assert_eq!(world.budget(&money), "7 0");
    assert_eq!(world.budget(&points), "15 0");
}

// Verifies: MKT-075.
#[tokio::test(flavor = "multi_thread")]
async fn a_free_fee_repays_exactly_the_fee() {
    let world = World::new().await;
    let terms = OfferTerms {
        benefit: Benefit::FreeFee { cap: Some(30) },
        ..cashback(1)
    };
    let offer = world.offer(1, "offer.fee", terms).await;
    let mut paid = completed(1, 200);
    paid.fee = xaf(17);
    world.completes(&paid).await;
    // A fee above the cap is not repaid in part.
    let mut dear = completed(2, 200);
    dear.fee = xaf(31);
    world.completes(&dear).await;
    assert_eq!(world.budget(&offer), "0 17");
}

// Verifies: MKT-070, MKT-071. One member of staff, a changed program, and a budget lowered
// below what is promised.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_changes_only_with_two_of_the_staff_and_never_past_the_guards() {
    let world = World::new().await;
    let offer = world.offer(1, "offer.guarded", cashback(10)).await;
    world.completes(&completed(1, 200)).await;
    let one = id("stf", "0m");
    let denied = [
        format!("UPDATE market.offer SET budget = 999999 WHERE id = '{offer}'"),
        "UPDATE market.benefit SET value = 999999, original = 999999".to_owned(),
        format!("UPDATE market.points_lot SET remaining = 999999 WHERE party_id = '{PERSON}'"),
        format!(
            "INSERT INTO market.points_account (party_id, debt, cause_id)
             VALUES ('{OTHER_PERSON}', 0, gen_random_uuid())"
        ),
        "SELECT * FROM market.put_offer(true, 'x', NULL, 'a', '{}'::jsonb, 'a', 'b')".to_owned(),
    ];
    for statement in denied {
        let said = world.as_module(&statement).unwrap_err();
        assert!(said.contains("permission denied"), "{statement}: {said}");
    }
    let alone = format!(
        "SELECT * FROM market.put_campaign(false, '{offer}', NULL, 'a', '{{}}'::jsonb,
            '{one}', '{one}')"
    );
    let said = world.as_module(&alone).unwrap_err();
    assert!(said.contains("two members of staff"), "{said}");
    let low = OfferTerms {
        budget: xaf(9),
        ..cashback(9)
    };
    world
        .others
        .said()
        .terms
        .insert("offer.low".to_owned(), low);
    let request = json!({ "offerId": offer, "termsRef": "offer.low" });
    let done = world.staff_do("PutOffer", 2, request).await;
    assert_eq!(done, Err("WLT-0002".to_owned()));
    // What `configuration` has not approved is no offer.
    let request = json!({ "termsRef": "offer.unknown" });
    let done = world.staff_do("PutOffer", 3, request).await;
    assert_eq!(done, Err("WLT-0002".to_owned()));
}

fn listed(answer: &Value) -> Vec<String> {
    let offers = answer["offers"].as_array().cloned().unwrap_or_default();
    offers
        .iter()
        .map(|o| o["offerId"].as_str().unwrap().to_owned())
        .collect()
}

// Verifies: MKT-070, MKT-072, MKT-076. Audience, pause, marketing only with consent, and a
// report without persons.
#[tokio::test(flavor = "multi_thread")]
async fn offers_are_shown_marketed_and_reported_by_their_rules() {
    let world = World::new().await;
    let all = world.offer(1, "offer.all", cashback(10)).await;
    let gold = OfferTerms {
        level: Some(Code::parse("gold").unwrap()),
        ..cashback(10)
    };
    let gold = world.offer(2, "offer.gold", gold).await;
    let seen = world
        .customer_does("ListOffers", 3, json!({}))
        .await
        .unwrap();
    assert_eq!(
        listed(&seen),
        std::slice::from_ref(&all),
        "an unknown person"
    );
    world.others.said().profile = Some(Profile {
        level: Some("gold".to_owned()),
        ..Profile::default()
    });
    let seen = world
        .customer_does("ListOffers", 4, json!({}))
        .await
        .unwrap();
    assert_eq!(listed(&seen).len(), 2);

    let person = PartyId::parse(PERSON).unwrap();
    let other = PartyId::parse(OTHER_PERSON).unwrap();
    {
        let mut said = world.others.said();
        said.audience = vec![person, other];
        said.audience.sort();
        said.marketing.insert(person);
    }
    let offer = kit_ids::OfferId::parse(&all).unwrap();
    for _ in 0..2 {
        let mut context = world.context();
        world
            .module
            .announce_offer(&mut context, offer, None)
            .await
            .unwrap();
    }
    assert_eq!(world.others.said().marketed, [(person, offer)]);

    world.completes(&completed(1, 200)).await;
    let request = json!({ "offerId": all });
    let report = world.staff_do("GetOfferReport", 5, request).await.unwrap();
    assert_eq!(report["offer"]["uses"], "1");
    assert_eq!(report["offer"]["reserved"]["minorUnits"], "10");
    assert_eq!(report["reach"], "2");
    assert!(!report.to_string().contains("pty_"), "{report}");

    let request = json!({ "offerId": gold, "reasonCode": "sample.code" });
    world.staff_do("PauseOffer", 6, request).await.unwrap();
    let seen = world
        .customer_does("ListOffers", 7, json!({}))
        .await
        .unwrap();
    assert_eq!(listed(&seen), [all]);
    world.completes(&completed(2, 200)).await;
    assert_eq!(world.budget(&gold), "0 10", "a paused offer grants nothing");
}

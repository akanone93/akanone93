// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The money of offers, points, coupons and referrals over generated histories: payments,
//! refunds and refunds of those, redemptions, expiry, take backs, a pause, an end, repeats and
//! a `movement` that does not answer. After every step the books must close. The seed is in
//! the text of each failure.

use std::collections::BTreeMap;

use kit_contract::Code;
use kit_contract::testing::PERSON;
use kit_ids::{PaymentRequestId, QuoteId};
use marketplace::{Completed, OfferTerms, RewardAsk, Submission};
use serde_json::json;

use crate::offers::{cashback, movement, points_tenth, xaf, xpa};
use crate::referrals::uses;
use crate::world::{World, id};

/// Steps of one history.
const STEPS: u64 = 110;

/// What must hold in the database at every moment; each name is a broken rule.
const BOOKS: &str = "SELECT concat_ws(',',
    CASE WHEN EXISTS (SELECT 1 FROM market.offer WHERE used + reserved > budget)
        THEN 'budget passed' END,
    CASE WHEN EXISTS (SELECT 1 FROM market.offer AS o WHERE o.reserved <>
        (SELECT coalesce(sum(b.value), 0) FROM market.benefit AS b
            WHERE b.offer_id = o.id AND b.state IN ('pending', 'paying'))
        + (SELECT coalesce(sum(u.discount), 0) FROM market.coupon_use AS u
            WHERE u.offer_id = o.id AND u.state = 'reserved')) THEN 'reserved leaks' END,
    CASE WHEN EXISTS (SELECT 1 FROM market.offer AS o WHERE o.benefit = 'cashback'
        AND o.used <> (SELECT coalesce(sum(b.value), 0) FROM market.benefit AS b
            WHERE b.offer_id = o.id AND b.state = 'paid')) THEN 'used differs' END,
    CASE WHEN (SELECT coalesce(sum(earned - remaining), 0) FROM market.points_lot)
        <> (SELECT coalesce(sum(points), 0) FROM market.redemption WHERE state <> 'refused')
            + (SELECT coalesce(sum(points), 0) FROM market.points_take)
        THEN 'points in differ from points out and open' END,
    CASE WHEN EXISTS (SELECT 1 FROM market.coupon AS c WHERE c.uses_total - c.uses_left <>
        (SELECT count(*) FROM market.coupon_use AS u
            WHERE u.code_hash = c.code_hash AND u.state <> 'freed')) THEN 'uses differ' END)";

struct Dice(u64);

impl Dice {
    fn below(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most
    }
}

struct History {
    world: World,
    dice: Dice,
    seed: u64,
    /// Source, link and amount, by movement number.
    links: Vec<(u64, u64, i64)>,
    paid: Vec<Completed>,
    movements: u64,
    key: u32,
}

impl History {
    async fn new(seed: u64) -> Self {
        let world = World::new().await;
        world.payments("open");
        world.coupon_offer("0c", "save-fifty", 50, "institution", 5);
        world.others.said().rate = Some(crate::points::rate());
        let small = |budget| OfferTerms {
            budget,
            ..cashback(10)
        };
        world.offer(1, "offer.cash", small(xaf(90))).await;
        let points = OfferTerms {
            budget: xpa(900),
            ..points_tenth()
        };
        world.offer(2, "offer.points", points).await;
        let referral = OfferTerms {
            movement_type: Code::parse("referral").unwrap(),
            ..cashback(5)
        };
        world.offer(3, "offer.referral", referral).await;
        let friend = id("pty", "0x");
        for statement in [
            format!("SELECT market.make_referral_link('{friend}', '0123456789abcdef')"),
            format!("SELECT market.link_referee('0123456789abcdef', '{PERSON}')"),
        ] {
            world.as_module(&statement).unwrap();
        }
        world.seed(
            "market.referral",
            "UPDATE market.referral SET linked_at = linked_at - interval '1 day'",
        );
        Self {
            world,
            dice: Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1),
            seed,
            links: Vec::new(),
            paid: Vec::new(),
            movements: 0,
            key: 100,
        }
    }

    fn next_key(&mut self) -> u32 {
        self.key += 1;
        self.key
    }

    fn one_of<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        let most = u64::try_from(all.len()).unwrap();
        (most > 0).then(|| all[usize::try_from(self.dice.below(most)).unwrap()].clone())
    }

    async fn pay(&mut self) {
        self.movements += 1;
        let amount = 1_000 + i64::try_from(self.dice.below(20)).unwrap() * 100;
        let done = uses(&self.world, self.movements, PERSON.parse_party(), amount);
        self.world.completes(&done).await;
        self.paid.push(done);
    }

    /// A refund of a payment, of a coupon payment or of an earlier refund.
    async fn refund(&mut self) {
        let mut sources: Vec<u64> = (1..=self.movements).collect();
        sources.extend(1..=self.movements);
        sources.extend([900, 901]);
        sources.extend(self.links.iter().map(|l| l.1));
        let Some(source) = self.one_of(&sources) else {
            return;
        };
        let link = 2_000 + u64::try_from(self.links.len()).unwrap();
        let amount = 1 + i64::try_from(self.dice.below(1_500)).unwrap();
        self.world.gives_back(source, link, amount).await;
        self.world.gives_back(source, link, amount).await;
        self.links.push((source, link, amount));
    }

    async fn pay_due(&mut self) {
        self.world.others.said().engine_down = self.dice.below(4) == 0;
        let mut context = self.world.context();
        // Without an answer the job says so and asks again later.
        drop(self.world.module.pay_benefits(&mut context).await);
        self.world.others.said().engine_down = false;
    }

    async fn finish(&mut self) {
        let asked: Vec<RewardAsk> = self.world.others.said().rewards.clone();
        // Nothing is asked twice with another content.
        for ask in &asked {
            let first = asked.iter().find(|a| a.movement == ask.movement);
            assert_eq!(first, Some(ask), "seed {}", self.seed);
        }
        if let Some(ask) = self.one_of(&asked) {
            let done = self.dice.below(5) != 0;
            self.world.finished(ask.movement, done).await;
            self.world.finished(ask.movement, done).await;
        }
    }

    async fn redeem(&mut self) {
        let key = self.next_key();
        let points = 100 + self.dice.below(3) * 50;
        let request = json!({ "points": points.to_string() });
        self.world.others.said().engine_down = self.dice.below(4) == 0;
        let first = self
            .world
            .customer_does("RedeemPoints", key, request.clone())
            .await;
        self.world.others.said().engine_down = false;
        let again = self.world.customer_does("RedeemPoints", key, request).await;
        if first.is_ok() {
            assert_eq!(first, again, "seed {}", self.seed);
        }
    }

    async fn expire(&mut self) {
        self.world.seed(
            "market.points_lot",
            "UPDATE market.points_lot SET expires_at = transaction_timestamp()
             WHERE id = (SELECT min(id) FROM market.points_lot WHERE state = 'open')",
        );
        let mut context = self.world.context();
        self.world.module.expire_points(&mut context).await.unwrap();
    }

    /// A step of one of the two payments with a coupon, in whatever state it is.
    async fn coupon(&mut self) {
        let (end, number) = self.one_of(&[("0a", 900_u64), ("0b", 901)]).unwrap();
        let state = format!(
            "SELECT state FROM market.payment_request WHERE id = '{}'",
            id("req", end)
        );
        match self.world.one(&state).as_str() {
            "open" => {
                let key = self.next_key();
                let request = json!({ "requestId": id("req", end), "couponCode": "save-fifty" });
                drop(
                    self.world
                        .customer_does("PreparePayment", key, request)
                        .await,
                );
            }
            "reviewing" => {
                let paid = Submission {
                    request: PaymentRequestId::parse(&id("req", end)).unwrap(),
                    quote: QuoteId::parse(&id("qte", "0a")).unwrap(),
                    movement: movement(number),
                    payer: PERSON.parse_party(),
                    amount: xaf(450),
                };
                let mut context = self.world.context();
                drop(
                    self.world
                        .module
                        .movement_submitted(&mut context, &paid)
                        .await,
                );
            }
            _ => {
                let done = self.dice.below(3) != 0;
                self.world.finished(movement(number), done).await;
            }
        }
    }

    async fn step(&mut self, number: u64) {
        match self.dice.below(18) {
            0 | 1 => self.pay().await,
            2 => {
                if let Some(again) = self.one_of(&self.paid.clone()) {
                    self.world.completes(&again).await;
                }
            }
            3 | 12 => self.refund().await,
            4 => self.world.hold_passes(),
            5 => self.pay_due().await,
            6 | 13..=15 => self.finish().await,
            7 | 16 => self.redeem().await,
            8 => self.expire().await,
            9 | 17 => self.coupon().await,
            10 => {
                let mut context = self.world.context();
                self.world
                    .module
                    .settle_referrals(&mut context)
                    .await
                    .unwrap();
            }
            _ if number > STEPS * 2 / 3 => self.stop_an_offer(),
            _ => self.finish().await,
        }
    }

    fn stop_an_offer(&mut self) {
        let change = self
            .one_of(&["state = 'paused'", "state = 'ended'"])
            .unwrap();
        let pick = self.dice.below(3);
        self.world.seed(
            "market.offer",
            &format!(
                "UPDATE market.offer SET {change}
                 WHERE id = (SELECT id FROM market.offer ORDER BY id LIMIT 1 OFFSET {pick})"
            ),
        );
    }

    /// What is left of a value by the links of this test, the same rule counted a second way.
    fn given(&self, source: u64, depth: u32) -> i64 {
        let direct = self.links.iter().filter(|l| l.0 == source);
        direct
            .map(|&(_, link, amount)| {
                let below = if depth < 8 {
                    self.given(link, depth + 1)
                } else {
                    0
                };
                amount - below
            })
            .sum()
    }

    fn check(&self, number: u64) {
        let at = format!("seed {} step {number}", self.seed);
        assert_eq!(self.world.one(BOOKS), "", "{at}");
        let numbers: BTreeMap<String, u64> = (1..=self.movements)
            .chain([900, 901])
            .map(|n| (movement(n).to_string(), n))
            .collect();
        let rows = self.world.one(
            "SELECT b.source_movement, b.value, b.original, b.source_amount, b.state,
                b.owed_back, o.benefit
             FROM market.benefit AS b JOIN market.offer AS o ON o.id = b.offer_id",
        );
        for row in rows.lines() {
            let part: Vec<&str> = row.split('|').collect();
            let Some(&source) = numbers.get(part[0]) else {
                continue;
            };
            let read = |i: usize| part[i].parse::<i64>().unwrap();
            let (value, original, amount, owed) = (read(1), read(2), read(3), read(5));
            let given = self.given(source, 1).clamp(0, amount);
            let left = original * (amount - given) / amount;
            match (part[4], part[6]) {
                ("pending", _) | ("paid", "points") => {
                    assert!(
                        value <= left,
                        "{at}: refunded value stays: {row} left {left}"
                    );
                }
                ("paying", "cashback" | "coupon") => {
                    assert_eq!(owed, (value - left).max(0), "{at}: {row}");
                }
                _ => assert!(owed <= value, "{at}: {row}"),
            }
        }
    }
}

trait ParseParty {
    fn parse_party(&self) -> kit_ids::PartyId;
}

impl ParseParty for str {
    fn parse_party(&self) -> kit_ids::PartyId {
        kit_ids::PartyId::parse(self).unwrap()
    }
}

async fn history(seed: u64) {
    let mut history = History::new(seed).await;
    history.pay().await;
    for number in 0..STEPS {
        history.step(number).await;
        history.check(number);
    }
}

// Verifies: MKT-071, MKT-073, MKT-074, MKT-080, MKT-083, MKT-084, MKT-093, MKT-112.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "histories of their own run side by side"
)]
async fn generated_histories_keep_the_books_closed() {
    let all: Vec<_> = (1..=3).map(|seed| tokio::spawn(history(seed))).collect();
    for one in all {
        one.await.unwrap();
    }
}

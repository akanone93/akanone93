// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments that a program of a person makes with its mandate (PMT-100 to PMT-106): what the
//! person has allowed, what the program has signed, and the sum of a period when several
//! payments arrive at once.

use std::sync::atomic::Ordering;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use kit_contract::{
    Admitted, Approved, Base64, Call, Confirmation, ConfirmationMethod, Hash, Module, PersonalText,
    Principal, Strength, Token,
};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, BusinessDate, CellId, Instant, MandateId, MerchantId};
use movement::{
    Engine, Fault, Movement, MovementEndpointKind, MovementError, MovementMandateState,
    MovementMandateTerms, MovementMandateUse, MovementProgram, MovementProgramOrder, MovementProof,
    MovementQuote, MovementRhythm, MovementState, PutMandateRequest, QuoteRequest, SubmitRequest,
    op,
};

use crate::mandates::module;
use crate::pins::encode;
use crate::shops::{Bench, endpoint};
use crate::world::{CELL, Person, World, code, key, money};

const SOON: &str = "2026-03-10T09:05:00.000Z";

/// A program with its key.
struct Robot {
    pair: EcdsaKeyPair,
    random: SystemRandom,
}

impl Robot {
    #[allow(
        clippy::disallowed_methods,
        reason = "the library asks for its own source, which this signature does not use"
    )]
    fn new() -> Self {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
        Self {
            pair,
            random: SystemRandom::new(),
        }
    }

    fn public(&self) -> &[u8] {
        self.pair.public_key().as_ref()
    }

    /// The order of one payment, signed as its words say.
    fn order(&self, id: MandateId, shop: MerchantId, units: i64, nth: u32) -> MovementProgramOrder {
        self.order_until(id, shop, units, (nth, SOON))
    }

    fn order_until(
        &self,
        id: MandateId,
        shop: MerchantId,
        units: i64,
        (nth, until): (u32, &str),
    ) -> MovementProgramOrder {
        let order = key(nth);
        let amount = money(units).to_decimal_text();
        let text = format!(
            "{{\"act\":\"program_payment\",\"ref\":\"{id}\",\"rows\":[\
             {{\"key\":\"amount\",\"type\":\"amount\",\"value\":\"{amount} ETB\"}},\
             {{\"key\":\"merchant\",\"type\":\"code\",\"value\":\"{shop}\"}},\
             {{\"key\":\"order\",\"type\":\"code\",\"value\":\"{order}\"}}],\
             \"until\":\"{until}\",\"v\":\"1\"}}"
        );
        let signature = self.pair.sign(&self.random, text.as_bytes()).unwrap();
        MovementProgramOrder {
            order_id: order,
            until: Instant::parse(until).unwrap(),
            signature: Base64::parse(&encode(signature.as_ref())).unwrap(),
        }
    }
}

/// What the person allows; the amounts in the order most, sum of a day, ask above.
#[derive(Clone)]
struct Terms {
    most: i64,
    of_day: i64,
    above: Option<i64>,
    shops: Vec<MerchantId>,
}

struct Scene {
    bench: Bench,
    payer: Person,
    robot: Robot,
}

fn until(text: &str) -> Instant {
    Instant::parse(text).unwrap()
}

impl Scene {
    async fn new() -> Self {
        let bench = Bench::refunding().await;
        let payer = bench.world.person(200_000).await;
        Self {
            bench,
            payer,
            robot: Robot::new(),
        }
    }

    fn world(&self) -> &World {
        &self.bench.world
    }

    fn hash(&self, text: &str) -> String {
        let text = text.replace('\'', "''");
        let ask = format!("SELECT encode(sha256(convert_to('{text}', 'UTF8')), 'hex')");
        self.world().db.ask(&ask).trim().to_owned()
    }

    /// The content that the person reads and confirms, written apart from the engine.
    fn content(&self, id: MandateId, terms: &Terms) -> String {
        let mut shops: Vec<String> = terms.shops.iter().map(ToString::to_string).collect();
        shops.sort();
        let hash = self.hash(&shops.join("\n"));
        let print = proofs::PersonKey::new(self.robot.public()).unwrap();
        let print = proofs::Word::write(&print.thumbprint());
        let amount = |units: i64| format!("{} ETB", money(units).to_decimal_text());
        let above = terms.above.map_or_else(String::new, |above| {
            let above = amount(above);
            format!(",{{\"key\":\"amount\",\"type\":\"amount\",\"value\":\"{above}\"}}")
        });
        format!(
            "{{\"act\":\"mandate\",\"hash\":\"{hash}\",\"ref\":\"{id}\",\"rows\":[\
             {{\"key\":\"purpose\",\"type\":\"text\",\"value\":\"program\"}},\
             {{\"key\":\"to_name\",\"type\":\"name\",\"value\":\"My assistant\"}},\
             {{\"key\":\"approval_key\",\"type\":\"code\",\"value\":\"{print}\"}},\
             {{\"key\":\"most\",\"type\":\"amount\",\"value\":\"{}\"}},\
             {{\"key\":\"total\",\"type\":\"amount\",\"value\":\"{}\"}},\
             {{\"key\":\"schedule\",\"type\":\"schedule\",\"value\":\"daily;-;2026-06-30\"}},\
             {{\"key\":\"count\",\"type\":\"number\",\"value\":\"{}\"}}{above}],\
             \"until\":\"{SOON}\",\"v\":\"1\"}}",
            amount(terms.most),
            amount(terms.of_day),
            terms.shops.len()
        )
    }

    fn terms(&self, terms: &Terms) -> MovementMandateTerms {
        MovementMandateTerms {
            destination: endpoint(MovementEndpointKind::Merchant, None),
            most: money(terms.most),
            rhythm: MovementRhythm::Any,
            executions: None,
            last_day: Some(BusinessDate::parse("2026-06-30").unwrap()),
            program: Some(MovementProgram {
                name: PersonalText::new("My assistant".to_owned()),
                public_key: Base64::parse(&encode(self.robot.public())).unwrap(),
                period: MovementRhythm::Daily,
                period_most: money(terms.of_day),
                ask_above: terms.above.map(money),
                shops: terms.shops.clone(),
            }),
        }
    }

    /// Asks for the mandate of these terms with a confirmation of this content.
    async fn put(
        &self,
        (by, strength): (Module, Strength),
        id: MandateId,
        terms: MovementMandateTerms,
        text: &str,
    ) -> Result<MovementMandateState, Fault> {
        let base64 = |bytes: &[u8]| Base64::parse(&encode(bytes)).unwrap();
        let world = self.world();
        #[allow(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let evidence = Approved::proven(
            ApprovalId::new(&*world.clock, &*world.random),
            strength,
            code("mandate"),
            Hash::parse(&self.hash(text)).unwrap(),
        );
        let home = CellId::parse(CELL).unwrap();
        let principal = Principal::module(home, by, by.purposes()[0]).unwrap();
        let principal = principal.handing_on(self.payer.party, evidence);
        let call = Call::new(principal, until("2030-01-01T00:00:00.000Z"));
        let taken = Admitted::<op::PutMandate>::check(&call.with_key(key(world.next())));
        let admitted = taken.unwrap();
        let request = PutMandateRequest {
            mandate_id: id,
            party_id: self.payer.party,
            acting_for: None,
            terms,
            confirmation: Confirmation {
                method: ConfirmationMethod::Signature,
                content: base64(text.as_bytes()),
                shown: base64(b"{}"),
                challenge: base64(&[1; 32]),
                signature: None,
                key: Token::parse("key").unwrap(),
                device: Token::parse("device").unwrap(),
                pin_proof: None,
            },
            further_evidence: Vec::new(),
            second_person: None,
            replaces: None,
        };
        let engine: &Engine = &world.engine;
        let mut context = world.context();
        let answer = engine.put_mandate(&mut context, &admitted, request);
        Ok(answer.await?.mandate.state)
    }

    /// An active mandate of these terms.
    async fn allow(&self, terms: &Terms) -> MandateId {
        let world = self.world();
        let id = MandateId::new(&*world.clock, &*world.random);
        let text = self.content(id, terms);
        let by = (Module::Payments, Strength::ApprovePlus);
        let state = self.put(by, id, self.terms(terms), &text).await.unwrap();
        assert_eq!(state, MovementMandateState::Active);
        id
    }

    async fn quote(
        &self,
        by: Module,
        (id, execution): (MandateId, u32),
        order: Option<MovementProgramOrder>,
        request: QuoteRequest,
    ) -> Result<MovementQuote, Fault> {
        let request = QuoteRequest {
            mandate: Some(MovementMandateUse {
                mandate_id: id,
                execution,
                order,
            }),
            ..request
        };
        let world = self.world();
        let admitted = module::<op::Quote>(world, by, None);
        let mut context = world.context();
        let answer = world.engine.quote(&mut context, &admitted, request);
        Ok(answer.await?.quote)
    }

    /// The offer for a payment that the program has signed.
    async fn offer(
        &self,
        id: MandateId,
        shop: MerchantId,
        units: i64,
        nth: u32,
    ) -> Result<MovementQuote, Fault> {
        let order = self.robot.order(id, shop, units, 70_000 + nth);
        let request = Bench::payment(&self.payer, shop, units);
        let used = (id, nth);
        self.quote(Module::Payments, used, Some(order), request)
            .await
    }

    async fn pay(&self, id: MandateId, quote: &MovementQuote, nth: u32) -> Result<Movement, Fault> {
        let used = MovementMandateUse {
            mandate_id: id,
            execution: nth,
            order: None,
        };
        let request = SubmitRequest {
            quote_id: quote.quote_id,
            proofs: vec![MovementProof::Mandate(used)],
            confirm_duplicate: true,
            note_ref: None,
        };
        let world = self.world();
        let admitted = module::<op::Submit>(world, Module::Payments, None);
        let mut context = world.context();
        let answer = world.engine.submit(&mut context, &admitted, request);
        Ok(answer.await?.movement)
    }
}

fn not_valid<T>(answer: &Result<T, Fault>) -> bool {
    matches!(answer, Err(Fault::Refused(MovementError::MandateNotValid)))
}

// Verifies: PMT-100, PMT-101, PMT-103.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_pays_a_shop_of_its_list_and_the_payment_names_its_mandate() {
    let scene = Scene::new().await;
    let world = scene.world();
    let (shop, owner) = scene.bench.merchant().await;
    let terms = Terms {
        most: 20_000,
        of_day: 50_000,
        above: Some(15_000),
        shops: vec![shop],
    };
    let id = scene.allow(&terms).await;
    let offer = scene.offer(id, shop, 15_000, 1).await.unwrap();
    let paid = scene.pay(id, &offer, 1).await.unwrap();
    assert_eq!(paid.state, MovementState::Completed);
    assert_eq!((paid.mandate_id, paid.execution), (Some(id), Some(1)));
    assert!(world.available(owner.wallet).await > 0);
    assert_eq!(world.outside.by_program.load(Ordering::SeqCst), 1);
    // The same mandate again is the one that stands.
    let text = scene.content(id, &terms);
    let by = (Module::Payments, Strength::ApprovePlus);
    let again = scene.put(by, id, scene.terms(&terms), &text).await.unwrap();
    assert_eq!(again, MovementMandateState::Active);
    let told = "SELECT count(*) FROM movement.kit_outbox WHERE \
        kind = 'movement.mandateChanged.v1' AND data::text LIKE '%\"program\"%'";
    assert_eq!(world.db.ask(told).trim(), "1");

    // A payment of the person is none of a program, and one that the risk side refuses does
    // not pass.
    world.outside.screen.store(2, Ordering::SeqCst);
    let offer = scene.offer(id, shop, 1_000, 2).await.unwrap();
    let refused = scene.pay(id, &offer, 2).await.unwrap();
    assert_eq!(refused.state, MovementState::Refused);
}

// Verifies: PMT-100, PMT-101, PMT-102, PMT-106.
#[tokio::test(flavor = "multi_thread")]
async fn what_the_person_has_not_allowed_moves_nothing() {
    let scene = Scene::new().await;
    let world = scene.world();
    let (shop, _) = scene.bench.merchant().await;
    let (other, _) = scene.bench.merchant().await;
    let friend = world.person(0).await;
    let terms = Terms {
        most: 20_000,
        of_day: 50_000,
        above: Some(15_000),
        shops: vec![shop],
    };
    let id = scene.allow(&terms).await;
    let robot = &scene.robot;
    let pays = |shop, units| Bench::payment(&scene.payer, shop, units);
    // Another shop, above the amounts, and above what the person wants to decide.
    for (shop, units) in [(other, 1_000), (shop, 20_001), (shop, 15_001)] {
        let refused = scene.offer(id, shop, units, 9).await;
        assert!(not_valid(&refused), "{units} {refused:?}");
    }
    // What the program has not signed, or not like this.
    let signed = robot.order(id, shop, 1_000, 71_000);
    let forger = Robot::new();
    let void = [
        (None, "nothing signed"),
        (Some(robot.order(id, shop, 999, 71_000)), "another amount"),
        (Some(robot.order(id, other, 1_000, 71_000)), "another shop"),
        (Some(forger.order(id, shop, 1_000, 71_000)), "another key"),
        (
            Some(MovementProgramOrder {
                order_id: key(71_001),
                ..signed.clone()
            }),
            "another order",
        ),
        (
            Some(MovementProgramOrder {
                until: until("2026-03-10T09:06:00.000Z"),
                ..signed.clone()
            }),
            "another end",
        ),
        (
            Some(robot.order_until(id, shop, 1_000, (71_000, "2026-03-10T08:00:00.000Z"))),
            "ended",
        ),
        (
            Some(robot.order_until(id, shop, 1_000, (71_000, "2026-03-12T09:00:00.000Z"))),
            "counts too long",
        ),
    ];
    for (order, why) in void {
        let refused = scene.quote(Module::Payments, (id, 9), order, pays(shop, 1_000));
        let refused = refused.await;
        assert!(not_valid(&refused), "{why} {refused:?}");
    }
    // A person, money in another form, and another module with the same order.
    let to_friend = QuoteRequest {
        movement_type: code("p2p_transfer"),
        destination: endpoint(
            MovementEndpointKind::Wallet,
            Some(friend.wallet.to_string()),
        ),
        ..pays(shop, 1_000)
    };
    let out = QuoteRequest {
        movement_type: code("network_debit"),
        ..pays(shop, 1_000)
    };
    for request in [to_friend, out] {
        let refused = scene.quote(Module::Payments, (id, 9), Some(signed.clone()), request);
        assert!(refused.await.is_err());
    }
    let foreign = scene.quote(Module::Transfers, (id, 9), Some(signed), pays(shop, 1_000));
    assert!(not_valid(&foreign.await));
    let moved = "SELECT count(*) FROM movement.movement WHERE movement_type = 'merchant_payment'";
    assert_eq!(world.db.ask(moved).trim(), "0");
}

// Verifies: PMT-100, PMT-106.
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_of_a_program_counts_only_with_all_its_terms_and_the_stronger_approval() {
    let scene = Scene::new().await;
    let world = scene.world();
    let (shop, _) = scene.bench.merchant().await;
    let (other, _) = scene.bench.merchant().await;
    let terms = Terms {
        most: 20_000,
        of_day: 50_000,
        above: None,
        shops: vec![shop],
    };
    let new = || MandateId::new(&*world.clock, &*world.random);
    let plus = (Module::Payments, Strength::ApprovePlus);

    let id = new();
    let text = scene.content(id, &terms);
    let weak = (Module::Payments, Strength::Approve);
    let weak = scene.put(weak, id, scene.terms(&terms), &text).await;
    let needed = GeneralError::ApprovalRequired;
    assert!(
        matches!(&weak, Err(Fault::General(error)) if *error == needed),
        "{weak:?}"
    );
    // The person read another list, another sum or another largest amount.
    let changes: [fn(&mut Terms, MerchantId); 4] = [
        |terms, other| terms.shops.push(other),
        |terms, _| terms.of_day += 1,
        |terms, _| terms.most -= 1,
        |terms, _| terms.above = Some(20_000),
    ];
    for (nth, change) in changes.iter().enumerate() {
        let mut more = terms.clone();
        change(&mut more, other);
        let refused = scene.put(plus, id, scene.terms(&more), &text).await;
        let invalid = MovementError::ApprovalInvalid;
        assert!(
            matches!(&refused, Err(Fault::Refused(error)) if *error == invalid),
            "{nth} {refused:?}"
        );
    }
    // Terms that no program may have.
    let wrong: [fn(&mut MovementMandateTerms, MerchantId); 9] = [
        |terms, _| terms.last_day = None,
        |terms, _| terms.rhythm = MovementRhythm::Daily,
        |terms, _| terms.executions = Some(3),
        |terms, shop| {
            let shop = Some(shop.to_string());
            terms.destination = endpoint(MovementEndpointKind::Merchant, shop);
        },
        |terms, _| terms.program.as_mut().unwrap().shops.clear(),
        |terms, shop| terms.program.as_mut().unwrap().shops = vec![shop; 2],
        |terms, _| terms.program.as_mut().unwrap().period = MovementRhythm::Yearly,
        |terms, _| terms.program.as_mut().unwrap().period_most = money(19_999),
        |terms, _| {
            let key = Base64::parse(&encode(&[4; 65])).unwrap();
            terms.program.as_mut().unwrap().public_key = key;
        },
    ];
    for (nth, change) in wrong.iter().enumerate() {
        let mut more = scene.terms(&terms);
        change(&mut more, shop);
        let refused = scene.put(plus, id, more, &text).await;
        assert!(
            matches!(refused, Err(Fault::General(_))),
            "{nth} {refused:?}"
        );
    }
    let by = (Module::Transfers, Strength::ApprovePlus);
    assert!(scene.put(by, id, scene.terms(&terms), &text).await.is_err());
    let stored = "SELECT (SELECT count(*) FROM movement.mandate), \
        (SELECT count(*) FROM movement.mandate_program)";
    assert_eq!(world.db.ask(stored).trim(), "0|0");
}

// Verifies: PMT-102.
#[tokio::test(flavor = "multi_thread")]
async fn the_sum_of_a_period_and_each_order_hold_when_payments_arrive_at_once() {
    let scene = Scene::new().await;
    let world = scene.world();
    let (shop, _) = scene.bench.merchant().await;
    let terms = Terms {
        most: 10_010,
        of_day: 25_000,
        above: None,
        shops: vec![shop],
    };
    let id = scene.allow(&terms).await;
    let mut offers = Vec::new();
    for nth in 1..=5 {
        let units = 10_000 + i64::from(nth);
        offers.push(scene.offer(id, shop, units, nth).await.unwrap());
    }
    let pay = |nth: usize| scene.pay(id, &offers[nth], u32::try_from(nth + 1).unwrap());
    let all: [Result<Movement, Fault>; 5] =
        tokio::join!(pay(0), pay(1), pay(2), pay(3), pay(4)).into();
    let completed = |one: &&Result<Movement, Fault>| matches!(one, Ok(paid) if paid.state == MovementState::Completed);
    assert_eq!(all.iter().filter(completed).count(), 2, "{all:?}");
    let sum = "SELECT coalesce(sum(total), 0) <= 25000 FROM movement.movement \
        WHERE movement_type = 'merchant_payment' AND state = 'completed'";
    assert_eq!(world.db.ask(sum).trim(), "t");

    // One order of the program, two offers, two attempts at once: money moves once.
    let order = || scene.robot.order(id, shop, 1_000, 72_000);
    let mut twice = Vec::new();
    for nth in [11, 12] {
        let request = Bench::payment(&scene.payer, shop, 1_000);
        let offer = scene.quote(Module::Payments, (id, nth), Some(order()), request);
        twice.push(offer.await.unwrap());
    }
    let (one, two) = tokio::join!(scene.pay(id, &twice[0], 11), scene.pay(id, &twice[1], 12));
    let both = [one, two];
    assert_eq!(both.iter().filter(completed).count(), 1, "{both:?}");

    // A day later the sum is free again.
    world.clock.set(until("2026-03-11T09:00:01.000Z"));
    world.turn_day("2026-03-11").await;
    let order = robot_order(&scene, id, shop);
    let request = Bench::payment(&scene.payer, shop, 9_000);
    let offer = scene.quote(Module::Payments, (id, 20), Some(order), request);
    let offer = offer.await.unwrap();
    let paid = scene.pay(id, &offer, 20).await.unwrap();
    assert_eq!(paid.state, MovementState::Completed);
}

/// An order for the next day.
fn robot_order(scene: &Scene, id: MandateId, shop: MerchantId) -> MovementProgramOrder {
    let end = "2026-03-11T09:05:00.000Z";
    scene.robot.order_until(id, shop, 9_000, (73_000, end))
}

// Verifies: PMT-102, PMT-104.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_mandate_pays_nothing_and_the_database_counts_every_payment() {
    let scene = Scene::new().await;
    let world = scene.world();
    let (shop, _) = scene.bench.merchant().await;
    let terms = Terms {
        most: 10_000,
        of_day: 25_000,
        above: None,
        shops: vec![shop],
    };
    let id = scene.allow(&terms).await;
    let offer = scene.offer(id, shop, 1_000, 1).await.unwrap();
    let admitted = module::<op::EndMandate>(world, Module::Payments, None);
    let request = movement::EndMandateRequest { mandate_id: id };
    let mut context = world.context();
    let ended = world.engine.end_mandate(&mut context, &admitted, request);
    assert_eq!(
        ended.await.unwrap().mandate.state,
        MovementMandateState::Ended
    );
    assert!(not_valid(&scene.offer(id, shop, 1_000, 2).await));
    let late = scene.pay(id, &offer, 1).await;
    let stopped = match &late {
        Ok(paid) => paid.state == MovementState::Refused,
        Err(_) => not_valid(&late),
    };
    assert!(stopped, "{late:?}");

    // Nobody but the functions of the module writes what a program may do.
    let as_engine = |sql: &str| world.db.psql("engine", &["SET ROLE movement_write", sql]);
    for sql in [
        "UPDATE movement.mandate_program SET period_most = 1000000",
        "DELETE FROM movement.mandate_program",
        "DELETE FROM movement.program_order",
        "INSERT INTO movement.mandate_program SELECT * FROM movement.mandate_program",
    ] {
        let refused = as_engine(sql).unwrap_err();
        assert!(refused.contains("permission denied"), "{sql}: {refused}");
    }
}

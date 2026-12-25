// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Referrals: one link for each person, a reward only after the first real use, both or
//! neither, and never for persons who are tied.

use kit_contract::testing::{OTHER_PERSON, PERSON};
use kit_contract::{Code, Token};
use kit_ids::{Instant, PartyId};
use marketplace::{Completed, Linked, OfferTerms, Tie};
use serde_json::json;

use crate::offers::{cashback, completed, movement, xaf};
use crate::world::{World, id};

/// The referred person.
fn friend(end: &str) -> PartyId {
    PartyId::parse(&id("pty", end)).unwrap()
}

/// An offer that says what a referral gives.
fn reward(value: i64) -> OfferTerms {
    OfferTerms {
        movement_type: Code::parse("referral").unwrap(),
        ..cashback(value)
    }
}

async fn linked(world: &World, referee: PartyId) -> Token {
    let answer = world
        .customer_does("CreateReferral", 50, json!({}))
        .await
        .unwrap();
    let code = Token::parse(answer["linkCode"].as_str().unwrap()).unwrap();
    let mut context = world.context();
    world
        .module
        .registered_through(&mut context, referee, &code)
        .await
        .unwrap();
    code
}

/// The first use of the referee: a payment to somebody, now.
pub(crate) fn uses(world: &World, n: u64, referee: PartyId, amount: i64) -> Completed {
    let now = world.one(
        "SELECT to_char(transaction_timestamp() AT TIME ZONE 'UTC',
            'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')",
    );
    Completed {
        at: Instant::parse(&now).unwrap(),
        payer: referee,
        payee: Some(friend("0y")),
        ..completed(n, amount)
    }
}

async fn settle(world: &World) -> usize {
    let mut context = world.context();
    world.module.settle_referrals(&mut context).await.unwrap()
}

const STATE: &str = "SELECT string_agg(state || coalesce(':' || reason, ''), ',' ORDER BY state)
    FROM market.referral";
const BUDGET: &str = "SELECT used || ' ' || reserved FROM market.offer";

// Verifies: MKT-110.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_person_is_linked_once_and_to_the_first_link() {
    let world = World::new().await;
    let code = linked(&world, friend("0x")).await;
    let again = world
        .customer_does("CreateReferral", 51, json!({}))
        .await
        .unwrap();
    assert_eq!(again["linkCode"], code.as_str(), "one personal link");
    let mut context = world.context();
    let module = &world.module;
    // A repeat, an own link, an unknown link, a customer from before and an unknown one.
    module
        .registered_through(&mut context, friend("0x"), &code)
        .await
        .unwrap();
    let own = PartyId::parse(PERSON).unwrap();
    let odd = Token::parse("ffffffffffffffff").unwrap();
    for (who, link) in [(own, &code), (friend("0z"), &odd)] {
        let done = module.registered_through(&mut context, who, link).await;
        assert!(done.is_err());
    }
    for known in [Some(false), None] {
        world.others.said().newcomer = known;
        let done = module
            .registered_through(&mut context, friend("0z"), &code)
            .await;
        assert!(done.is_err());
    }
    assert_eq!(world.one("SELECT count(*) FROM market.referral"), "1");
}

// Verifies: MKT-112, MKT-113.
#[tokio::test(flavor = "multi_thread")]
async fn both_sides_are_paid_once_and_only_after_a_real_use() {
    let world = World::new().await;
    world.offer(1, "offer.referral", reward(30)).await;
    let referee = friend("0x");
    linked(&world, referee).await;
    let me = PartyId::parse(PERSON).unwrap();
    // Too little, to the referrer, to oneself, to nobody: none of these is a real use.
    let small = uses(&world, 1, referee, 99);
    let back = Completed {
        payee: Some(me),
        ..uses(&world, 2, referee, 500)
    };
    let own = Completed {
        payee: Some(referee),
        ..uses(&world, 3, referee, 500)
    };
    let nobody = Completed {
        payee: None,
        ..uses(&world, 4, referee, 500)
    };
    for done in [small, back, own, nobody] {
        world.completes(&done).await;
    }
    assert_eq!(settle(&world).await, 0);
    assert_eq!(world.one(STATE), "linked");
    let used = uses(&world, 5, referee, 500);
    world.completes(&used).await;
    world.completes(&used).await;
    // What `parties` cannot tell is not rewarded.
    world.others.said().ties = None;
    settle(&world).await;
    assert_eq!(world.one("SELECT count(*) FROM market.benefit"), "0");
    world.others.said().ties = Some(Vec::new());
    settle(&world).await;
    settle(&world).await;
    assert_eq!(world.one(BUDGET), "0 60");
    assert_eq!(world.one(STATE), "qualified", "not before both are paid");
    world.hold_passes();
    world.settles().await;
    assert_eq!(settle(&world).await, 1);
    assert_eq!(settle(&world).await, 0);
    assert_eq!(world.one(STATE), "rewarded");
    assert_eq!(world.one(BUDGET), "60 0");
    let events = "SELECT count(*) FROM market.kit_outbox
        WHERE kind LIKE 'market.referralCompleted%'";
    assert_eq!(world.one(events), "1");
}

// Verifies: MKT-114. Example: MKT-114/a.
#[tokio::test(flavor = "multi_thread")]
async fn tied_persons_get_no_reward_and_the_reason_is_recorded() {
    let world = World::new().await;
    world.offer(1, "offer.referral", reward(30)).await;
    linked(&world, friend("0x")).await;
    world.others.said().ties = Some(vec![Tie::Device]);
    world.completes(&uses(&world, 1, friend("0x"), 500)).await;
    settle(&world).await;
    assert_eq!(world.one(STATE), "refused:referral.device");
    assert_eq!(world.one("SELECT count(*) FROM market.benefit"), "0");
    let events = "SELECT count(*) FROM market.kit_outbox
        WHERE kind LIKE 'market.referralRefused%'";
    assert_eq!(world.one(events), "1");
}

// Verifies: MKT-112.
#[tokio::test(flavor = "multi_thread")]
async fn the_limit_of_a_referrer_and_the_budget_hold_and_a_refund_takes_both_back() {
    let world = World::new().await;
    // Room for one pair only.
    let terms = OfferTerms {
        budget: xaf(90),
        ..reward(30)
    };
    world.offer(1, "offer.referral", terms).await;
    for (n, end) in [(1, "0x"), (2, "0w")] {
        linked(&world, friend(end)).await;
        world.completes(&uses(&world, n, friend(end), 500)).await;
    }
    settle(&world).await;
    assert_eq!(world.one(BUDGET), "0 60", "one pair, never a half");
    assert_eq!(world.one("SELECT count(*) FROM market.benefit"), "2");
    // The first use is given back before the hold ends: both rewards go.
    let paid = world.one("SELECT movement_id FROM market.referral WHERE granted_at IS NOT NULL");
    let source = [1, 2]
        .into_iter()
        .find(|n| movement(*n).to_string() == paid)
        .unwrap();
    let mut context = world.context();
    let back = Linked {
        source: movement(source),
        link: movement(9),
        amount: xaf(500),
    };
    world
        .module
        .movement_linked(&mut context, &back)
        .await
        .unwrap();
    assert_eq!(world.one(BUDGET), "0 0");
    settle(&world).await;
    assert!(world.one(STATE).contains("refused:referral.reversed"));

    // The year of a referrer is full.
    world.seed(
        "market.referral",
        "UPDATE market.referral SET state = 'rewarded', reason = NULL
         WHERE granted_at IS NOT NULL",
    );
    world.seed(
        "market.referral",
        &format!(
            "INSERT INTO market.referral (referrer_id, referee_id, state, movement_id, amount,
                currency, reward_referrer, reward_referee, granted_at, cause_id)
             SELECT '{PERSON}', 'pty_01jv000000e00800000000a0' || n, 'rewarded',
                'mov_01jv000000e00800000000a0' || n, 500, 'XAF', 'a' || n, 'b' || n,
                transaction_timestamp(), gen_random_uuid()
             FROM generate_series(10, 19) AS n"
        ),
    );
    // A third friend uses the wallet.
    world.seed("market.offer", "UPDATE market.offer SET budget = 1000");
    linked(&world, friend("0v")).await;
    world.completes(&uses(&world, 3, friend("0v"), 500)).await;
    settle(&world).await;
    assert!(
        world.one(STATE).contains("refused:referral.limit"),
        "{}",
        world.one(STATE)
    );
}

// Verifies: MKT-112, MKT-114. A changed module cannot write a reward past the rules.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_writes_no_referral_and_no_reward_by_hand() {
    let world = World::new().await;
    linked(&world, friend("0x")).await;
    let writes = [
        "UPDATE market.referral SET state = 'qualified'".to_owned(),
        format!(
            "INSERT INTO market.referral (referrer_id, referee_id)
             VALUES ('{PERSON}', '{OTHER_PERSON}')"
        ),
        "INSERT INTO market.referral_link (party_id, code)
         VALUES ('pty_01jv000000e00800000000000q', repeat('a', 16))"
            .to_owned(),
    ];
    for statement in writes {
        let refused = world.as_module(&statement).unwrap_err();
        assert!(refused.contains("42501"), "{refused}");
    }
    // Rewarding what has not been used does nothing.
    let said = world.as_module(&format!(
        "SELECT market.reward_referral(id::text, '{}', '{}', 10) FROM market.referral",
        movement(7),
        movement(8)
    ));
    assert!(said.unwrap().contains("DONE"));
}

// Verifies: MKT-114.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_refused_for_a_tie_refers_nobody() {
    let world = World::new().await;
    world.seed(
        "market.referral_link",
        &format!(
            "INSERT INTO market.referral_link (party_id, code, cause_id)
             VALUES ('{OTHER_PERSON}', repeat('a', 16), gen_random_uuid())"
        ),
    );
    world.seed(
        "market.referral",
        &format!(
            "INSERT INTO market.referral (referrer_id, referee_id, state, reason, movement_id,
                 cause_id)
             VALUES ('{OTHER_PERSON}', '{PERSON}', 'refused', 'referral.phone',
                 'mov_01jv000000e00800000000000a', gen_random_uuid())"
        ),
    );
    let done = world.customer_does("CreateReferral", 1, json!({})).await;
    assert_eq!(done, Err("WLT-2224".to_owned()));
}

// Verifies: MKT-112. The window passes.
#[tokio::test(flavor = "multi_thread")]
async fn a_referral_lapses_after_its_window() {
    let world = World::new().await;
    linked(&world, friend("0x")).await;
    world.seed(
        "market.referral",
        "UPDATE market.referral SET linked_at = linked_at - interval '31 days'",
    );
    world.completes(&uses(&world, 1, friend("0x"), 500)).await;
    settle(&world).await;
    assert_eq!(world.one(STATE), "lapsed");
}

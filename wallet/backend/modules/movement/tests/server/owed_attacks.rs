// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
//! Attacks, stops, repeats and random runs against what cannot be refused.

use kit_contract::Module;
use kit_errors::GeneralError;
use movement::{Fault, MovementError, MovementProof, MovementQuote, SubmitRequest, op};
use proptest::prelude::*;

use crate::owed::{
    asked, at, carded, cleared, drawn as quoted, merchant_with, own, proof, rule, shop, sound,
    stands, started, stated,
};
use crate::random::{drawn, runtime};
use crate::reversal::by_hand;
use crate::shops::uuid_of;
use crate::world::{World, key};

fn with(quote: &MovementQuote, proof: MovementProof) -> SubmitRequest {
    SubmitRequest {
        quote_id: quote.quote_id,
        proofs: vec![proof],
        confirm_duplicate: false,
        note_ref: None,
    }
}

async fn submit(
    world: &World,
    by: Module,
    request: SubmitRequest,
    number: u32,
) -> Result<movement::Movement, Fault> {
    let admitted = crate::mandates::module_with::<op::Submit>(by, key(number));
    let context = &mut world.context();
    let done = world.engine.submit(context, &admitted, request).await?;
    Ok(done.movement)
}

fn missing(answer: &Result<movement::Movement, Fault>) {
    assert!(
        matches!(answer, Err(Fault::Refused(MovementError::EvidenceMissing))),
        "{answer:?}"
    );
}

// Verifies: MOV-103, MOV-110 (S).
#[tokio::test]
async fn no_module_books_a_clearing_on_its_own_word() {
    let bench = carded().await;
    let world = &bench.world;
    let alice = world.person(10_000).await;
    let clearing = |units| {
        let ends = (at(alice.wallet), own("1110"));
        asked("card_payment", ends, units, None)
    };
    let cards = Module::Cards;
    // Another module, other accounts, and a second person or a part that nobody asked for.
    for by in [Module::Settlement, Module::Payments, Module::Trust] {
        assert!(quoted(world, by, clearing(100)).await.is_err());
    }
    for to in ["1320", "1330", "1000"] {
        let ends = (at(alice.wallet), own(to));
        let request = asked("card_payment", ends, 100, None);
        assert!(quoted(world, cards, request).await.is_err(), "{to}");
    }
    let ends = (own("1320"), at(alice.wallet));
    let invented = asked("debt_recovery", ends, 100, None);
    assert!(quoted(world, cards, invented).await.is_err());

    // Without the statement, with that of another amount or type, or with a rule.
    let quote = quoted(world, cards, clearing(4_000)).await.unwrap();
    let wrong = [
        rule("card_payment"),
        stated("a1", "card_payment", 3_999),
        stated("a1", "chargeback", 4_000),
        MovementProof::Statement(kit_contract::Base64::parse("AAAA").unwrap()),
    ];
    for proof in wrong {
        let number = world.next();
        missing(&submit(world, cards, with(&quote, proof), number).await);
    }
    let good = || stated("a1", "card_payment", 4_000);
    // The quote belongs to the module that asked for it.
    let other = submit(world, Module::Settlement, with(&quote, good()), 700).await;
    assert!(other.is_err());
    let first = submit(world, cards, with(&quote, good()), 701).await;
    let first = first.unwrap();
    // A repeat answers the same; the same key for another quote does not.
    let again = submit(world, cards, with(&quote, good()), 701).await;
    assert_eq!(again.unwrap(), first);
    let second = quoted(world, cards, clearing(4_000)).await.unwrap();
    let reused = submit(world, cards, with(&second, good()), 701).await;
    assert!(matches!(
        reused,
        Err(Fault::General(GeneralError::KeyReused))
    ));
    // One statement carries one movement, whatever its letters.
    let twice = submit(world, cards, with(&second, good()), 702).await;
    assert!(matches!(
        twice,
        Err(Fault::Refused(MovementError::ApprovalInvalid))
    ));
    let twice = with(&second, stated("A1", "card_payment", 4_000));
    assert!(submit(world, cards, twice, 703).await.is_err());
    // A used quote carries nothing more.
    let used = with(&quote, stated("a2", "card_payment", 4_000));
    assert!(submit(world, cards, used, 704).await.is_err());
    assert_eq!(world.available(alice.wallet).await, 6_000);
    sound(world);
}

// Verifies: MOV-103 (S).
#[tokio::test]
async fn held_money_and_the_money_of_others_is_never_taken() {
    let bench = carded().await;
    let world = &bench.world;
    let (alice, bob) = (world.person(10_000).await, world.person(500).await);
    // A dispute of a payment that is not of this wallet, and a chargeback of another shop.
    let paid = cleared(world, &alice, 2_000).await.unwrap().movement_id;
    let ends = || (own("1330"), at(bob.wallet));
    let stolen = asked("dispute_credit", ends(), 2_000, Some(paid));
    assert!(started(world, Module::Cards, stolen).await.is_err());
    let (_, _, _, sold) = merchant_with(&bench, (0, 0, 1_000)).await;
    let (other, ..) = merchant_with(&bench, (9_000, 0, 1_000)).await;
    let wrong = asked("chargeback", (shop(other), own("1110")), 100, Some(sold));
    assert!(started(world, Module::Cards, wrong).await.is_err());
    // Held money stays: all that is free is taken, the rest is owed.
    crate::cancel::waiting(world, &alice, 5_000).await;
    let free = world.available(alice.wallet).await;
    cleared(world, &alice, 8_000).await.unwrap();
    assert_eq!(world.available(alice.wallet).await, 0);
    let owed = stands(world, "1320", &alice.party.to_string());
    assert_eq!(owed, 8_000 - free);
}

// Verifies: MOV-103, MOV-104 (S).
#[tokio::test]
async fn the_database_refuses_what_the_engine_would_never_do() {
    let bench = carded().await;
    let world = &bench.world;
    let alice = world.person(5_000).await;
    let paid = cleared(world, &alice, 1_000).await.unwrap().movement_id;
    let ends = || (at(alice.wallet), own("1110"));
    let request = asked("card_payment", ends(), 2_000, None);
    let quote = quoted(world, Module::Cards, request).await.unwrap();
    let quote = uuid_of_quote(&quote);
    let new = uuid_of(cleared(world, &alice, 1).await.unwrap().movement_id);
    let put = |class: &str, rest: &str| {
        let reference = kit_ids::MovementReference::new(&*world.random);
        format!(
            "SELECT movement.put_owed(gen_random_uuid(), '{reference}', '{quote}', 'cards', \
             gen_random_uuid(), '{class}', {rest}, 0, 1)"
        )
    };
    let lies = [
        // Stored without a booking, with a debt although there is money, on a rule.
        put("card", "NULL, NULL, NULL, 'processor', 'z1', 'x', 0"),
        put("card", "NULL, NULL, NULL, 'processor', 'z2', 'x', 2000"),
        put("card", "NULL, NULL, NULL, 'processor', 'z3', 'x', 2001"),
        put("rule", "'card_payment', 1, '', NULL, NULL, 'x', 0"),
        put("card", "NULL, NULL, NULL, NULL, NULL, 'x', 0"),
        "UPDATE movement.owed_basis SET shortfall = 9".to_owned(),
        "DELETE FROM movement.owed".to_owned(),
        format!(
            "INSERT INTO movement.owed (quote_id, module, owner_ref) VALUES ('{new}', 'cards', 'x')"
        ),
    ];
    for lie in &lies {
        refused(&by_hand(world, true, &[lie]), lie);
    }
    // The table of who starts what is that of the database too.
    for (by, kind, from, to) in [
        ("settlement", "card_payment", "NULL", "'1110'"),
        ("cards", "debt_recovery", "'1330'", "'1320'"),
        ("cards", "p2p_transfer", "NULL", "'1110'"),
    ] {
        let call = format!(
            "SELECT movement.put_owed_quote(gen_random_uuid(), '{kind}', '{by}', '{0}', '{1}', \
             gen_random_uuid(), '{0}', {from}, {to}, '{0}', NULL, NULL, 'ETB', 1, 1, 2)",
            alice.party,
            uuid_of(paid)
        );
        refused(&by_hand(world, true, &[&call]), &call);
    }
    assert_eq!(stands(world, "1320", &alice.party.to_string()), 0);
    sound(world);
}

/// Refused by a rule or for want of a right, not for a mistake of the test.
fn refused(answer: &Result<String, String>, what: &str) {
    let said = answer.as_ref().expect_err(what);
    let wrong = ["syntax", "does not exist", "operator"];
    assert!(
        !wrong.iter().any(|word| said.contains(word)),
        "{what}: {said}"
    );
}

fn uuid_of_quote(quote: &MovementQuote) -> String {
    let number = u128::from_be_bytes(quote.quote_id.to_bytes());
    format!("{number:032x}")
}

// Verifies: MOV-015, MOV-103 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_leaves_nothing_and_a_repeat_books_once() {
    let bench = carded().await;
    let world = &bench.world;
    let alice = world.person(0).await;
    let owner = alice.party.to_string();
    let mut stops = 0;
    for nth in 1.. {
        let ends = (at(alice.wallet), own("1110"));
        let request = asked("card_payment", ends, 100, None);
        let quote = quoted(world, Module::Cards, request).await.unwrap();
        let proof = || stated(&format!("s{nth}"), "card_payment", 100);
        let before = stands(world, "1320", &owner);
        world.engine.stop_at(nth);
        let first = submit(world, Module::Cards, with(&quote, proof()), 800 + nth).await;
        world.engine.stop_at(0);
        let stopped = matches!(first, Err(Fault::Stopped));
        if stopped {
            assert_eq!(stands(world, "1320", &owner), before, "{nth}");
        }
        sound(world);
        let again = submit(world, Module::Cards, with(&quote, proof()), 800 + nth).await;
        again.unwrap();
        assert_eq!(stands(world, "1320", &owner), before + 100, "{nth}");
        if !stopped {
            break;
        }
        stops = nth;
    }
    assert!(stops >= 4, "{stops}");
    sound(world);
}

/// One step of a random run: a clearing, money that comes in, or a recovery.
#[derive(Clone, Debug)]
enum Deed {
    Clear(i64),
    Fund(i64),
    Recover(i64),
}

fn deeds() -> impl Strategy<Value = Vec<Deed>> {
    let one = prop_oneof![
        (1..3_000_i64).prop_map(Deed::Clear),
        (1..3_000_i64).prop_map(Deed::Fund),
        (1..4_000_i64).prop_map(Deed::Recover),
    ];
    prop::collection::vec(one, 1..9)
}

// Verifies: MOV-103, MOV-104 (P).
#[test]
fn whatever_happens_a_wallet_and_its_debt_agree_with_the_model() {
    let runtime = runtime();
    let bench = runtime.block_on(carded());
    let world = &bench.world;
    drawn(12, &deeds(), |deeds| {
        runtime.block_on(async {
            let alice = world.person(0).await;
            let owner = alice.party.to_string();
            let (mut has, mut owes) = (0_i64, 0_i64);
            for deed in deeds {
                match deed {
                    Deed::Clear(units) => {
                        cleared(world, &alice, units).await.unwrap();
                        let taken = units.min(has);
                        has -= taken;
                        owes += units - taken;
                    }
                    Deed::Fund(units) => {
                        world.fund(alice.wallet, units).await;
                        has += units;
                    }
                    Deed::Recover(units) => {
                        let ends = (at(alice.wallet), own("1320"));
                        let request = asked("debt_recovery", ends, units, None);
                        let part = units.min(has).min(owes);
                        let done = started(world, Module::Cards, request).await;
                        assert_eq!(done.is_ok(), part > 0, "{done:?}");
                        has -= part;
                        owes -= part;
                    }
                }
                assert_eq!(world.available(alice.wallet).await, has);
                assert_eq!(stands(world, "1320", &owner), owes);
            }
        });
    });
    sound(world);
}

// Verifies: STL-014 (P).
#[test]
fn any_chargebacks_take_the_accounts_of_a_merchant_in_their_order() {
    let runtime = runtime();
    let bench = runtime.block_on(carded());
    let world = &bench.world;
    let sizes = (
        (0..5_000_i64, 0..5_000_i64, 0..5_000_i64),
        prop::collection::vec(1..8_000_i64, 1..5),
    );
    drawn(8, &sizes, |((unsettled, reserve, wallet), parts)| {
        runtime.block_on(async {
            let has = (unsettled, reserve, wallet);
            let (id, shopkeeper, _, paid) = merchant_with(&bench, has).await;
            let name = id.to_string();
            let mut model = [unsettled, reserve, wallet];
            let mut owes = 0;
            for part in parts {
                let ends = (shop(id), own("1110"));
                let request = asked("chargeback", ends, part, Some(paid));
                started(world, Module::Cards, request).await.unwrap();
                let mut left = part;
                for account in &mut model {
                    let taken = left.min(*account);
                    *account -= taken;
                    left -= taken;
                }
                owes += left;
                let now = [
                    stands(world, "2210", &name),
                    stands(world, "2220", &name),
                    world.available(shopkeeper.wallet).await,
                ];
                assert_eq!((now, stands(world, "1320", &name)), (model, owes));
            }
        });
    });
    sound(world);
}

// Verifies: MOV-103, MOV-104 (I).
#[tokio::test(flavor = "multi_thread")]
async fn money_that_moves_meanwhile_is_neither_missed_nor_taken_twice() {
    let bench = carded().await;
    let world = &bench.world;
    let alice = world.person(3_000).await;
    let owner = alice.party.to_string();
    let ends = || (at(alice.wallet), own("1110"));
    let one = async |nth: u32| {
        let request = asked("card_payment", ends(), 1_000, None);
        let quote = quoted(world, Module::Cards, request).await.unwrap();
        let proof = proof(world, "card_payment", 1_000);
        for _ in 0..20 {
            let done = submit(world, Module::Cards, with(&quote, proof.clone()), nth).await;
            match done {
                Ok(_) => return,
                Err(
                    Fault::General(GeneralError::ChangedMeanwhile)
                    | Fault::Wallet(_)
                    | Fault::Booking(_)
                    | Fault::Database(_),
                ) => {}
                Err(other) => panic!("{other:?}"),
            }
        }
        panic!("never booked");
    };
    let fund = async || {
        for _ in 0..4 {
            world.fund(alice.wallet, 700).await;
        }
    };
    tokio::join!(
        one(901),
        one(902),
        one(903),
        one(904),
        one(905),
        one(906),
        fund()
    );
    let (has, owes) = (
        world.available(alice.wallet).await,
        stands(world, "1320", &owner),
    );
    // 3,000 and 2,800 came, 6,000 went; what is there now came after the last clearing.
    assert_eq!(has - owes, 5_800 - 6_000);
    sound(world);
}

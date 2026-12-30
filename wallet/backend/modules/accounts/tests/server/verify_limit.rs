// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How often one network address may check documents (ACC-044, W-0027 no. 5).

use accounts::*;
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Hash, Token};

use crate::world::*;

/// One check of a token that does not exist, from this address or from none.
async fn check(world: &World, address: Option<char>) -> Result<AccountVerdict, String> {
    let ask = Ask::new(op::VerifyDocument::OPERATION, Caller::Public);
    let mut call = ask.and_then(|ask| ask.call()).unwrap();
    if let Some(address) = address {
        let hash = Hash::parse(&address.to_string().repeat(64)).unwrap();
        call = call.with_network(hash);
    }
    let admitted = Admitted::<op::VerifyDocument>::check(&call).unwrap();
    let request = VerifyDocumentRequest {
        token: Some(Token::parse(&"A".repeat(43)).unwrap()),
        short_code: None,
    };
    let mut context = world.context();
    let done = world
        .module
        .verify_document(&mut context, &admitted, request)
        .await;
    done.map(|answer| answer.verdict).map_err(refusal)
}

async fn admitted_of(world: &World, address: Option<char>, asked: usize) -> usize {
    let mut admitted = 0;
    for _ in 0..asked {
        match check(world, address).await {
            Ok(verdict) => {
                assert_eq!(verdict, AccountVerdict::Unknown);
                admitted += 1;
            }
            Err(code) => assert_eq!(code, "WLT-0009"),
        }
    }
    admitted
}

/// Moves every check that was counted into the past.
fn passes(world: &World, seconds: u32) {
    let _ = world.db.ask(&format!(
        "ALTER TABLE accounts.verify_address DISABLE TRIGGER USER; \
         UPDATE accounts.verify_address SET \
             times = ARRAY(SELECT t - interval '{seconds} s' FROM unnest(times) AS u (t)), \
             latest = latest - interval '{seconds} s'; \
         ALTER TABLE accounts.verify_address ENABLE TRIGGER USER"
    ));
}

// Verifies: ACC-044 (S).
// Example: ACC-044/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn one_address_is_refused_above_its_limit_and_no_other() {
    let world = World::new().await;
    world.fakes.state().verify_rate = 30;
    assert_eq!(admitted_of(&world, Some('a'), 30).await, 30);
    assert_eq!(check(&world, Some('a')).await.unwrap_err(), "WLT-0009");
    // Another address still checks, and so do those without one, who share a count.
    assert!(check(&world, Some('b')).await.is_ok());
    assert_eq!(admitted_of(&world, None, 31).await, 30);
    assert!(check(&world, Some('b')).await.is_ok());
    // No address and no hash of the edge is stored.
    let edge = "a".repeat(64);
    let kept = world.number(&format!(
        "SELECT count(*) FROM accounts.verify_address AS v WHERE v::text LIKE '%{edge}%'"
    ));
    assert_eq!(kept, 0);
}

// Verifies: ACC-044 (S).
#[tokio::test(flavor = "multi_thread")]
async fn no_minute_of_sixty_seconds_admits_more_than_the_limit() {
    let world = World::new().await;
    world.fakes.state().verify_rate = 5;
    assert_eq!(admitted_of(&world, Some('a'), 2).await, 2);
    passes(&world, 40);
    assert_eq!(admitted_of(&world, Some('a'), 5).await, 3);
    // The first two are older than a minute now; a refused check has not counted.
    passes(&world, 21);
    assert_eq!(admitted_of(&world, Some('a'), 5).await, 2);
    // What nobody asks for any more is taken away.
    passes(&world, 61);
    assert!(check(&world, Some('c')).await.is_ok());
    assert_eq!(
        world.number("SELECT count(*) FROM accounts.verify_address"),
        1
    );
}

// Verifies: ACC-044 (S). Checks at the same time are counted one after another.
#[tokio::test(flavor = "multi_thread")]
async fn checks_at_the_same_time_pass_the_limit_by_none() {
    let world = World::new().await;
    world.fakes.state().verify_rate = 5;
    let four = tokio::join!(
        admitted_of(&world, Some('a'), 4),
        admitted_of(&world, Some('a'), 4),
        admitted_of(&world, Some('a'), 4),
        admitted_of(&world, Some('b'), 7),
    );
    assert_eq!((four.0 + four.1 + four.2, four.3), (5, 5));
}

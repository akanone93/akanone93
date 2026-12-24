// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Receipts and their check: only of a completed payment, only what is printed, the state of now.

use accounts::*;
use kit_contract::{Caller, Token};

use crate::world::*;

const DOCUMENTS: &str = "SELECT count(*) FROM accounts.document";

/// The wallet of the person with a completed payment of 50.00.
async fn paid() -> World {
    let world = World::new().await;
    world.wallet().await;
    world
        .seen(
            WALLET,
            &[item("line_1", Some(1), AccountEntryState::Completed)],
        )
        .await;
    world.moves(1, AccountEntryState::Completed);
    world
}

async fn receipt(world: &World, position: u32) -> Result<GetReceiptResponse, String> {
    let request = GetReceiptRequest {
        movement_id: movement_id(1),
        format: AccountFormat::Pdf,
        language: None,
        position,
    };
    let admitted = ask::<op::GetReceipt>(Caller::Customer);
    let mut context = world.context();
    let done = world
        .module
        .get_receipt(&mut context, &admitted, request)
        .await;
    done.map_err(refusal)
}

async fn verify(
    world: &World,
    token: Option<&str>,
    short: Option<&str>,
) -> Result<VerifyDocumentResponse, String> {
    let text = |value: Option<&str>| value.map(|v| Token::parse(v).unwrap());
    let request = VerifyDocumentRequest {
        token: text(token),
        short_code: text(short),
    };
    let admitted = ask::<op::VerifyDocument>(Caller::Public);
    let mut context = world.context();
    let done = world
        .module
        .verify_document(&mut context, &admitted, request)
        .await;
    done.map_err(refusal)
}

/// The token that the renderer was given for the QR code of the only receipt.
fn token(world: &World) -> String {
    let tokens = world.fakes.state().tokens.clone();
    assert!(tokens.windows(2).all(|pair| pair[0] == pair[1]));
    tokens.first().unwrap().clone()
}

// Verifies: ACC-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_that_is_not_completed_has_no_receipt() {
    let world = paid().await;
    for state in [
        AccountEntryState::Pending,
        AccountEntryState::Failed,
        AccountEntryState::Reversed,
    ] {
        world.moves(1, state);
        assert_eq!(receipt(&world, 0).await.unwrap_err(), "WLT-1755");
    }
    // The source says completed, the history already says reversed.
    world
        .seen(
            WALLET,
            &[item("line_1", Some(1), AccountEntryState::Reversed)],
        )
        .await;
    world.moves(1, AccountEntryState::Completed);
    assert_eq!(receipt(&world, 0).await.unwrap_err(), "WLT-1755");
    assert_eq!(world.number(DOCUMENTS), 0);
}

// Verifies: ACC-040, ACC-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_answer_of_the_source_makes_no_receipt() {
    let world = paid().await;
    let wrong: [fn(&mut Movement); 5] = [
        |m| m.amount = money("XAF", 4999),
        |m| m.amount = money("USD", 5000),
        |m| m.fee = money("USD", 1),
        |m| m.parties = vec![String::new()],
        |m| m.id = movement_id(2),
    ];
    for change in wrong {
        let mut value = movement(1, AccountEntryState::Completed);
        change(&mut value);
        world
            .fakes
            .state()
            .movements
            .insert(MOVEMENT.to_owned(), value);
        assert_eq!(receipt(&world, 0).await.unwrap_err(), "WLT-0010");
    }
    world.fakes.state().down = true;
    assert_eq!(receipt(&world, 0).await.unwrap_err(), "WLT-0010");
    assert_eq!(world.number(DOCUMENTS), 0);
}

// Verifies: ACC-040, ACC-042, ACC-043.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_receipt_is_made_once_and_checked_by_its_token_and_code() {
    let world = paid().await;
    let (one, two) = tokio::join!(receipt(&world, 0), receipt(&world, 0));
    let (one, two) = (one.unwrap(), two.unwrap());
    assert_eq!(one.document.id, two.document.id);
    assert_eq!(world.number(DOCUMENTS), 1);
    assert_eq!(receipt(&world, 1).await.unwrap_err(), "WLT-0002");
    let token = token(&world);
    // 16 bytes in the letters of an address; nothing of a person.
    assert_eq!(token.len(), 22);
    assert!(
        token
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    );
    let short = one.document.short_code.clone().unwrap();
    assert_eq!(short.as_str().len(), 10);
    let by_token = verify(&world, Some(&token), None).await.unwrap();
    let by_code = verify(&world, None, Some(short.as_str())).await.unwrap();
    assert_eq!(by_token, by_code);
    assert_eq!(by_token.verdict, AccountVerdict::Genuine);
    assert_eq!(by_token.amount, Some(money("XAF", 5000)));
    assert_eq!(by_token.fee, Some(money("XAF", 100)));
    assert_eq!(by_token.state, Some(AccountEntryState::Completed));
    assert!(by_token.balance.is_none() && by_token.masked_number.is_none());
    let kept = "SELECT count(*) FROM accounts.document d WHERE concat(d.*) LIKE ";
    assert_eq!(
        world.number(&format!("{kept} '%{token}%'")),
        0,
        "the token is sealed"
    );
}

// Verifies: ACC-043, ACC-045.
// Example: ACC-043/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_check_shows_the_state_of_now_and_the_values_of_the_print() {
    let world = paid().await;
    receipt(&world, 0).await.unwrap();
    let token = token(&world);
    let mut later = movement(1, AccountEntryState::Reversed);
    // The source now names other values: what was printed is what is answered.
    later.amount = money("XAF", 1);
    world
        .fakes
        .state()
        .movements
        .insert(MOVEMENT.to_owned(), later);
    let shown = verify(&world, Some(&token), None).await.unwrap();
    assert_eq!(shown.state, Some(AccountEntryState::Reversed));
    assert_eq!(shown.amount, Some(money("XAF", 5000)));
    // A source that cannot be read, or says what cannot be, gives no verdict.
    world.moves(1, AccountEntryState::Pending);
    assert_eq!(
        verify(&world, Some(&token), None).await.unwrap_err(),
        "WLT-0010"
    );
    world.fakes.state().down = true;
    assert_eq!(
        verify(&world, Some(&token), None).await.unwrap_err(),
        "WLT-0010"
    );
}

// Verifies: ACC-044.
// Example: ACC-044/a.
#[tokio::test(flavor = "multi_thread")]
async fn guesses_learn_nothing_and_are_limited() {
    let world = paid().await;
    let code = receipt(&world, 0)
        .await
        .unwrap()
        .document
        .short_code
        .unwrap();
    let token = token(&world);
    world.fakes.state().verify_rate = 5;
    let mut changed = token.clone();
    changed.replace_range(..1, if token.starts_with('A') { "B" } else { "A" });
    let unknown = verify(&world, Some(&changed), None).await.unwrap();
    assert_eq!(unknown.verdict, AccountVerdict::Unknown);
    assert!(unknown.amount.is_none() && unknown.state.is_none() && unknown.kind.is_none());
    assert!(unknown.masked_parties.is_empty() && unknown.movement_reference.is_none());
    // A code where a token is expected is unknown, too.
    let unknown = verify(&world, Some(code.as_str()), None).await.unwrap();
    assert_eq!(unknown.verdict, AccountVerdict::Unknown);
    assert_eq!(verify(&world, None, None).await.unwrap_err(), "WLT-0002");
    assert_eq!(
        verify(&world, Some(&token), Some(code.as_str()))
            .await
            .unwrap_err(),
        "WLT-0002"
    );
    assert!(verify(&world, Some(&token), None).await.is_ok());
    // The sixth of the minute, also with a right token. A turn of the minute starts anew.
    let mut answers = Vec::new();
    for _ in 0..6 {
        answers.push(verify(&world, Some(&token), None).await);
    }
    assert!(
        answers
            .iter()
            .any(|a| a.as_ref().is_err_and(|code| code == "WLT-0009"))
    );
}

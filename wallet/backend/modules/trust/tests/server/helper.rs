// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stop code and the way of a helper.

use tokio::time::Instant;
use trust::{TrustStopBy, TrustStopState};

use crate::calls::{nothing, stranger, with_code, with_data};
use crate::world::{NUMBER, OWNER, World, key, person, timing};

fn other(code: &str) -> String {
    let first = if code.starts_with('1') { "2" } else { "1" };
    format!("{first}{}", &code[1..])
}

// Verifies: TRS-016.
#[tokio::test(flavor = "multi_thread")]
async fn the_stop_code_is_shown_once_and_stored_only_as_a_keyed_hash() {
    let world = World::new().await;
    let admitted = person::<trust::op::CreateStopCode>(OWNER.approving(1), key()).unwrap();
    let first = world.code_answer(&admitted).await.unwrap();
    let code = first.stop_code.unwrap().as_str().to_owned();
    assert!(
        code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit()),
        "{}",
        code.len()
    );
    let repeat = world.code_answer(&admitted).await.unwrap();
    assert_eq!(
        repeat.stop_code, None,
        "a repeat of the answer does not hold the code"
    );
    assert_eq!(repeat.created_at, first.created_at);
    let stored = world.ask(&format!(
        "SELECT (SELECT count(*) FROM trust.request AS r
            WHERE position(convert_to('{code}', 'UTF8') IN coalesce(r.answer, r.content)) > 0)
         + (SELECT count(*) FROM trust.stop_code
            WHERE position(convert_to('{code}', 'UTF8') IN code_mac) > 0)
         + (SELECT count(*) FROM trust.kit_outbox WHERE data LIKE '%{code}%')"
    ));
    assert_eq!(stored, "0");
    // The same confirmation does not make a second code.
    assert_eq!(
        world.new_code(OWNER.approving(1)).await.unwrap_err(),
        "WLT-0012"
    );
}

// Verifies: TRS-015, TRS-016, TRS-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_helper_gets_the_same_answer_in_the_same_time_right_or_wrong() {
    let world = World::new().await;
    let code = world.new_code(OWNER.approving(1)).await.unwrap();
    let mut answers = Vec::new();
    let mut times = Vec::new();
    for request in [
        with_code("+251900000000", &code),
        with_code(NUMBER, &other(&code)),
        with_data("1990-01-02", "0000"),
        with_code(NUMBER, &code),
    ] {
        assert_eq!(world.state(), "", "nothing is stopped by a wrong proof");
        let started = Instant::now();
        answers.push(world.set_as(stranger(), request).await.unwrap());
        times.push(started.elapsed());
    }
    assert!(answers.iter().all(|a| a.received && a.stop.is_none()));
    let floor = timing().helper;
    assert!(
        times.iter().all(|t| *t >= floor && *t < floor * 2),
        "{times:?}"
    );
    assert_eq!(world.state(), "active");
    let stop = world.stop().await;
    assert_eq!(stop.stop_by, Some(TrustStopBy::Helper));
    assert_eq!(stop.undo_until, None);
}

// Verifies: TRS-015. Example: TRS-015/a.
#[tokio::test(flavor = "multi_thread")]
async fn after_five_wrong_attempts_only_the_other_ways_work() {
    let world = World::new().await;
    let code = world.new_code(OWNER.approving(1)).await.unwrap();
    world
        .stub
        .state()
        .settings
        .as_mut()
        .unwrap()
        .stops_per_network = 50;
    for _ in 0..5 {
        world
            .set_as(stranger(), with_code(NUMBER, &other(&code)))
            .await
            .unwrap();
    }
    for request in [with_code(NUMBER, &code), with_data("1990-01-02", "4711")] {
        let answer = world.set_as(stranger(), request).await.unwrap();
        assert!(answer.received && answer.stop.is_none());
        assert_eq!(world.state(), "");
    }
    assert_eq!(world.stop().await.state, TrustStopState::Active);
}

// Verifies: TRS-016, TRS-019.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_that_was_replaced_or_ended_sets_no_stop() {
    let world = World::new().await;
    let old = world.new_code(OWNER.approving(1)).await.unwrap();
    let new = world.new_code(OWNER.approving(2)).await.unwrap();
    world
        .set_as(stranger(), with_code(NUMBER, &old))
        .await
        .unwrap();
    assert_eq!(world.state(), "");
    // A phone that is cooling off removes no protection.
    let standing = world.stub.state().standing;
    world.stub.state().standing.as_mut().unwrap().cooling_off = true;
    assert_eq!(world.end_code(OWNER).await.unwrap_err(), "WLT-2404");
    assert_eq!(
        world.new_code(OWNER.approving(3)).await.unwrap_err(),
        "WLT-2404"
    );
    world.stub.state().standing = standing;
    world.end_code(OWNER).await.unwrap();
    world
        .set_as(stranger(), with_code(NUMBER, &new))
        .await
        .unwrap();
    assert_eq!(world.state(), "");
}

// Verifies: TRS-015.
#[tokio::test(flavor = "multi_thread")]
async fn date_of_birth_and_document_set_a_stop_and_nothing_personal_is_stored() {
    let world = World::new().await;
    world
        .set_as(stranger(), with_data("1990-01-02", "4711"))
        .await
        .unwrap();
    assert_eq!(world.state(), "active");
    let found = world.ask(
        "SELECT (SELECT count(*) FROM trust.kit_outbox
            WHERE data LIKE '%251911%' OR data LIKE '%1990-01-02%')
         + (SELECT count(*) FROM trust.request AS r
            WHERE position(convert_to('251911', 'UTF8') IN coalesce(r.answer, r.content)) > 0)",
    );
    assert_eq!(found, "0");
    let shapeless = trust::SetEmergencyStopRequest {
        phone_number: with_data("1", "1").phone_number,
        ..nothing()
    };
    assert_eq!(
        world.set_as(stranger(), shapeless).await.unwrap_err(),
        "WLT-0002"
    );
}

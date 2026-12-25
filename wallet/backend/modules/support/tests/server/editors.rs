// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Help for editors, the question of satisfaction and the ways without the app.

#![allow(clippy::panic)]

use kit_contract::{Admitted, Caller, Code, Language, Principal, Signed};
use kit_ids::{CellId, StaffId};
use support::{Closed, check_articles, op};

use crate::world::{CUSTOMER, STRANGER, World, admit, article};

fn principal(who: (Caller, bool)) -> Principal {
    let admitted: Admitted<op::ListOwnCases> = admit(who, 1);
    admitted.principal().clone()
}

/// A member of staff with this permission.
#[expect(
    clippy::disallowed_methods,
    reason = "the test stands for the request layer: no operation has this permission"
)]
fn staff(permission: &str) -> Principal {
    let id = StaffId::parse("stf_01jv000000e00800000000000b").unwrap();
    let signed = Signed::proven(id, [Code::parse(permission).unwrap()]);
    Principal::staff(
        CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
        signed,
    )
}

// Verifies: SUP-001.
#[test]
fn a_release_with_a_missing_language_fails_the_check() {
    let en = Language::parse("en").unwrap();
    let am = Language::parse("am").unwrap();
    let written = [article("fees", "Fees", "What it costs", None, true)];
    assert_eq!(check_articles(std::slice::from_ref(&en), &written), []);
    let found = check_articles(&[en, am.clone()], &written);
    assert_eq!(found, [(written[0].code.clone(), am)]);
}

// Verifies: SUP-083.
#[tokio::test]
async fn the_question_is_asked_once_of_the_owner_and_changes_no_case() {
    let world = World::new().await;
    let id = world.complaint().await;
    let about = Closed::Complaint(id);
    let api = &world.module;
    let mut ctx = world.context();
    let owner = principal(CUSTOMER);
    let open = api.ask_satisfaction(&mut ctx, &owner, about).await;
    assert!(!open.unwrap(), "an open case is not asked about");
    let id = world.answered().await;
    let about = Closed::Complaint(id);
    let other = principal(STRANGER);
    let theirs = api.ask_satisfaction(&mut ctx, &other, about).await;
    assert!(!theirs.unwrap());
    assert!(api.ask_satisfaction(&mut ctx, &owner, about).await.unwrap());
    assert!(!api.ask_satisfaction(&mut ctx, &owner, about).await.unwrap());
    let cases =
        "SELECT string_agg(to_jsonb(c)::text, ',' ORDER BY c.id) FROM support.complaint AS c";
    let before = world.number(cases);
    let late = api.answer_satisfaction(&mut ctx, &other, about, 5).await;
    assert!(late.is_err());
    assert!(
        api.answer_satisfaction(&mut ctx, &owner, about, 6)
            .await
            .is_err()
    );
    api.answer_satisfaction(&mut ctx, &owner, about, 1)
        .await
        .unwrap();
    let again = api.answer_satisfaction(&mut ctx, &owner, about, 5).await;
    assert!(again.is_err());
    assert_eq!(world.number(cases), before);
    let by_hand = world.refusal("UPDATE support.satisfaction SET score = 5");
    assert!(by_hand.contains("answered once"), "{by_hand}");
}

// Verifies: SUP-004, SUP-006.
#[tokio::test]
async fn editors_see_the_misses_by_count_and_the_shares() {
    let world = World::new().await;
    world.set(
        "search_miss",
        "INSERT INTO support.search_miss (language, day, query, count, cause_id) VALUES
             ('en', current_date, 'lost card', 2, gen_random_uuid()),
             ('en', current_date - 1, 'lost card', 3, gen_random_uuid()),
             ('en', current_date, 'loan', 4, gen_random_uuid())",
    );
    world.set(
        "article_feedback",
        "INSERT INTO support.article_feedback (article, version, party_id, language, helped,
             cause_id) VALUES ('fees', 1, gen_random_uuid(), 'en', true, gen_random_uuid()),
             ('fees', 1, gen_random_uuid(), 'en', false, gen_random_uuid())",
    );
    let mut ctx = world.context();
    let api = &world.module;
    let not = api.help_report(&mut ctx, &principal(CUSTOMER)).await;
    assert!(not.is_err());
    let other = staff("wallet.support.reply");
    assert!(api.help_report(&mut ctx, &other).await.is_err());
    let found = api
        .help_report(&mut ctx, &staff("wallet.support.content"))
        .await;
    if let Ok(found) = found {
        assert_eq!(
            found.misses[0],
            ("en".to_owned(), "lost card".to_owned(), 5)
        );
        assert_eq!(found.shares, [("fees".to_owned(), 1, 1, 2)]);
    } else {
        panic!("an editor sees the report");
    }
}

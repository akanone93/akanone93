// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The view of the credit score: its consent, its count and a bureau that answers late, never or
//! for somebody else.

use core::time::Duration;

use insights::{BureauReport, Consented};
use kit_contract::testing::PERSON;
use kit_ids::{CalendarDate, ConsentId, Instant};
use serde_json::{Value, json};

use crate::others::RECORD;
use crate::stops::mortal;
use crate::world::{World, other, person};

pub(crate) fn report() -> BureauReport {
    BureauReport {
        party: person(),
        score: 500,
        scale: 1000,
        as_of: CalendarDate::parse("2026-12-01").unwrap(),
        factors: vec!["history".to_owned()],
    }
}

async fn ready() -> World {
    let world = World::new().await;
    world.synced(Vec::new()).await;
    {
        let mut said = world.others.said();
        said.bureau_consent = Some(true);
        said.report = Some(report());
    }
    world
}

async fn view(world: &World, key: u32, refresh: bool) -> Result<Value, String> {
    let request = json!({ "refresh": refresh });
    world.ask("GetCreditScore", key, request).await
}

fn asked(world: &World) -> usize {
    world.others.said().bureau_asked.len()
}

fn refused(code: &str) -> Result<Value, String> {
    Err(code.to_owned())
}

// Verifies: INS-050, INS-051, INS-052.
// Example: INS-052/a.
#[tokio::test(flavor = "multi_thread")]
async fn one_view_a_month_is_shown_with_scale_date_and_factors() {
    let world = ready().await;
    let first = view(&world, 1, true).await.unwrap();
    let wanted =
        json!({ "score": 500, "scale": 1000, "asOf": "2026-12-01", "factorCodes": ["history"] });
    assert_eq!(first, wanted);
    assert_eq!(view(&world, 1, true).await.unwrap(), wanted);
    assert_eq!(view(&world, 2, true).await, refused("WLT-2355"));
    assert_eq!(view(&world, 3, false).await.unwrap(), wanted);
    assert_eq!(view(&world, 1, false).await, refused("WLT-0007"));
    assert_eq!(asked(&world), 1);
    // The next month gives a new view; only its figures are kept.
    world
        .clock
        .set(Instant::parse("2027-01-02T09:00:00.000Z").unwrap());
    view(&world, 4, true).await.unwrap();
    let kept = "SELECT count(*) FROM insight.score_view WHERE score IS NOT NULL";
    assert_eq!(world.one(kept), "1");
    // The end of the consent deletes the view.
    let mut context = world.context();
    let record = ConsentId::parse(RECORD).unwrap();
    world
        .module
        .consent_ended(&mut context, person(), Some(record))
        .await
        .unwrap();
    assert_eq!(world.one("SELECT count(*) FROM insight.score_view"), "0");
    world.others.said().consent = Some(Consented::No);
    assert_eq!(view(&world, 5, false).await, refused("WLT-2350"));
}

// Verifies: INS-053.
// Example: INS-053/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_late_never_or_about_somebody_else_shows_and_costs_nothing() {
    let world = ready()
        .await
        .changed(|s| s.answer_within = Duration::from_millis(100));
    world.others.said().report = None;
    assert_eq!(view(&world, 1, true).await, refused("WLT-2357"));
    world.others.said().report = Some(report());
    // The same request is not asked a second time.
    assert_eq!(view(&world, 1, true).await, refused("WLT-2357"));
    assert_eq!(asked(&world), 1);
    world.others.said().bureau_slow = true;
    assert_eq!(view(&world, 2, true).await, refused("WLT-2357"));
    world.others.said().bureau_slow = false;
    for (key, wrong) in [
        (
            3,
            BureauReport {
                party: other(),
                ..report()
            },
        ),
        (
            4,
            BureauReport {
                score: 1001,
                ..report()
            },
        ),
        (
            5,
            BureauReport {
                factors: vec!["a b".to_owned()],
                ..report()
            },
        ),
        // Formed like a code, but not of the closed list.
        (
            8,
            BureauReport {
                factors: vec!["history".to_owned(), "you_waste_money".to_owned()],
                ..report()
            },
        ),
    ] {
        world.others.said().report = Some(wrong);
        assert_eq!(view(&world, key, true).await, refused("WLT-2357"), "{key}");
    }
    assert_eq!(view(&world, 6, false).await, refused("WLT-0004"));
    world.others.said().report = Some(report());
    view(&world, 7, true).await.unwrap();
    assert_eq!(asked(&world), 7);
    // The database keeps the same list against the role of the module.
    let written = |factors: &str| {
        world.as_module(&format!(
            "INSERT INTO insight.score_view (caller, key, content, party_id, consent_no, month,
                 state, asked_at, allowed)
             SELECT 'other', gen_random_uuid()::text, repeat('a', 64), party_id, consent_no,
                 '2027-03-01', 'asked', now(), 12
             FROM insight.status WHERE party_id = '{PERSON}';
             UPDATE insight.score_view SET state = 'shown', score = 1, scale = 2,
                 as_of = '2027-03-01', factor_codes = '{factors}' WHERE caller = 'other'"
        ))
    };
    let said = written("history you_waste_money").unwrap_err();
    assert!(said.contains("violates check constraint"), "{said}");
    written("history payment_record").unwrap();
}

// Verifies: INS-006, INS-050.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_bureau_consent_or_full_age_the_bureau_is_not_asked() {
    let world = ready().await;
    for answer in [Some(false), None] {
        world.others.said().bureau_consent = answer;
        assert_eq!(view(&world, 1, true).await, refused("WLT-2354"));
        assert_eq!(view(&world, 2, false).await, refused("WLT-2354"));
    }
    world.others.said().bureau_consent = Some(true);
    // A minor whose guardian consents to insights still sees no score.
    {
        let mut said = world.others.said();
        said.minor = Some(true);
        said.consent = Some(Consented::Yes {
            record: ConsentId::parse(RECORD).unwrap(),
            by_guardian: true,
        });
    }
    assert_eq!(view(&world, 3, true).await, refused("WLT-0005"));
    world.others.said().minor = None;
    assert!(view(&world, 4, true).await.is_err());
    assert_eq!(asked(&world), 0);
    assert_eq!(world.one("SELECT count(*) FROM insight.score_view"), "0");
}

// Verifies: INS-052.
#[tokio::test(flavor = "multi_thread")]
async fn two_at_once_with_one_view_left_give_one_and_the_database_refuses_more() {
    let world = ready().await;
    let (a, b) = tokio::join!(view(&world, 1, true), view(&world, 2, true));
    let ends = [a.is_ok(), b.is_ok()];
    assert_eq!(ends.iter().filter(|ok| **ok).count(), 1, "{ends:?}");
    assert_eq!(asked(&world), 1);
    let more = world.as_module(&format!(
        "INSERT INTO insight.score_view (caller, key, content, party_id, consent_no, month,
             state, asked_at, allowed)
         VALUES ('x', '00000000-0000-4000-8000-000000000099', repeat('a', 64), '{PERSON}', 0,
             '2026-12-01', 'asked', '2026-12-15T09:00:00Z', 1)"
    ));
    let said = more.unwrap_err();
    assert!(said.contains("the views of the month are used"), "{said}");
    let many = world.as_module(&format!(
        "INSERT INTO insight.score_view (caller, key, content, party_id, consent_no, month,
             state, asked_at, allowed)
         VALUES ('x', '00000000-0000-4000-8000-000000000098', repeat('a', 64), '{PERSON}', 0,
             '2026-12-01', 'asked', '2026-12-15T09:00:00Z', 13)"
    ));
    let said = many.unwrap_err();
    assert!(
        said.contains("23514") || said.contains("score_view_allowed_check"),
        "{said}"
    );
    let none = ready().await.changed(|s| s.score_per_month = 0);
    assert_eq!(view(&none, 1, true).await, refused("WLT-2355"));
    assert_eq!(asked(&none), 0);
}

// Verifies: INS-052, INS-053.
#[tokio::test(flavor = "multi_thread")]
#[expect(clippy::disallowed_methods, reason = "a task of its own dies alone")]
async fn a_view_that_stops_at_any_step_asks_the_bureau_once_for_its_key() {
    let mut died = 0;
    for step in 0.. {
        let world = ready().await;
        let watched = mortal(&world, step);
        let first = tokio::spawn(async move { view(&watched, 7, true).await });
        let lived = first.await.is_ok();
        world
            .clock
            .set(Instant::parse("2026-12-15T09:05:00.000Z").unwrap());
        let again = view(&world, 7, true).await;
        assert_eq!(view(&world, 7, true).await, again, "step {step}");
        assert!(asked(&world) <= 1, "step {step}");
        // Where the attempt got no answer, the view of the month is still free.
        if again.is_err() {
            assert_eq!(again, refused("WLT-2357"), "step {step}");
            view(&world, 8, true).await.unwrap();
        }
        let shown = "SELECT count(*) FROM insight.score_view WHERE state = 'shown'";
        assert_eq!(world.one(shown), "1", "step {step}");
        if lived {
            break;
        }
        died += 1;
    }
    assert!(died > 0, "the view has no boundary");
}

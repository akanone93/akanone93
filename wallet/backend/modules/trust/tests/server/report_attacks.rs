// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on reports: the receiver who asks, staff without proof, joined cases and writes
//! past the module.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Code, Declared, PersonalNote};
use trust::{
    GetReportNoteRequest, GetReportRequest, ListReportsRequest, TrustAnswer, TrustApi,
    TrustReportKind, TrustReportState, op,
};

use crate::database::assert_refused;
use crate::report::{STRANGER, THIRD, inside, movement, outside, payment, request};
use crate::world::{OTHER, OWNER, PERSON, World, key, party, person, staff};

// Verifies: TRS-057, TRS-080.
#[tokio::test(flavor = "multi_thread")]
async fn the_receiver_and_others_learn_nothing_of_a_report() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(OTHER)));
    let note = PersonalNote::parse("he said he is my cousin".to_owned()).unwrap();
    let mut asked = request(TrustReportKind::Tricked, &[1]);
    asked.note = Some(note.clone());
    asked.answers = vec![TrustAnswer {
        question: Code::parse("contact").unwrap(),
        answer: Code::parse("by_phone").unwrap(),
    }];
    let report = world.report(OWNER, asked).await.unwrap();
    let id = report.report_id;
    assert_eq!(world.read(STRANGER, id).await.unwrap_err(), "WLT-0004");
    assert_eq!(world.add(STRANGER, id, &[]).await.unwrap_err(), "WLT-0004");
    assert_eq!(world.take_back(STRANGER, id).await.unwrap_err(), "WLT-0004");
    // The payment came to the receiver, who cannot report it either.
    let theirs = world.report(STRANGER, request(TrustReportKind::Tricked, &[1]));
    assert_eq!(theirs.await.unwrap_err(), "WLT-0004");
    let admitted = person::<op::ListReports>(STRANGER, key()).unwrap();
    for party_id in [None, Some(party(PERSON))] {
        let asked = ListReportsRequest {
            party_id,
            page_token: None,
        };
        let mut ctx = world.context();
        let done = world.module.list_reports(&mut ctx, &admitted, asked).await;
        match party_id {
            None => assert_eq!(done.unwrap().reports.len(), 0),
            Some(_) => assert!(done.is_err()),
        }
    }
    // Staff who receive, or whose relative does, read nothing; unknown is no yes.
    let admitted = staff::<op::GetReport>("wallet.trust.view", false).unwrap();
    let read = |related| {
        world.stub.state().reports.related = related;
        let (world, admitted) = (&world, &admitted);
        async move {
            let request = GetReportRequest { report_id: id };
            let mut ctx = world.context();
            let done = world.module.get_report(&mut ctx, admitted, request).await;
            done.map(drop)
                .map_err(|r| crate::world::halted(r.pass().into()))
        }
    };
    let receiver = [party(OTHER)].into();
    assert_eq!(read(Some(receiver)).await, Err("WLT-0004".to_owned()));
    assert_eq!(read(None).await, Err("WLT-0010".to_owned()));
    assert_eq!(read(Some([].into())).await, Ok(()));
    // What was written is sealed; no event and no step has it.
    let stored = world.ask(
        "SELECT (SELECT count(*) FROM trust.report_fact WHERE position('cousin'::bytea IN sealed) > 0)
             || ' ' || (SELECT count(*) FROM trust.kit_outbox AS o WHERE o::text LIKE '%cousin%')",
    );
    assert_eq!(stored, "0 0");
    // The case alone gets the words.
    let case = world.acted("case");
    let text = case[0].text.as_ref().unwrap();
    assert!(text.text().reveal_for(&Reading).contains("cousin"));
    assert!(!format!("{:?}", case[0]).contains("cousin"));
}

struct Reading;

impl kit_class::Purpose for Reading {
    fn name(&self) -> &'static str {
        "check_case_text"
    }
}

// Verifies: STF-015, TRS-057.
#[tokio::test(flavor = "multi_thread")]
async fn the_note_is_read_with_a_right_of_its_own_and_every_reading_is_kept() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(OTHER)));
    let mut asked = request(TrustReportKind::Tricked, &[1]);
    asked.note = Some(PersonalNote::parse("a caller asked for it".to_owned()).unwrap());
    let report_id = world.report(OWNER, asked).await.unwrap().report_id;
    // The right to see reports is not the right to read what was written.
    assert!(staff::<op::GetReportNote>("wallet.trust.view", false).is_err());
    let asked = Ask::new(op::GetReportNote::OPERATION, Caller::Staff).unwrap();
    let call = asked
        .showing(&[Approval::Permission])
        .call()
        .unwrap()
        .with_key(key());
    let unreasoned = Admitted::<op::GetReportNote>::check(&call);
    assert!(unreasoned.is_err(), "no reading without a reason");
    let admitted = staff::<op::GetReportNote>("wallet.trust.note", false).unwrap();
    let read = |related| {
        world.stub.state().reports.related = related;
        let (world, admitted) = (&world, &admitted);
        async move {
            let request = GetReportNoteRequest { report_id };
            let mut ctx = world.context();
            let done = world
                .module
                .get_report_note(&mut ctx, admitted, request)
                .await;
            done.map(|d| d.notes)
                .map_err(|r| crate::world::halted(r.pass().into()))
        }
    };
    let records = || world.ask("SELECT count(*) FROM trust.note_read");
    let receiver = [party(OTHER)].into();
    assert_eq!(read(Some(receiver)).await.unwrap_err(), "WLT-0004");
    let own = [party(PERSON)].into();
    assert_eq!(read(Some(own)).await.unwrap_err(), "WLT-0004");
    assert_eq!(read(None).await.unwrap_err(), "WLT-0010");
    assert_eq!(records(), "0", "a refused reading shows and keeps nothing");
    for expected in ["1", "2"] {
        let notes = read(Some([].into())).await.unwrap();
        assert!(notes[0].text().reveal_for(&Reading).contains("caller"));
        assert_eq!(records(), expected, "each reading is recorded");
    }
    let kept = world
        .ask("SELECT count(*) FROM trust.note_read WHERE position('asked'::bytea IN reason) > 0");
    assert_eq!(kept, "0", "the reason is sealed");
}

// Verifies: TRS-053.
#[tokio::test(flavor = "multi_thread")]
async fn later_facts_go_to_the_one_case() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(OTHER)));
    world.pays(2, payment(PERSON, outside()));
    let report = world.report(OWNER, request(TrustReportKind::Tricked, &[1]));
    let report = report.await.unwrap();
    let after = world.add(OWNER, report.report_id, &[2, 1]).await.unwrap();
    assert_eq!(after.movement_ids, [movement(1), movement(2)]);
    assert_eq!(world.acted("case").len(), 1);
    assert_eq!(world.acted("evidence").len(), 1);
    assert_eq!(world.acted("dispute").len(), 2);
    assert_eq!(world.acted("recall").len(), 1);
    let cased = world.acted("evidence")[0].case;
    assert!(cased.is_some());
}

// Verifies: TRS-059.
#[tokio::test(flavor = "multi_thread")]
async fn two_persons_who_report_one_receiver_are_joined() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(THIRD)));
    world.pays(2, payment(PERSON, inside(THIRD)));
    world.pays(3, payment(OTHER, inside(THIRD)));
    let first = world.report(OWNER, request(TrustReportKind::Tricked, &[1]));
    let first = first.await.unwrap();
    // The same person once more is one reporter.
    let second = world.report(OWNER, request(TrustReportKind::Tricked, &[2]));
    second.await.unwrap();
    assert_eq!(world.acted("join").len(), 0);
    let third = world.report(STRANGER, request(TrustReportKind::Tricked, &[3]));
    let third = third.await.unwrap();
    let joined = world.acted("join");
    assert_eq!(joined.len(), 1);
    assert_eq!(joined[0].report, third.report_id);
    assert!(joined[0].joined.contains(&first.report_id));
    assert_eq!(joined[0].joined.len(), 2);
    let back = world.take_back(OWNER, first.report_id).await;
    assert_eq!(back.unwrap_err(), "WLT-2432");
    assert_eq!(world.count("fraud_report WHERE state = 'open'"), "3");
}

// Verifies: TRS-053.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_that_was_a_mistake_frees_its_payments() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, outside()));
    world.stub.state().reports.silent.insert("recall");
    let report = world.report(OWNER, request(TrustReportKind::Tricked, &[1]));
    let report = report.await.unwrap();
    let gone = world.take_back(OWNER, report.report_id).await.unwrap();
    assert_eq!(gone.state, TrustReportState::Withdrawn);
    assert_eq!(
        world.report_steps(),
        "case:done dispute:done notice:done recall:not_possible withdraw_case:done"
    );
    let again = world.take_back(OWNER, report.report_id).await;
    assert_eq!(again.unwrap_err(), "WLT-2430");
    let added = world.add(OWNER, report.report_id, &[]).await;
    assert_eq!(added.unwrap_err(), "WLT-2430");
    world.stub.state().reports.silent.clear();
    let new = world.report(OWNER, request(TrustReportKind::Tricked, &[1]));
    new.await.unwrap();
    // The dispute has the same key, so `support` keeps one.
    let disputes = world.acted("dispute");
    assert_eq!(disputes[0].key, disputes[1].key);
}

// Verifies: TRS-060, TRS-081.
#[tokio::test(flavor = "multi_thread")]
async fn staff_report_for_a_caller_only_as_far_as_the_caller_is_proved() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(OTHER)));
    let tricked = TrustReportKind::Tricked;
    for proved in [Some(false), None] {
        world.stub.state().reports.proved = proved;
        let refused = world.report_for(&[1], tricked).await;
        assert_eq!(refused.unwrap_err(), "WLT-2430");
    }
    assert_eq!(world.count("fraud_report"), "0");
    world
        .report_for(&[], TrustReportKind::SecretTold)
        .await
        .unwrap();
    assert_eq!(
        world.report_steps(),
        "case:done payer_code:not_possible sessions:not_possible"
    );
    world
        .report_for(&[], TrustReportKind::PhoneStolen)
        .await
        .unwrap();
    assert_eq!(world.state(), "active");
    assert_eq!(world.acted("phone_block").len(), 0);
    world.stub.state().reports.proved = Some(true);
    for (related, code) in [
        (Some([party(PERSON)].into()), "WLT-0004"),
        (Some([party(OTHER)].into()), "WLT-0004"),
        (None, "WLT-0010"),
    ] {
        world.stub.state().reports.related = related;
        let refused = world.report_for(&[1], tricked).await;
        assert_eq!(refused.unwrap_err(), code);
    }
    world.stub.state().reports.related = Some([].into());
    world.report_for(&[1], tricked).await.unwrap();
    assert_eq!(world.count("fraud_report"), "3");
    // A member of staff stops no more than the limit; the report is taken all the same.
    world.reset();
    world
        .stub
        .state()
        .settings
        .as_mut()
        .unwrap()
        .stops_per_network = 0;
    let taken = world.report_for(&[], TrustReportKind::NotMe).await.unwrap();
    assert_eq!(taken.state, TrustReportState::Open);
    assert_eq!(world.state(), "none");
    assert_eq!(world.report_steps(), "case:done stop:not_possible");
    assert_eq!(world.stub.state().floods.len(), 1);
}

// Verifies: TRS-053, TRS-080.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_one_report_for_a_payment() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(THIRD)));
    world.pays(2, payment(OTHER, inside(THIRD)));
    let mine = world.report(OWNER, request(TrustReportKind::Tricked, &[1]));
    let mine = mine.await.unwrap();
    world
        .report(STRANGER, request(TrustReportKind::Tricked, &[2]))
        .await
        .unwrap();
    let id = crate::world::hex(&mine.report_id.to_bytes());
    let copy = |columns: &str| {
        format!(
            "INSERT INTO trust.report_payment (report_id, movement_id, party_id,
                 payer_id, amount, currency, made_at, outside)
             SELECT report_id, {columns}, currency, made_at, outside
             FROM trust.report_payment WHERE report_id = '{id}' LIMIT 1"
        )
    };
    let twice = "movement_id, party_id, payer_id, amount";
    let other = "gen_random_uuid(), party_id, gen_random_uuid(), amount";
    assert_refused(&world, &copy(twice), "23505", "report_payment");
    assert_refused(&world, &copy(other), "23514", "report_payment_check");
    let future = copy("gen_random_uuid(), party_id, payer_id, amount")
        .replace("made_at, outside\n", "now() + interval '1 h', outside\n");
    assert_refused(&world, &future, "WC003", "a payment of the past");
    for (statement, text) in [
        (
            "SET party_id = gen_random_uuid()",
            "who reported what stays",
        ),
        (
            "SET state = 'closed', result = 'confirmed', decided_at = now()",
            "no way from",
        ),
        (
            "SET state = 'withdrawn', withdrawn_by = 'x'",
            "others report",
        ),
    ] {
        let statement = format!("UPDATE trust.fraud_report {statement} WHERE id = '{id}'");
        assert_refused(&world, &statement, "WC003", text);
    }
    let free = format!("UPDATE trust.report_payment SET live = false WHERE report_id = '{id}'");
    assert_refused(&world, &free, "WC003", "stays reported");
    let step = |step: &str, state: &str| {
        format!(
            "INSERT INTO trust.report_step (report_id, case_no, step, target, state)
             SELECT report_id, case_no + 1, '{step}', target, '{state}'
             FROM trust.report_step WHERE report_id = '{id}' AND step = 'dispute'"
        )
    };
    assert_refused(
        &world,
        &step("dispute", "done"),
        "23505",
        "report_step_dispute",
    );
    assert_refused(
        &world,
        &step("case", "not_possible"),
        "23514",
        "report_step",
    );
    let undone = format!(
        "UPDATE trust.report_step SET state = 'repeating' WHERE report_id = '{id}'
         AND step = 'case'"
    );
    assert_refused(&world, &undone, "WC003", "an ended step stays");
}

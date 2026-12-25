// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Warnings before a payment, under attack.

use kit_contract::{Channel, Hash, Language};
use kit_ids::{Instant, QuoteId};
use trust::{
    AnswerWarningRequest, GetProtectionRequest, GetWarningReportRequest, GetWarningRequest,
    QuoteFacts, TrustApi, TrustReportKind, TrustWarningAnswer, TrustWarningCode, op,
};

use crate::database::assert_refused;
use crate::people::of;
use crate::report::{outside, payment, request as request_of_report};
use crate::world::{OTHER, OWNER, PERSON, Who, World, halt, halted, key, party, person, staff};

const QUOTE: &str = "qte_01m8qedc00e008000000000001";
const SECOND_QUOTE: &str = "qte_01m8qedc00e008000000000002";
const WARNING: TrustWarningCode = TrustWarningCode::FakePolice;

fn quote(text: &str) -> QuoteId {
    QuoteId::parse(text).unwrap()
}

fn answer(of: &str, answer: Option<TrustWarningAnswer>) -> AnswerWarningRequest {
    AnswerWarningRequest {
        quote_id: quote(of),
        warning: WARNING,
        answer,
        language: Language::parse("en").unwrap(),
        text_version: Hash::parse(&"0".repeat(64)).unwrap(),
    }
}

impl World {
    /// A quote of the owner with the warning.
    fn quoted(&self, id: &str, words: &[&str]) {
        let facts = QuoteFacts {
            party: party(PERSON),
            warnings: words.iter().map(|w| (*w).to_owned()).collect(),
            until: Instant::parse("2100-01-01T00:00:00.000Z").unwrap(),
        };
        let mut state = self.stub.state();
        state.quotes.as_mut().unwrap().insert(quote(id), facts);
    }

    async fn warnings(&self, who: Who, id: &str) -> Result<Vec<TrustWarningCode>, String> {
        let admitted = person::<op::GetWarning>(who, key())?;
        let request = GetWarningRequest {
            quote_id: quote(id),
        };
        let mut ctx = self.context();
        let done = self.module.get_warning(&mut ctx, &admitted, request).await;
        done.map(|a| a.warnings)
            .map_err(|r| halted(r.pass().into()))
    }

    async fn reply(&self, who: Who, request: AnswerWarningRequest) -> Result<(), String> {
        let admitted = person::<op::AnswerWarning>(who, key())?;
        let mut ctx = self.context();
        let done = self
            .module
            .answer_warning(&mut ctx, &admitted, request)
            .await;
        done.map(|_| ()).map_err(halt)
    }

    /// The warning was shown long enough ago.
    fn waited(&self) {
        self.force(
            "warning_answer",
            "UPDATE trust.warning_answer SET shown_at = shown_at - interval '1 min'",
        );
    }

    fn answered(&self) -> String {
        self.ask(
            "SELECT string_agg(coalesce(answer, '-') || ':' || (recorded_at IS NOT NULL), ' '
             ORDER BY quote_id) FROM trust.warning_answer",
        )
    }
}

// Verifies: TRS-040, TRS-083.
#[tokio::test(flavor = "multi_thread")]
async fn warnings_are_shown_only_for_the_own_quote_and_never_left_out() {
    let world = World::new().await;
    world.quoted(QUOTE, &["fake_police"]);
    assert_eq!(world.warnings(OWNER, QUOTE).await, Ok(vec![WARNING]));
    let other = world.warnings(of(OTHER), QUOTE).await;
    assert_eq!(other, Err("WLT-0004".to_owned()));
    let none = world.warnings(OWNER, SECOND_QUOTE).await;
    assert_eq!(none, Err("WLT-0004".to_owned()));
    world.quoted(SECOND_QUOTE, &["fake_police", "not_known_here"]);
    let unknown = world.warnings(OWNER, SECOND_QUOTE).await;
    assert_eq!(unknown, Err("WLT-0010".to_owned()));
    world.stub.state().quotes = None;
    let silent = world.warnings(OWNER, QUOTE).await;
    assert_eq!(silent, Err("WLT-0010".to_owned()));
    assert_eq!(world.answered(), "-:false");
}

// Verifies: TRS-042, TRS-043.
// Example: TRS-042/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_needs_the_proof_belongs_to_one_quote_and_is_final() {
    let world = World::new().await;
    world.quoted(QUOTE, &["fake_police"]);
    let goes_on = answer(QUOTE, Some(TrustWarningAnswer::GoesOn));
    let unread = world.reply(OWNER, goes_on.clone()).await;
    assert_eq!(unread, Err("WLT-2420".to_owned()));
    world.warnings(OWNER, QUOTE).await.unwrap();
    let early = world.reply(OWNER, goes_on.clone()).await;
    assert_eq!(early, Err("WLT-2421".to_owned()));
    world.waited();
    let other = world.reply(of(OTHER), goes_on.clone()).await;
    assert_eq!(other, Err("WLT-0004".to_owned()));
    let mut wrong = goes_on.clone();
    wrong.warning = TrustWarningCode::Romance;
    let wrong = world.reply(OWNER, wrong).await;
    assert_eq!(wrong, Err("WLT-2422".to_owned()));
    let mut no_text = goes_on.clone();
    no_text.language = Language::parse("fr").unwrap();
    let no_text = world.reply(OWNER, no_text).await;
    assert_eq!(no_text, Err("WLT-0002".to_owned()));
    world.stub.state().pass = None;
    let unproven = world.reply(OWNER, goes_on.clone()).await;
    assert_eq!(unproven, Err("WLT-0010".to_owned()));
    assert_eq!(world.answered(), "-:false");
    assert_eq!(world.stub.state().records.len(), 0);
    world.stub.restore();
    world.quoted(QUOTE, &["fake_police"]);

    world.reply(OWNER, goes_on.clone()).await.unwrap();
    let record = world.stub.state().records[0].clone();
    assert_eq!(record.pass.unwrap().as_str(), "pass-of-the-phone");
    assert_eq!((record.party, record.session), (party(PERSON), None));
    for second in [TrustWarningAnswer::GoesOn, TrustWarningAnswer::Stopped] {
        let again = world.reply(OWNER, answer(QUOTE, Some(second))).await;
        assert_eq!(again, Err("WLT-2422".to_owned()));
    }
    assert_eq!(world.answered(), "goes_on:true");
    // A new quote asks again.
    world.quoted(SECOND_QUOTE, &["fake_police"]);
    let carried = answer(SECOND_QUOTE, Some(TrustWarningAnswer::GoesOn));
    let carried = world.reply(OWNER, carried).await;
    assert_eq!(carried, Err("WLT-2420".to_owned()));
}

// Verifies: TRS-042, ARC-036.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_counts_only_when_risk_has_taken_it() {
    let world = World::new().await;
    world.quoted(QUOTE, &["fake_police"]);
    world.warnings(OWNER, QUOTE).await.unwrap();
    let told = answer(QUOTE, Some(TrustWarningAnswer::ToldBySomeone));
    world.stub.state().recorded = None;
    let silent = world.reply(OWNER, told.clone()).await;
    assert_eq!(silent, Err("unknown WLT-0011".to_owned()));
    assert_eq!(world.answered(), "told_by_someone:false");
    let changed = world
        .reply(OWNER, answer(QUOTE, Some(TrustWarningAnswer::GoesOn)))
        .await;
    assert_eq!(changed, Err("WLT-2422".to_owned()));
    world.stub.state().recorded = Some(false);
    let refused = world.reply(OWNER, told.clone()).await;
    assert_eq!(refused, Err("WLT-2422".to_owned()));
    world.stub.state().recorded = Some(true);
    let ussd = Who {
        channel: Channel::Ussd,
        ..OWNER
    };
    world.reply(ussd, told).await.unwrap();
    let last = world.stub.state().records.last().cloned().unwrap();
    assert!(last.pass.is_none() && last.session.is_some());
    assert_eq!(world.answered(), "told_by_someone:true");
}

// Verifies: TRS-042, TRS-043.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_an_answer_final_and_in_time() {
    let world = World::new().await;
    world.quoted(QUOTE, &["fake_police"]);
    world.warnings(OWNER, QUOTE).await.unwrap();
    let go = "UPDATE trust.warning_answer SET answer = 'goes_on', answered_at = now(),
              language = 'en', text_version = 'x', channel = 'app', pass_hash = sha256('p')";
    assert_refused(&world, go, "WC003", "too early to go on");
    let longer = "UPDATE trust.warning_answer SET quote_until = now() + interval '1 d'";
    assert_refused(&world, longer, "WC003", "what was shown stays");
    let born = "INSERT INTO trust.warning_answer (quote_id, warning, party_id, quote_until,
                pause_seconds, answer, answered_at, language, text_version, channel, pass_hash)
                VALUES (gen_random_uuid(), 'romance', gen_random_uuid(), now(), 10, 'stopped',
                now(), 'en', 'x', 'app', sha256('p'))";
    assert_refused(&world, born, "WC003", "shown before it is answered");
    world.force(
        "warning_answer",
        "UPDATE trust.warning_answer SET quote_until = now()",
    );
    let stop = go.replace("'goes_on'", "'stopped'");
    assert_refused(&world, &stop, "WC003", "the quote is over");
    let over = world
        .reply(OWNER, answer(QUOTE, Some(TrustWarningAnswer::Stopped)))
        .await;
    assert_eq!(over, Err("WLT-2422".to_owned()));
    world.force(
        "warning_answer",
        "UPDATE trust.warning_answer SET quote_until = now() + interval '1 h'",
    );
    world
        .reply(OWNER, answer(QUOTE, Some(TrustWarningAnswer::Stopped)))
        .await
        .unwrap();
    let other = "UPDATE trust.warning_answer SET answer = 'told_by_someone'";
    assert_refused(&world, other, "WC003", "an answer is final");
}

// Verifies: TRS-045.
#[tokio::test(flavor = "multi_thread")]
async fn staff_see_the_effect_and_hear_of_warnings_that_are_too_common() {
    let world = World::new().await;
    world.quoted(QUOTE, &["fake_police"]);
    world.quoted(SECOND_QUOTE, &["fake_police"]);
    for id in [QUOTE, SECOND_QUOTE] {
        world.warnings(OWNER, id).await.unwrap();
    }
    world
        .reply(OWNER, answer(QUOTE, Some(TrustWarningAnswer::Stopped)))
        .await
        .unwrap();
    // Left without an answer: shown, and nothing else.
    world
        .reply(OWNER, answer(SECOND_QUOTE, None))
        .await
        .unwrap();

    let admitted = staff::<op::GetWarningReport>("wallet.trust.view", false).unwrap();
    let request = GetWarningReportRequest {
        from: None,
        until: None,
    };
    let mut ctx = world.context();
    let done = world
        .module
        .get_warning_report(&mut ctx, &admitted, request);
    let rows = done.await.map_err(|_| "refused").unwrap().rows;
    let row = &rows[0];
    assert_eq!(
        (row.shown, row.stopped, row.goes_on, row.told_by_someone),
        (2, 1, 0, 0)
    );
    // Later reported as fraud: what the program does not answer is not counted as none.
    assert_eq!(row.reported_as_fraud, 0);
    world.pays(1, payment(PERSON, outside()));
    let reported = request_of_report(TrustReportKind::NotMe, &[1]);
    world.report(OWNER, reported).await.unwrap();
    let asking = staff::<op::GetWarningReport>("wallet.trust.view", false).unwrap();
    let all = GetWarningReportRequest {
        from: None,
        until: None,
    };
    let unsaid = world
        .module
        .get_warning_report(&mut ctx, &asking, all.clone());
    assert!(unsaid.await.is_err());
    let quote = kit_ids::QuoteId::parse(QUOTE).unwrap();
    world.stub.state().reported_quotes = Some(vec![quote]);
    let done = world.module.get_warning_report(&mut ctx, &asking, all);
    let rows = done.await.map_err(|_| "refused").unwrap().rows;
    assert_eq!(rows[0].reported_as_fraud, 1);
    let admitted = staff::<op::GetProtection>("wallet.trust.view", false).unwrap();
    let request = GetProtectionRequest {
        party_id: Some(party(PERSON)),
    };
    let done = world.module.get_protection(&mut ctx, &admitted, request);
    let answers = done.await.map_err(|_| "refused").unwrap().answers;
    assert_eq!(answers.len(), 2);

    world.stub.state().payments = Some(100);
    world.resume().await;
    assert_eq!(world.stub.state().told, [], "2 of 100 is not more than 2 %");
    world.stub.state().payments = Some(99);
    world.resume().await;
    world.resume().await;
    assert_eq!(world.stub.state().told, [(2, 99)]);
}

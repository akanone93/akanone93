// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Notices about current frauds under attack, and hints of the phone.

use kit_contract::{Language, PersonalNote, PersonalText, UuidText};
use kit_db::Cause;
use kit_ids::Instant;
use trust::{
    EndFraudNoticeRequest, GetSecurityOverviewRequest, GetWarningRequest,
    PublishFraudNoticeRequest, QuoteFacts, TrustApi, TrustHint, TrustNotice, TrustNoticeText,
    TrustPointCode, TrustWarningCode, op,
};

use crate::calls::Stop;
use crate::database::assert_refused;
use crate::world::{OWNER, PERSON, World, halted, key, party, person, staff};

const PERMISSION: &str = "wallet.trust.notice";
const QUOTE: &str = "qte_01m8qedc00e008000000000001";

fn text(language: &str, words: usize) -> TrustNoticeText {
    TrustNoticeText {
        language: Language::parse(language).unwrap(),
        title: PersonalText::new("Calls about a blocked wallet".to_owned()),
        text: PersonalNote::parse(vec!["word"; words].join(" ")).unwrap(),
    }
}

fn notice() -> PublishFraudNoticeRequest {
    PublishFraudNoticeRequest {
        texts: vec![text("am", 5), text("en", 60)],
        warnings: vec![TrustWarningCode::FakeBankEmployee],
        from: Instant::parse("2100-01-01T00:00:00.000Z").unwrap(),
        until: Instant::parse("2100-01-31T00:00:00.000Z").unwrap(),
    }
}

impl World {
    /// A notice that acts now, by the clock of the database.
    fn present(&self) -> PublishFraudNoticeRequest {
        let moment = |shift: &str| {
            let found = self.ask(&format!(
                "SELECT to_char((now() + interval '{shift}') AT TIME ZONE 'UTC',
                     'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')"
            ));
            Instant::parse(&found).unwrap()
        };
        PublishFraudNoticeRequest {
            from: moment("-1 hour"),
            until: moment("1 day"),
            ..notice()
        }
    }

    async fn publish(
        &self,
        two: bool,
        request: PublishFraudNoticeRequest,
    ) -> Result<UuidText, String> {
        let admitted = staff::<op::PublishFraudNotice>(PERMISSION, two)?;
        let mut ctx = self.context();
        let api = &self.module;
        ctx.transaction_boxed(Cause::operation("trust.PublishFraudNotice"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                api.publish_fraud_notice(tx, admitted, request)
                    .await
                    .map(|a| a.notice_id)
                    .map_err(Stop::from)
            })
        })
        .await
        .map_err(|stop| halted(stop.refusal().pass().into()))
    }

    async fn end_notice(&self, id: &UuidText) -> Result<(), String> {
        let admitted = staff::<op::EndFraudNotice>(PERMISSION, false)?;
        let request = EndFraudNoticeRequest {
            notice_id: id.clone(),
        };
        let mut ctx = self.context();
        let api = &self.module;
        ctx.transaction_boxed(Cause::operation("trust.EndFraudNotice"), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                api.end_fraud_notice(tx, admitted, request)
                    .await
                    .map(|_| ())
                    .map_err(Stop::from)
            })
        })
        .await
        .map_err(|stop| halted(stop.refusal().pass().into()))
    }

    async fn notices(&self) -> Vec<TrustNotice> {
        let admitted = person::<op::GetWarning>(OWNER, key()).unwrap();
        let request = GetWarningRequest {
            quote_id: kit_ids::QuoteId::parse(QUOTE).unwrap(),
        };
        let mut ctx = self.context();
        let done = self.module.get_warning(&mut ctx, &admitted, request).await;
        done.map_err(|r| halted(r.pass().into())).unwrap().notices
    }
}

// Verifies: TRS-070.
#[tokio::test(flavor = "multi_thread")]
async fn a_notice_needs_two_persons_every_language_an_end_and_a_place() {
    let world = World::new().await;
    let one = world.publish(false, notice()).await;
    assert_eq!(one, Err("WLT-0012".to_owned()));
    let mut fewer = notice();
    fewer.texts.truncate(1);
    let mut twice = notice();
    twice.texts.push(text("en", 1));
    let mut more = notice();
    more.texts.push(text("fr", 1));
    let mut long = notice();
    long.texts[1] = text("en", 61);
    let mut longer = notice();
    longer.until = Instant::parse("2100-01-31T00:00:00.001Z").unwrap();
    let mut past = notice();
    past.from = Instant::parse("2020-01-01T00:00:00.000Z").unwrap();
    past.until = Instant::parse("2020-01-02T00:00:00.000Z").unwrap();
    let mut backwards = notice();
    backwards.until = backwards.from;
    for request in [fewer, twice, more, long, longer, past, backwards] {
        let refused = world.publish(true, request.clone()).await;
        assert_eq!(refused, Err("WLT-0002".to_owned()), "{request:?}");
    }
    world.stub.state().notices = None;
    let unknown = world.publish(true, notice()).await;
    assert_eq!(unknown, Err("WLT-0010".to_owned()));
    world.stub.restore();
    assert_eq!(world.ask("SELECT count(*) FROM trust.fraud_notice"), "0");

    // Two at the same moment for the last place.
    let first = world.publish(true, notice()).await.unwrap();
    let (a, b) = tokio::join!(world.publish(true, notice()), world.publish(true, notice()));
    let full = [&a, &b]
        .into_iter()
        .filter(|r| **r == Err("WLT-2440".to_owned()))
        .count();
    assert_eq!(full, 1, "{a:?} {b:?}");
    world.end_notice(&first).await.unwrap();
    let again = world.end_notice(&first).await;
    assert_eq!(again, Err("WLT-0004".to_owned()));
    world.publish(true, notice()).await.unwrap();
}

// Verifies: TRS-070, TRS-071.
#[tokio::test(flavor = "multi_thread")]
async fn an_active_notice_stands_inside_the_warnings_it_names() {
    let world = World::new().await;
    let facts = QuoteFacts {
        party: party(PERSON),
        warnings: vec!["fake_bank_employee".to_owned()],
        until: Instant::parse("2100-01-01T00:00:00.000Z").unwrap(),
    };
    let quote = kit_ids::QuoteId::parse(QUOTE).unwrap();
    let entry = (quote, facts);
    world.stub.state().quotes.as_mut().unwrap().extend([entry]);
    world.publish(true, notice()).await.unwrap();
    assert_eq!(world.notices().await, [], "it has not begun");
    let mut other = world.present();
    other.warnings = vec![TrustWarningCode::Romance];
    let other = world.publish(true, other).await.unwrap();
    assert_eq!(world.notices().await, []);
    world.end_notice(&other).await.unwrap();
    let id = world.publish(true, world.present()).await.unwrap();
    let shown = world.notices().await;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].notice_id, id);
    // Once per person until read, on the start page.
    let owner = person::<op::Resign>(OWNER, key()).unwrap();
    let owner = owner.principal();
    let mut ctx = world.context();
    let api = &world.module;
    let page = api.start_page_notices(&mut ctx, owner).await.unwrap();
    assert_eq!(page.len(), 1);
    for _ in 0..2 {
        api.note_notice_read(&mut ctx, owner, &id).await.unwrap();
    }
    let page = api.start_page_notices(&mut ctx, owner).await.unwrap();
    assert_eq!(page.len(), 0);
    assert_eq!(shown[0].texts.len(), 2);
    world.end_notice(&id).await.unwrap();
    assert_eq!(world.notices().await, []);
}

// Verifies: TRS-070.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_holds_the_two_persons_the_end_and_the_number() {
    let world = World::new().await;
    let insert = |second: &str, until: &str| {
        format!(
            "INSERT INTO trust.fraud_notice (warnings, starts_at, until_at, published_by,
                 second_by, most) VALUES ('{{}}', now(), {until},
                 '00000000-0000-4000-8000-000000000001', {second}, 1)"
        )
    };
    let other = "gen_random_uuid()";
    let alone = insert(
        "'00000000-0000-4000-8000-000000000001'",
        "now() + interval '1 d'",
    );
    assert_refused(&world, &alone, "23514", "violates check constraint");
    let endless = insert(other, "now() + interval '91 d'");
    assert_refused(&world, &endless, "23514", "violates check constraint");
    world.publish(true, notice()).await.unwrap();
    let full = insert(other, "now() + interval '1 d'");
    assert_refused(&world, &full, "WC003", "too many notices");
    let longer = "UPDATE trust.fraud_notice SET until_at = until_at + interval '1 d'";
    assert_refused(&world, longer, "WC003", "a notice only ends");
    let added = "INSERT INTO trust.notice_text (notice_id, language, title, body)
                 SELECT id, 'fr', 't', 'b' FROM trust.fraud_notice";
    assert_refused(&world, added, "WC003", "the texts stand with the notice");
}

// Verifies: TRS-076.
#[tokio::test(flavor = "multi_thread")]
async fn a_hint_of_the_phone_adds_a_point_and_takes_none_away() {
    let world = World::new().await;
    world.stub.need("pin");
    let mut seen = Vec::new();
    for hint in [
        None,
        Some(TrustHint::Unknown),
        Some(TrustHint::No),
        Some(TrustHint::Yes),
    ] {
        let admitted = person::<op::GetSecurityOverview>(OWNER, key()).unwrap();
        let request = GetSecurityOverviewRequest {
            system_outdated: hint,
            notifications_off: None,
        };
        let mut ctx = world.context();
        let done = world
            .module
            .get_security_overview(&mut ctx, &admitted, request);
        let answer = done.await.map_err(|r| halted(r.pass().into())).unwrap();
        let points: Vec<TrustPointCode> = answer.points.iter().map(|p| p.code).collect();
        seen.push(points);
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[0], seen[2]);
    assert!(seen[0].iter().all(|point| seen[3].contains(point)));
    assert_eq!(seen[3].len(), seen[0].len() + 1);
}

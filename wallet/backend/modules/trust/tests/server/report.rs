// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reports of fraud: opening, first steps, later facts, withdrawal, and the attacks on them.

use kit_contract::testing::COMPANY;
use kit_contract::{
    ActingFor, Admitted, Assurance, Call, Caller, Channel, Code, Device, EntityRef, Hash,
    PersonalNote, Principal, Session,
};
use kit_ids::{CellId, DeviceId, FraudReportId, MovementId, SessionId, WalletId};
use kit_money::{Currency, Money};
use trust::{
    AddToReportRequest, GetReportRequest, ListReportsRequest, PaymentFacts, Receiver,
    ReportForRequest, ReportFraudRequest, TrustAnswer, TrustApi, TrustReport, TrustReportKind,
    TrustReportState, TrustReportStepState, WithdrawReportRequest, op,
};

use crate::database::assert_refused;
use crate::world::{OTHER, OWNER, PERSON, Who, World, at, halt, key, party, person, staff};

/// A person of the company who holds the right `manage`.
fn manager(person: &str) -> Admitted<op::ReportFraud> {
    let session = SessionId::parse("ses_01m8qedc00e008000000000001").unwrap();
    let digest = Hash::parse(&"ab".repeat(32)).unwrap();
    let session = Session::proven(session, party(person), digest);
    let principal = Principal::person(
        CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
        Channel::App,
        Caller::Business,
        session,
        None,
    );
    let company = EntityRef::parse(COMPANY).unwrap();
    let right = ActingFor::proven(company, [Code::parse("manage").unwrap()]);
    let phone = Device {
        id: DeviceId::parse("dev_01m8qedc00e008000000000001").unwrap(),
        assurance: Assurance::Al3,
    };
    let principal = principal.unwrap().acting(right).on_device(phone);
    let call = Call::new(principal, at("2030-01-01T00:00:00.000Z")).with_key(key());
    Admitted::check(&call).unwrap()
}

pub(crate) const THIRD: &str = "pty_01jv000000e00800000000000m";
pub(crate) const STRANGER: Who = Who {
    party: Some(OTHER),
    phone: Some(crate::world::PHONE_2),
    ..OWNER
};

pub(crate) fn movement(number: u32) -> MovementId {
    MovementId::parse(&format!("mov_01m8qedc00e00800000000{number:04}")).unwrap()
}

pub(crate) fn inside(who: &str) -> Receiver {
    Receiver::Inside {
        party: party(who),
        wallet: WalletId::parse("wal_01m8qedc00e008000000000001").unwrap(),
        person: true,
        first: true,
    }
}

pub(crate) fn outside() -> Receiver {
    Receiver::Outside("account-7700 at another institution".to_owned())
}

/// A completed payment of this party, made a while ago.
pub(crate) fn payment(payer: &str, receiver: Receiver) -> PaymentFacts {
    PaymentFacts {
        payer: party(payer),
        amount: Money::new(Currency::parse("ETB").unwrap(), 300_000),
        made_at: at("2026-01-05T10:00:00.000Z"),
        completed_at: Some(at("2026-01-05T10:00:01.000Z")),
        returned: false,
        receiver: Some(receiver),
    }
}

pub(crate) fn request(kind: TrustReportKind, numbers: &[u32]) -> ReportFraudRequest {
    ReportFraudRequest {
        kind,
        movement_ids: numbers.iter().map(|n| movement(*n)).collect(),
        answers: Vec::new(),
        note: None,
        keep_amount: false,
    }
}

impl World {
    pub(crate) fn pays(&self, number: u32, facts: PaymentFacts) {
        let mut state = self.stub.state();
        let all = state.reports.payments.as_mut().unwrap();
        all.insert(movement(number), facts);
    }

    pub(crate) async fn report(
        &self,
        who: Who,
        request: ReportFraudRequest,
    ) -> Result<TrustReport, String> {
        let admitted = person::<op::ReportFraud>(who, key())?;
        let mut ctx = self.context();
        let done = self.module.report_fraud(&mut ctx, &admitted, request).await;
        done.map(|a| a.report).map_err(halt)
    }

    async fn report_for(
        &self,
        numbers: &[u32],
        kind: TrustReportKind,
    ) -> Result<TrustReport, String> {
        let admitted = staff::<op::ReportFor>("wallet.trust.report", false)?;
        let request = ReportForRequest {
            party_id: party(PERSON),
            kind,
            movement_ids: numbers.iter().map(|n| movement(*n)).collect(),
            answers: Vec::new(),
            note: None,
        };
        let mut ctx = self.context();
        let done = self.module.report_for(&mut ctx, &admitted, request).await;
        done.map(|a| a.report).map_err(halt)
    }

    pub(crate) async fn read(&self, who: Who, id: FraudReportId) -> Result<TrustReport, String> {
        let admitted = person::<op::GetReport>(who, key())?;
        let request = GetReportRequest { report_id: id };
        let mut ctx = self.context();
        let done = self.module.get_report(&mut ctx, &admitted, request).await;
        done.map(|a| a.report)
            .map_err(|r| crate::world::halted(r.pass().into()))
    }

    async fn add(
        &self,
        who: Who,
        id: FraudReportId,
        numbers: &[u32],
    ) -> Result<TrustReport, String> {
        let admitted = person::<op::AddToReport>(who, key())?;
        let request = AddToReportRequest {
            report_id: id,
            movement_ids: numbers.iter().map(|n| movement(*n)).collect(),
            answers: Vec::new(),
            note: Some(PersonalNote::parse("they called again".to_owned()).unwrap()),
            keep_amount: false,
        };
        let mut ctx = self.context();
        let done = self
            .module
            .add_to_report(&mut ctx, &admitted, request)
            .await;
        done.map(|a| a.report).map_err(halt)
    }

    pub(crate) async fn take_back(
        &self,
        who: Who,
        id: FraudReportId,
    ) -> Result<TrustReport, String> {
        let admitted = person::<op::WithdrawReport>(who, key())?;
        let request = WithdrawReportRequest { report_id: id };
        let mut ctx = self.context();
        let done = self
            .module
            .withdraw_report(&mut ctx, &admitted, request)
            .await;
        done.map(|a| a.report).map_err(halt)
    }

    /// The steps of all reports as `step:state`.
    pub(crate) fn report_steps(&self) -> String {
        self.ask(
            "SELECT string_agg(step || ':' || state, ' ' ORDER BY step, state)
             FROM trust.report_step WHERE state <> 'offered'",
        )
    }

    pub(crate) fn count(&self, table: &str) -> String {
        self.ask(&format!("SELECT count(*) FROM trust.{table}"))
    }

    pub(crate) fn acted(&self, step: &str) -> Vec<trust::ReportOrder> {
        let state = self.stub.state();
        let acts = state.reports.acts.iter();
        acts.filter(|o| o.action.step() == step).cloned().collect()
    }

    pub(crate) fn steps_due(&self) {
        self.force(
            "report_step",
            "UPDATE trust.report_step SET next_at = now() WHERE state = 'repeating'",
        );
    }
}

// Verifies: TRS-050, TRS-051, TRS-052, TRS-053, TRS-054, TRS-084.
// Example: TRS-052/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_starts_every_step_before_it_asks_more() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, outside()));
    // A stop is active and the cell only reads: the report is taken all the same.
    world.set_as(OWNER, crate::calls::nothing()).await.unwrap();
    world.stub.state().level = Some(trust::ServiceLevel::ReadOnly);
    let report = world
        .report(OWNER, request(TrustReportKind::NotMe, &[1]))
        .await
        .unwrap();
    assert_eq!(report.state, TrustReportState::Open);
    assert!(report.number.as_str().starts_with("F-"));
    assert_eq!(report.movement_ids, [movement(1)]);
    assert!(report.decide_by > report.created_at);
    assert_eq!(
        world.report_steps(),
        "case:done dispute:done notice:done recall:done stop:done"
    );
    let offered = report
        .steps
        .iter()
        .filter(|s| s.state == TrustReportStepState::Offered);
    assert_eq!(offered.count(), 3);
    let case = world.acted("case");
    assert_eq!(case.len(), 1);
    assert_eq!(case[0].decide_by, report.decide_by);
    assert_eq!(
        world.acted("recall")[0].key,
        format!("trust:recall:{}", movement(1))
    );
    assert!(world.events().contains("trust.fraudReported"));
    assert_eq!(world.read(OWNER, report.report_id).await.unwrap(), report);
}

// Verifies: TRS-051.
#[tokio::test(flavor = "multi_thread")]
async fn each_kind_has_its_steps_at_once() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, inside(OTHER)));
    world.pays(2, payment(PERSON, inside(THIRD)));
    let tell = request(TrustReportKind::SecretTold, &[]);
    world.report(OWNER, tell).await.unwrap();
    assert_eq!(
        world.report_steps(),
        "case:done payer_code:done sessions:done"
    );
    assert_eq!(world.state(), "none");
    world.reset();
    let tricked = request(TrustReportKind::Tricked, &[1]);
    world.report(OWNER, tricked).await.unwrap();
    assert_eq!(
        world.report_steps(),
        "case:done dispute:done payee_block:done"
    );
    let lost = request(TrustReportKind::PhoneStolen, &[2]);
    world.report(OWNER, lost).await.unwrap();
    assert_eq!(world.state(), "active");
    assert_eq!(world.acted("phone_block").len(), 1);
    let contact = request(TrustReportKind::SuspiciousContact, &[1]);
    let refused = world.report(OWNER, contact).await.unwrap_err();
    assert_eq!(refused, "WLT-0002");
}

// Verifies: TRS-053, TRS-080.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_of_another_the_future_the_past_or_returned_is_not_reported() {
    let world = World::new().await;
    let report = |n: &[u32]| {
        let asked = request(TrustReportKind::NotMe, n);
        world.report(OWNER, asked)
    };
    world.pays(1, payment(OTHER, inside(PERSON)));
    assert_eq!(report(&[1]).await.unwrap_err(), "WLT-0004");
    assert_eq!(report(&[9]).await.unwrap_err(), "WLT-0004");
    let mut future = payment(PERSON, outside());
    future.made_at = at("2099-01-01T00:00:00.000Z");
    let mut old = payment(PERSON, outside());
    old.made_at = at("2020-01-01T00:00:00.000Z");
    let mut back = payment(PERSON, outside());
    back.returned = true;
    for (number, facts) in [(2, future), (3, old), (4, back)] {
        world.pays(number, facts);
        assert_eq!(report(&[number]).await.unwrap_err(), "WLT-2430");
    }
    // One good payment beside a foreign one is refused with it.
    world.pays(5, payment(PERSON, outside()));
    assert_eq!(report(&[5, 1]).await.unwrap_err(), "WLT-0004");
    world.stub.state().reports.payments = None;
    assert_eq!(report(&[5]).await.unwrap_err(), "WLT-0010");
    assert_eq!(world.count("fraud_report"), "0");
    assert_eq!(world.count("protection"), "0");
}

// Verifies: TRS-053.
// Example: TRS-053/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_report_that_comes_twice_is_one_report_case_and_dispute() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, outside()));
    let admitted = person::<op::ReportFraud>(OWNER, key()).unwrap();
    let mut ctx = world.context();
    let mut answers = Vec::new();
    for _ in 0..2 {
        let again = request(TrustReportKind::Tricked, &[1]);
        let done = world.module.report_fraud(&mut ctx, &admitted, again).await;
        answers.push(done.map(|a| a.report).map_err(halt).unwrap());
    }
    assert_eq!(answers[0], answers[1]);
    let other = world.report(OWNER, request(TrustReportKind::NotMe, &[1]));
    assert_eq!(other.await.unwrap_err(), "WLT-2431");
    assert_eq!(world.count("fraud_report"), "1");
    assert_eq!(world.acted("case").len(), 1);
    assert_eq!(world.acted("dispute").len(), 1);
    // Two of a company at the same moment.
    world.pays(2, payment(COMPANY, outside()));
    let ask = |who| {
        let admitted = manager(who);
        let world = &world;
        async move {
            let mut ctx = world.context();
            let asked = request(TrustReportKind::Tricked, &[2]);
            let done = world.module.report_fraud(&mut ctx, &admitted, asked).await;
            done.map(drop).map_err(halt)
        }
    };
    let (one, two) = tokio::join!(ask(PERSON), ask(OTHER));
    let refused = [&one, &two].iter().filter_map(|r| r.as_ref().err()).count();
    assert_eq!(refused, 1, "{one:?} {two:?}");
    assert_eq!(world.acted("dispute").len(), 2);
    assert_eq!(world.count("report_payment"), "2");
}

// Verifies: TRS-051.
#[tokio::test(flavor = "multi_thread")]
async fn a_step_that_is_not_answered_is_shown_and_repeated_with_its_key() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, outside()));
    world.stub.state().reports.silent.insert("all");
    let tricked = request(TrustReportKind::Tricked, &[1]);
    let report = world.report(OWNER, tricked).await.unwrap();
    assert_eq!(
        world.report_steps(),
        "case:repeating dispute:repeating notice:repeating recall:repeating"
    );
    let waiting = report
        .steps
        .iter()
        .filter(|s| s.state == TrustReportStepState::Repeating);
    assert_eq!(waiting.count(), 4);
    let first = world.acted("recall")[0].key.clone();
    world.stub.state().reports.silent.clear();
    world.steps_due();
    let mut ctx = world.context();
    world.module.resume(&mut ctx).await.unwrap();
    assert_eq!(
        world.report_steps(),
        "case:done dispute:done notice:done recall:done"
    );
    let sent = world.acted("recall");
    assert_eq!((sent.len(), &sent[1].key), (2, &first));
}

// Verifies: TRS-051, TRS-053.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_the_program_after_saving_loses_no_step() {
    let world = World::new().await;
    world.pays(1, payment(PERSON, outside()));
    world.ask(
        "CREATE FUNCTION trust.kill_process() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
         AS $$ BEGIN PERFORM pg_terminate_backend(pg_backend_pid()); RETURN NEW; END $$;
         CREATE TRIGGER kill BEFORE UPDATE ON trust.report_step
         FOR EACH ROW EXECUTE FUNCTION trust.kill_process()",
    );
    let admitted = person::<op::ReportFraud>(OWNER, key()).unwrap();
    let mut ctx = world.context();
    let asked = request(TrustReportKind::Tricked, &[1]);
    let broken = world
        .module
        .report_fraud(&mut ctx, &admitted, asked.clone())
        .await;
    assert!(broken.is_err());
    assert_eq!(world.acted("case").len(), 0);
    world.ask("DROP TRIGGER kill ON trust.report_step");
    let mut ctx = world.context();
    let again = world.module.report_fraud(&mut ctx, &admitted, asked).await;
    again.map_err(halt).unwrap();
    assert_eq!(world.count("fraud_report"), "1");
    assert_eq!(
        world.report_steps(),
        "case:done dispute:done notice:done recall:done"
    );
}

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

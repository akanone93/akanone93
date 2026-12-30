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
    AddToReportRequest, GetReportRequest, PaymentFacts, Receiver, ReportForRequest,
    ReportFraudRequest, TrustApi, TrustReport, TrustReportKind, TrustReportState,
    TrustReportStepState, WithdrawReportRequest, op,
};

use crate::world::{OTHER, OWNER, PERSON, Who, World, at, halt, key, party, person, staff};

/// A person of the company; every active user may report (`company.user`).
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
    let right = ActingFor::proven(company, [Code::parse("company.user").unwrap()]);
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

    pub(crate) async fn report_for(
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

    pub(crate) async fn add(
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

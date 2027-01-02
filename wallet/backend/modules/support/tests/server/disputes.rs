// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Disputes: stand-ins for the other parts, and opening, evidence, protection and credits.

use core::future::{Future, ready};
use core::time::Duration;
use std::collections::BTreeMap;

use kit_contract::{Caller, Code};
use kit_errors::GeneralError;
use kit_ids::{ComplaintId, DisputeId, Instant, MovementId, PartyId};
use kit_money::{Currency, Money};
use serde_json::json;
use support::{
    Act, ArrivedMovement, ClaimPayment, Compensation, DisputeNotice, DisputePorts, DisputeSettings,
    DisputedMovement, Evidence, KindRule, OtherSideQuestion, Protection, Remedy, RemedyAnswer,
    ShareClaim, SupportApi, SupportDispute, SupportDisputeState, SupportError, SystemMovement, op,
};

use crate::calls::{general, not_found, own, refused};
use crate::complaints::staff;
use crate::world::{
    CLERK, CUSTOMER, OTHER, PERSON, Result, STRANGER, Stub, T, World, admit, code, party, request,
    uuid_of, write,
};

pub(crate) const KINDS: [&str; 12] = [
    "not_me",
    "wrong_amount",
    "twice",
    "not_received",
    "not_delivered",
    "failed_but_charged",
    "wrong_receiver",
    "no_cash_from_agent",
    "cash_wrong_at_agent",
    "goods_or_service",
    "refund_missing",
    "atm_no_cash",
];

pub(crate) fn xaf(minor: i64) -> Money {
    Money::new(Currency::parse("XAF").unwrap(), minor)
}

pub(crate) fn dispute_settings() -> DisputeSettings {
    let rules = KINDS.iter().map(|kind| KindRule {
        kind: code(kind),
        window_days: 60,
        longest_days: 10,
        business_days: true,
        other_side: matches!(*kind, "twice" | "goods_or_service" | "wrong_receiver")
            .then_some(Duration::from_hours(48)),
        provisional_max: matches!(*kind, "not_me" | "failed_but_charged").then(|| xaf(100_000)),
    });
    DisputeSettings {
        institution_errors: Vec::new(),
        rules: rules.collect(),
        four_eyes_amount: Some(xaf(100_000)),
        execution_days: 2,
        provisional_days: 2,
        appeal_window: Duration::from_hours(720),
        credit_days: Some(10),
        credit_max: Some(xaf(3000)),
        customer_max: vec![(Duration::from_hours(240), xaf(1000))],
        tricked: support::TrickedRule::default(),
    }
}

/// What the other parts know.
#[expect(
    clippy::struct_excessive_bools,
    reason = "each says whether one part answers"
)]
pub(crate) struct Parts {
    /// The movement that the person owns; its twin ending in 3 is equal.
    pub(crate) movement: DisputedMovement,
    pub(crate) evidence_up: bool,
    /// Whether `parties` holds the mark that more care is needed, if it answers.
    pub(crate) care: Option<bool>,
    /// The records that the other parts hold.
    pub(crate) records: Vec<&'static str>,
    /// Whether the movement of an event is without a completed payment.
    pub(crate) unpaid: bool,
    pub(crate) protect_up: bool,
    pub(crate) protected: Vec<Protection>,
    pub(crate) notices: Vec<DisputeNotice>,
    pub(crate) questions: Vec<OtherSideQuestion>,
    /// Whether the owner of the money answers, and whether it says completed.
    pub(crate) owner: Option<bool>,
    /// Every act asked for, also repeats.
    pub(crate) remedies: Vec<Remedy>,
    /// What the owner has booked: one movement for each key.
    pub(crate) booked: BTreeMap<(DisputeId, Act, u32), MovementId>,
    /// Payments with an amount of their own, all to another institution.
    pub(crate) sent: BTreeMap<MovementId, Money>,
    /// The payments of other institutions that arrived here.
    pub(crate) arrived: BTreeMap<MovementId, ArrivedMovement>,
    /// Whether `settlement` answers.
    pub(crate) settles: bool,
    /// What the other institutions owe: the last claim of each payment.
    pub(crate) claims: BTreeMap<(DisputeId, MovementId), ShareClaim>,
    /// What was set against a refund, once for each revision.
    pub(crate) against: BTreeMap<(DisputeId, u32), ShareClaim>,
    /// What other institutions were paid, once for each claim.
    pub(crate) paid_claims: BTreeMap<String, ClaimPayment>,
}

impl Parts {
    pub(crate) fn new(created_at: Instant) -> Self {
        Self {
            movement: DisputedMovement {
                amount: xaf(5000),
                created_at,
                kinds: KINDS.iter().chain(&["tricked"]).map(|k| code(k)).collect(),
                other_party: Some(PartyId::parse(OTHER).unwrap()),
                pending: false,
                at_agent: false,
                reported_at: Instant::from_unix_millis(created_at.unix_millis() + 3_600_000).ok(),
                outside: false,
            },
            evidence_up: true,
            care: Some(false),
            records: vec!["approval"],
            unpaid: true,
            protect_up: true,
            protected: Vec::new(),
            notices: Vec::new(),
            questions: Vec::new(),
            owner: Some(true),
            remedies: Vec::new(),
            booked: BTreeMap::new(),
            sent: BTreeMap::new(),
            arrived: BTreeMap::new(),
            settles: true,
            claims: BTreeMap::new(),
            against: BTreeMap::new(),
            paid_claims: BTreeMap::new(),
        }
    }
}

pub(crate) fn mov(n: u8) -> MovementId {
    MovementId::parse(&format!("mov_01m8qedc00e00800000000000{n}")).unwrap()
}

pub(crate) fn movement_number(n: u8) -> MovementId {
    let mut bytes = mov(1).to_bytes();
    bytes[15] = n;
    MovementId::from_bytes(bytes).unwrap()
}

impl DisputePorts for Stub {
    fn disputed_movement(
        &self,
        owner: &str,
        movement: MovementId,
    ) -> impl Future<Output = Option<Option<DisputedMovement>>> + Send {
        let mine = owner == PERSON && movement != mov(2);
        let state = self.state();
        let mut found = state.dispute.movement.clone();
        if let Some(amount) = state.dispute.sent.get(&movement) {
            found.amount = *amount;
            found.outside = true;
        }
        ready(Some(mine.then_some(found)))
    }

    fn event_movement(
        &self,
        movement: MovementId,
    ) -> impl Future<Output = Option<Option<SystemMovement>>> + Send {
        let state = self.state();
        let found = (movement != mov(2)).then(|| SystemMovement {
            party: PartyId::parse(PERSON).unwrap(),
            movement: state.dispute.movement.clone(),
            unpaid: state.dispute.unpaid,
        });
        ready(Some(found))
    }

    fn evidence(
        &self,
        _: &Code,
        _: MovementId,
    ) -> impl Future<Output = Option<Vec<Evidence>>> + Send {
        let state = self.state();
        let items = state.dispute.records.iter().map(|kind| Evidence {
            kind: code(kind),
            source: code("identity"),
            at: state.dispute.movement.created_at,
            reference: "apr-1".to_owned(),
        });
        let items: Vec<Evidence> = items.collect();
        ready(state.dispute.evidence_up.then_some(items))
    }

    fn needs_care(&self, party: PartyId) -> impl Future<Output = Option<bool>> + Send {
        assert_eq!(party.to_string(), PERSON);
        ready(self.state().dispute.care)
    }

    fn protect(&self, step: Protection) -> impl Future<Output = Option<()>> + Send {
        let mut state = self.state();
        let up = state.dispute.protect_up;
        if up {
            state.dispute.protected.push(step);
        }
        ready(up.then_some(()))
    }

    fn ask_other_side(
        &self,
        question: OtherSideQuestion,
    ) -> impl Future<Output = Option<()>> + Send {
        self.state().dispute.questions.push(question);
        ready(Some(()))
    }

    fn tell_party(&self, notice: DisputeNotice) -> impl Future<Output = Option<()>> + Send {
        self.state().dispute.notices.push(notice);
        ready(Some(()))
    }

    fn carry_out(&self, remedy: Remedy) -> impl Future<Output = Option<RemedyAnswer>> + Send {
        let mut state = self.state();
        let parts = &mut state.dispute;
        parts.remedies.push(remedy);
        let answer = parts.owner.map(|completed| {
            let next = u8::try_from(parts.booked.len()).unwrap() + 100;
            let key = (remedy.dispute, remedy.act, remedy.round);
            let movement = *parts
                .booked
                .entry(key)
                .or_insert_with(|| movement_number(next));
            RemedyAnswer::Done {
                movement,
                completed,
                approved_by: Some(staff((Caller::Staff, true))),
            }
        });
        ready(answer)
    }

    fn claim_share(&self, claim: ShareClaim) -> impl Future<Output = Option<()>> + Send {
        let mut state = self.state();
        let parts = &mut state.dispute;
        if parts.settles {
            let key = (claim.dispute, claim.movement);
            let had = parts.claims.get(&key).map_or(0, |c| c.revision);
            if claim.revision > had {
                parts.claims.insert(key, claim);
            }
        }
        ready(parts.settles.then_some(()))
    }

    fn set_against(&self, claim: ShareClaim) -> impl Future<Output = Option<()>> + Send {
        let mut state = self.state();
        let parts = &mut state.dispute;
        if parts.settles {
            parts.against.insert((claim.dispute, claim.revision), claim);
        }
        ready(parts.settles.then_some(()))
    }

    fn arrived_movement(
        &self,
        movement: MovementId,
    ) -> impl Future<Output = Option<Option<ArrivedMovement>>> + Send {
        ready(Some(self.state().dispute.arrived.get(&movement).cloned()))
    }

    fn pay_claim(
        &self,
        payment: ClaimPayment,
    ) -> impl Future<Output = Option<RemedyAnswer>> + Send {
        let key = payment.claim.as_str().to_owned();
        self.state().dispute.paid_claims.insert(key, payment);
        ready(Some(RemedyAnswer::Done {
            movement: movement_number(99),
            completed: true,
            approved_by: None,
        }))
    }
}

impl World {
    pub(crate) async fn open(
        &self,
        who: (Caller, bool),
        key: u8,
        movement: u8,
        kind: &str,
    ) -> Result<SupportDispute> {
        let asked = json!({"movementId": mov(movement).to_string(), "kind": kind});
        let asked = request::<op::OpenDispute>(&asked);
        crate::world::write!(self, OpenDispute, open_dispute, who, key, asked).map(|a| a.dispute)
    }

    pub(crate) async fn read_dispute(
        &self,
        who: (Caller, bool),
        id: DisputeId,
    ) -> Result<SupportDispute> {
        let asked = request::<op::GetDispute>(&json!({"disputeId": id.to_string()}));
        let admitted = admit::<op::GetDispute>(who, 1);
        let mut context = self.context();
        let answer = self.module.get_dispute(&mut context, &admitted, asked);
        answer.await.map(|a| a.dispute)
    }

    pub(crate) async fn work(&self) {
        let mut context = self.context();
        self.module.dispute_sweep(&mut context).await.unwrap();
    }

    pub(crate) fn number(&self, question: &str) -> String {
        self.db.ask(question)
    }
}

// Verifies: SUP-060, SUP-062.
#[tokio::test]
async fn only_an_own_movement_of_a_fitting_kind_within_the_window_is_disputed() {
    let world = World::new().await;
    not_found(world.open(CUSTOMER, 1, 2, "twice").await);
    not_found(world.open(STRANGER, 2, 1, "twice").await);
    for kind in ["not_delivered", "nonsense"] {
        own(
            world.open(CUSTOMER, 3, 1, kind).await,
            SupportError::KindNotApplicable,
        );
    }
    let made = world.stub.state().dispute.movement.created_at;
    world.stub.state().dispute.movement.created_at =
        Instant::parse("2026-09-01T00:00:00.000Z").unwrap();
    own(
        world.open(CUSTOMER, 4, 1, "twice").await,
        SupportError::DisputeTooLate,
    );
    world.stub.state().dispute.movement.created_at = made;
    world.stub.state().dispute.movement.pending = true;
    own(
        world.open(CUSTOMER, 5, 1, "twice").await,
        SupportError::OutcomeStillUnknown,
    );
    assert_eq!(world.number("SELECT count(*) FROM support.dispute"), "0");
}

// Verifies: SUP-061, SUP-062.
// Example: SUP-061/a.
#[tokio::test(flavor = "multi_thread")]
async fn one_movement_has_one_open_dispute_also_for_two_at_once() {
    let world = World::new().await;
    world.stub.state().dispute.movement.other_party = None;
    let (one, two) = tokio::join!(
        world.open(CUSTOMER, 1, 1, "twice"),
        world.open(CUSTOMER, 2, 1, "wrong_amount")
    );
    let (made, refused) = if one.is_ok() { (one, two) } else { (two, one) };
    let id = made.unwrap().dispute_id;
    not_found(world.read_dispute(STRANGER, id).await);
    own(refused, SupportError::DisputeAlreadyOpen);
    assert_eq!(world.number("SELECT count(*) FROM support.dispute"), "1");
    let change = |set: &str| world.refusal(&format!("UPDATE support.dispute SET {set}"));
    for set in [
        "due_at = due_at + interval '1 day'",
        "movement_at = now()",
        "amount = 6000",
        "state = 'decided', step_by = 'x'",
        "result = 'reversal'",
    ] {
        let why = change(set);
        assert!(why.contains("WC003"), "{set}: {why}");
    }
    let why = world.refusal("INSERT INTO support.dispute (id) VALUES (gen_random_uuid())");
    assert!(why.contains("42501"), "{why}");
    // The window also stands in the database, for who calls the function itself.
    let late = "SELECT support.open_dispute(to_jsonb(d) || jsonb_build_object(
            'id', gen_random_uuid(), 'movement_id', gen_random_uuid(), 'number', '01234567890',
            'movement_at', now() - interval '61 days'), 5) FROM support.dispute AS d";
    let why = world.refusal(late);
    assert!(why.contains("within its window"), "{why}");
}

// Verifies: SUP-064.
#[tokio::test]
async fn stuck_steps_never_hold_up_new_ones() {
    let world = World::new().await;
    world.stub.state().dispute.protect_up = false;
    world.open(CUSTOMER, 1, 1, "not_me").await.unwrap();
    world.set(
        "dispute_outbox",
        "INSERT INTO support.dispute_outbox (dispute_id, kind, code, cause_id)
         SELECT d.id, 'protect', 'report_to_trust', d.cause_id FROM support.dispute AS d,
             generate_series(1, 120)",
    );
    world.work().await;
    world.open(CUSTOMER, 2, 3, "not_me").await.unwrap();
    world.stub.state().dispute.protected.clear();
    world.work().await;
    let waiting = "SELECT count(*) FROM support.dispute_outbox
        WHERE delivered_at IS NULL AND tried_at IS NULL AND kind = 'protect'";
    assert_eq!(world.number(waiting), "0");
}

// Verifies: SUP-063, SUP-064, SUP-085.
#[tokio::test]
async fn evidence_is_collected_and_a_failed_step_is_repeated_without_stopping() {
    let world = World::new().await;
    world.stub.state().dispute.protect_up = false;
    world.stub.state().dispute.evidence_up = false;
    let made = world.open(CUSTOMER, 1, 1, "not_me").await.unwrap();
    assert_eq!(made.state, SupportDisputeState::Open);
    world.work().await;
    // Unknown evidence is not an empty one: the dispute waits for it.
    assert_eq!(
        world.number("SELECT state FROM support.dispute"),
        "collecting"
    );
    world.stub.state().dispute.evidence_up = true;
    world.work().await;
    world.work().await;
    assert_eq!(
        world.number("SELECT state FROM support.dispute"),
        "deciding"
    );
    let kept = "SELECT concat_ws(' ', count(*), min(kind), min(source), min(reference))
        FROM support.dispute_evidence";
    assert_eq!(world.number(kept), "1 approval identity apr-1");
    let why = world.refusal("UPDATE support.dispute_evidence SET reference = 'x'");
    assert!(why.contains("42501"), "{why}");
    let queued = "SELECT count(*) FROM support.dispute_outbox WHERE code = 'protection_failed'";
    assert_eq!(world.number(queued), "1");
    world.stub.state().dispute.protect_up = true;
    world.work().await;
    let steps = world.stub.state().dispute.protected.clone();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].step, code("report_to_trust"));
    let items = world.stub.state().items.clone();
    assert!(items.iter().any(|i| i.reason_code == code("dispute_opened")
        && i.kind.code() == "disputes"
        && i.deadline_at.is_some()));
}

// Verifies: SUP-065.
#[tokio::test]
async fn a_provisional_credit_needs_two_persons_and_is_booked_once() {
    let world = World::new().await;
    let id = world
        .open(CUSTOMER, 1, 1, "not_me")
        .await
        .unwrap()
        .dispute_id;
    world.set(
        "dispute",
        "UPDATE support.dispute SET credit_ask_at = NULL, credit_due_at = NULL",
    );
    let above = world.book(CLERK, id, 5001).await;
    assert!(above.is_err());
    world.stub.state().dispute.owner = None;
    let asked = world.book(CLERK, id, 5000).await;
    assert!(matches!(asked, Ok(Compensation::Waiting)), "{asked:?}");
    world.stub.state().dispute.owner = Some(true);
    for _ in 0..2 {
        let paid = world.book(CLERK, id, 5000).await;
        assert!(matches!(paid, Ok(Compensation::Paid(_))), "{paid:?}");
    }
    world.work().await;
    assert_eq!(world.stub.state().dispute.booked.len(), 1);
    // The same person does not approve what they asked, also by a direct write.
    let why =
        world.refusal("UPDATE support.dispute_money SET approved_by = asked_by, state = 'asked'");
    assert!(why.contains("WC003"), "{why}");
    let again = "INSERT INTO support.dispute_money (dispute_id, act, round, amount)
        SELECT id, 'dispute_credit', 0, 1 FROM support.dispute";
    let why = world.refusal(again);
    assert!(why.contains("no credit by rule"), "{why}");
}

// Verifies: SUP-091.
// Example: SUP-091/a.
#[tokio::test]
async fn an_undecided_dispute_is_credited_by_rule_and_the_rest_asked_of_staff() {
    let world = World::new().await;
    // The period of ten business days from the first of December has passed.
    world.open(CUSTOMER, 1, 1, "not_me").await.unwrap();
    world.work().await;
    world.work().await;
    let money = "SELECT string_agg(concat_ws(' ', act, amount, state), ',')
        FROM support.dispute_money";
    assert_eq!(world.number(money), "dispute_credit 3000 done");
    assert_eq!(
        world.number("SELECT state FROM support.dispute"),
        "deciding"
    );
    let alerts = world.stub.state().alerts.clone();
    assert!(
        alerts.contains(&support::Alert::CreditLate(1)),
        "{alerts:?}"
    );
    let items = world.stub.state().items.clone();
    let above = code("credit_above_limit");
    assert!(items.iter().any(|i| i.reason_code == above));
}

fn row_of_dispute(n: u8) -> String {
    let id = format!("dsp_01m8qedc00e00800000000000{n}");
    uuid_of(DisputeId::parse(&id).unwrap().to_bytes())
}

/// A dispute that is collecting evidence, with the dates of the samples.
fn seed(world: &World, n: u8, movement: u8, owner: &str, other: Option<&str>) {
    let number = if n == 1 {
        "K7F3Q9M2XC1".to_owned()
    } else {
        format!("K7F3Q9M2XA{n}")
    };
    let other = other.map_or_else(|| "NULL".to_owned(), |o| format!("'{}'", party(o)));
    world.set(
        "dispute",
        &format!(
            "INSERT INTO support.dispute (id, number, owner, party_id, movement_id,
                 other_party_id, source, kind, amount, currency, movement_at, window_days,
                 longest_days, business_days, state, opened_at, created_at, due_at, other_time,
                 after_report, at_agent, round, queue_item, step_by, cause_id)
             VALUES ('{}', '{number}', '{owner}', '{}', '{}', {other}, 'customer', 'twice', 5000,
                 'XAF', now(), 60, 10, true, 'collecting', '{T}', now(),
                 '2026-12-15T17:00:00Z', interval '48 hours', false, false, 0, 'dsp:{n}', 'x',
                 gen_random_uuid())",
            row_of_dispute(n),
            party(owner),
            uuid_of(mov(movement).to_bytes()),
        ),
    );
}

/// The disputes and movements that the samples of the interface name.
pub(crate) fn stage(world: &World, given: &str) {
    seed(world, 1, 1, PERSON, None);
    seed(world, 2, 2, OTHER, None);
    seed(world, 3, 3, PERSON, None);
    let mut state = world.stub.state();
    let movement = &mut state.dispute.movement;
    match given {
        "the kind does not fit the movement" => movement.kinds.clear(),
        "the movement is older than the window" => {
            movement.created_at = Instant::parse("2026-01-01T00:00:00.000Z").unwrap();
        }
        "the outcome of the movement is unknown" => movement.pending = true,
        _ => {}
    }
}

/// What an operation needs before the first sample of it.
pub(crate) fn before(world: &World, operation: &str, given: &str) {
    // The samples of the lists show a complaint alone.
    if operation.starts_with("List") {
        world.set("dispute", "DELETE FROM support.dispute");
    }
    if let Some(change) = ready_for(operation, given) {
        let first = row_of_dispute(1);
        let change = format!("UPDATE support.dispute SET {change} WHERE id = '{first}'");
        world.set("dispute", &change);
    }
    if operation == "OpenDispute" && given != "a dispute is open" {
        world.set(
            "dispute",
            "UPDATE support.dispute SET state = 'closed', result = 'withdrawn',
                 closed_at = now() WHERE state <> 'closed'",
        );
    }
}

/// How the first dispute must stand for the samples of an operation.
fn ready_for(operation: &str, given: &str) -> Option<String> {
    let (person, other) = (party(PERSON), party(OTHER));
    Some(match operation {
        "AnswerDispute" if given != "the object of somebody else" => format!(
            "state = 'waiting_other_side', owner = '{OTHER}', party_id = '{other}',
             other_party_id = '{person}', other_due_at = now() + interval '1 day'"
        ),
        "AppealDispute" => {
            let ago = if given == "the appeal window has passed" {
                31
            } else {
                0
            };
            format!(
                "state = 'decided', result = 'refused', result_amount = 0, reason_code = 'x',
                 decided_by = 'stf_x', decided_second = 'stf_y', decided_at = now() - interval '{ago} days',
                 appeal_window = interval '30 days', round = 1"
            )
        }
        "DecideDispute" if given == "above the limit" => {
            "state = 'deciding', amount = 500000000".to_owned()
        }
        "DecideDispute" => "state = 'deciding'".to_owned(),
        "BookProvisionalCredit" => "provisional_max = 100000".to_owned(),
        _ => return None,
    })
}

// Verifies: SUP-091, SUP-060.
#[tokio::test]
async fn the_country_pack_names_errors_and_only_trust_names_a_person() {
    let world = World::new().await;
    let listed = vec![code("twice")];
    world.stub.state().settings.disputes.institution_errors = listed;
    world.open(CUSTOMER, 1, 1, "twice").await.unwrap();
    let credit = "SELECT count(*) FROM support.dispute WHERE credit_due_at IS NOT NULL";
    assert_eq!(world.number(credit), "1");

    let by_trust = (Caller::System, false);
    let ask = |party: Option<&str>| {
        let mut body = serde_json::json!({ "movementId": mov(3).to_string(), "kind": "twice" });
        if let Some(party) = party {
            body["partyId"] = party.into();
        }
        request::<op::OpenDispute>(&body)
    };
    let invalid = general(GeneralError::InvalidRequest { field: "partyId" });
    for (who, party, key) in [(CUSTOMER, Some(PERSON), 2), (by_trust, None, 3)] {
        let asked = ask(party);
        let done = write!(world, OpenDispute, open_dispute, who, key, asked);
        refused(done.map(drop), &invalid);
    }
    let asked = ask(Some(PERSON));
    let made = write!(world, OpenDispute, open_dispute, by_trust, 4, asked);
    assert_eq!(made.unwrap().dispute.party_id.to_string(), PERSON);
}

// Verifies: ARC-062.
#[tokio::test]
async fn a_foreign_and_an_unknown_case_are_refused_alike() {
    let world = World::new().await;
    let made = world.start(CUSTOMER, 1, "help").await.unwrap();
    let complaint = world.for_customer(2, PERSON).await;
    complaint.unwrap();
    seed(&world, 1, 1, PERSON, None);
    let id = |table: &str| {
        let question = format!("SELECT replace(id::text, '-', '') FROM support.{table}");
        u128::from_str_radix(&world.number(&question), 16).unwrap()
    };
    let count = "SELECT count(*) FROM support.kit_outbox";
    let before = world.number(count);
    let complaint = id("complaint");
    let dispute = id("dispute");
    let mut told = Vec::new();
    for change in [0, 1] {
        let complaint = ComplaintId::from_bytes((complaint ^ change).to_be_bytes()).unwrap();
        let dispute = DisputeId::from_bytes((dispute ^ change).to_be_bytes()).unwrap();
        let mut conversation = made.conversation.conversation_id.to_string();
        if change == 1 {
            let last = conversation.pop();
            conversation.push(if last == Some('0') { '1' } else { '0' });
        }
        let asked = request::<op::GetConversation>(&json!({"conversationId": conversation}));
        let admitted = admit::<op::GetConversation>(STRANGER, 3);
        let mut context = world.context();
        let seen = world
            .module
            .get_conversation(&mut context, &admitted, asked);
        told.push([
            format!("{:?}", seen.await.unwrap_err()),
            format!("{:?}", world.read_complaint(STRANGER, complaint).await),
            format!("{:?}", world.read_dispute(STRANGER, dispute).await),
        ]);
    }
    assert!(told.iter().flatten().all(|one| !one.starts_with("Ok")));
    assert_eq!(told.first(), told.last());
    assert_eq!(world.number(count), before);
}

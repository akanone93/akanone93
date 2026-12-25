// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The abilities of staff (ADR W-0022), attacked: without the right or the reason, on the own
//! case, with one person for two, above the limit, on a file that has not passed the check.

use core::sync::atomic::{AtomicU32, Ordering};

use kit_contract::testing::Ask;
use kit_contract::{
    Admitted, Approval, Call, Caller, Code, Declared, Halt, PersonalText, Principal, Refusal,
    Signed, UuidText,
};
use kit_db::Cause;
use kit_ids::{CellId, ComplaintId, DisputeId, Instant, StaffId};
use kit_money::Money;
use serde_json::json;
use support::{Compensation, SupportApi, SupportComplaintState, SupportError, op};

use crate::disputes::xaf;
use crate::world::Stop;
use crate::world::{CLERK, CUSTOMER, PERSON, World, request};

const STAFF_ONE: &str = "stf_01jv000000e00800000000000b";
const STAFF_TWO: &str = "stf_01jv000000e00800000000000h";

/// One write of the module in a transaction, as the request layer makes it.
macro_rules! act {
    ($world:expr, $admitted:expr, $method:ident, $request:expr) => {{
        let (admitted, request) = ($admitted, $request);
        let mut context = $world.context();
        let api = &$world.module;
        context
            .transaction_boxed(Cause::operation("support.Test"), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(
                    async move { api.$method(tx, admitted, request).await.map_err(Stop::from) },
                )
            })
            .await
            .map_err(Stop::refusal)
    }};
}

type Done<T> = core::result::Result<T, Refusal<SupportError>>;

fn unhalted(halt: Halt<SupportError>) -> Refusal<SupportError> {
    match halt {
        Halt::Module(error) => Refusal::Module(error),
        Halt::Passed(refused) => Refusal::Passed(refused),
        Halt::Unknown(unknown) => panic!("unknown: {unknown:?}"),
    }
}

fn key(number: u32) -> UuidText {
    UuidText::parse(&format!("00000000-0000-4000-8000-{number:012}")).unwrap()
}

/// The key of a new intention.
fn fresh() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1000);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A member of staff with what is shown: the right, a second person and a reason.
#[expect(
    clippy::disallowed_methods,
    reason = "the test stands for the request layer, also where it shows too little"
)]
fn shown<O: Declared>(
    right: Option<&str>,
    second: Option<&str>,
    reason: Option<&str>,
    number: u32,
) -> Option<Admitted<O>> {
    let id = |text| StaffId::parse(text).unwrap();
    let rights = right.map(|r| Code::parse(r).unwrap());
    let mut signed = Signed::proven(id(STAFF_ONE), rights);
    if let Some(second) = second {
        signed = signed.proven_twice(id(second))?;
    }
    if let Some(reason) = reason {
        signed = signed.with_reason(PersonalText::new(reason.to_owned()));
    }
    let place = CellId::parse("cel_01m8qedc00e008000000000001").unwrap();
    let when = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(Principal::staff(place, signed), when).with_key(key(number));
    Admitted::check(&call).ok()
}

/// The signature of one person with the right and a reason, or of two where `twice`.
fn signed<O: Declared>(right: &str, twice: bool, number: u32) -> Admitted<O> {
    let second = twice.then_some(STAFF_TWO);
    shown(
        Some(right),
        second,
        Some("asked for by the customer"),
        number,
    )
    .unwrap()
}

impl World {
    pub(crate) async fn compensate(
        &self,
        id: ComplaintId,
        who: (Caller, bool),
        minor: i64,
    ) -> Done<Compensation> {
        self.compensate_keyed(id, who, minor, fresh()).await
    }

    pub(crate) async fn compensate_keyed(
        &self,
        id: ComplaintId,
        who: (Caller, bool),
        minor: i64,
        number: u32,
    ) -> Done<Compensation> {
        let operation = op::Compensate::OPERATION;
        let mut ask = Ask::new(operation, Caller::Staff).unwrap();
        if who.1 {
            ask = ask.another();
        }
        let ask = ask.showing(&[Approval::FourEyes, Approval::Reason]);
        let call = ask.call().unwrap().with_key(key(number));
        let admitted: Admitted<op::Compensate> = Admitted::check(&call).unwrap();
        let body = json!({"complaintId": id.to_string(),
            "amount": {"currencyCode": "USD", "minorUnits": minor.to_string()}});
        let asked = request::<op::Compensate>(&body);
        let mut ctx = self.context();
        let done = SupportApi::compensate(&self.module, &mut ctx, &admitted, asked).await;
        let done = done.map_err(unhalted)?;
        Ok(outcome(done.state.as_str(), done.movement_id))
    }

    pub(crate) async fn book(
        &self,
        who: (Caller, bool),
        id: DisputeId,
        minor: i64,
    ) -> Done<Compensation> {
        self.book_keyed(who, id, minor, fresh()).await
    }

    pub(crate) async fn book_keyed(
        &self,
        who: (Caller, bool),
        id: DisputeId,
        minor: i64,
        number: u32,
    ) -> Done<Compensation> {
        assert_eq!(who.0, Caller::Staff);
        let admitted = signed::<op::BookProvisionalCredit>("wallet.support.credit", true, number);
        self.book_as(&admitted, id, xaf(minor)).await
    }

    async fn book_as(
        &self,
        admitted: &Admitted<op::BookProvisionalCredit>,
        id: DisputeId,
        amount: Money,
    ) -> Done<Compensation> {
        let body = json!({"disputeId": id.to_string(), "amount": {
            "currencyCode": "XAF", "minorUnits": amount.minor_units().to_string()}});
        let asked = request::<op::BookProvisionalCredit>(&body);
        let mut ctx = self.context();
        let done = self
            .module
            .book_provisional_credit(&mut ctx, admitted, asked)
            .await;
        let done = done.map_err(unhalted)?;
        Ok(outcome(done.state.as_str(), done.movement_id))
    }

    /// A whole photo of the customer under the identifier `file`, as the check left it.
    pub(crate) async fn photo_as(&self, file: &str, scan: &str) {
        self.photo(70).await.unwrap();
        self.set(
            "attachment",
            &format!(
                "INSERT INTO support.attachment (id, conversation_id, upload_key, scan, media,
                     size, sha256, kind, scanned_sha256, completed_at, cause_id)
                 SELECT '{file}', conversation_id, gen_random_uuid(), '{scan}', media, size,
                     sha256, kind, sha256, now(), cause_id FROM support.attachment;
                 ALTER TABLE support.part DISABLE TRIGGER USER;
                 UPDATE support.part SET attachment_id = '{file}';
                 ALTER TABLE support.part ENABLE TRIGGER USER"
            ),
        );
    }

    fn records(&self) -> String {
        self.db.ask("SELECT count(*) FROM support.ability_record")
    }
}

fn outcome(state: &str, movement: Option<kit_ids::MovementId>) -> Compensation {
    match (state, movement) {
        ("paid", Some(movement)) => Compensation::Paid(movement),
        ("refused", None) => Compensation::Refused,
        ("waiting", None) => Compensation::Waiting,
        other => panic!("{other:?}"),
    }
}

/// Admitted only with the right of this operation, a reason and, where asked, a second person.
fn needs<O: Declared>(right: &str, twice: bool) {
    let second = twice.then_some(STAFF_TWO);
    let why = Some("why");
    assert!(shown::<O>(Some(right), second, why, 1).is_some(), "{right}");
    assert!(shown::<O>(None, second, why, 2).is_none(), "{right}");
    let other = Some("wallet.support.reply");
    assert!(shown::<O>(other, second, why, 3).is_none(), "{right}");
    assert!(
        shown::<O>(Some(right), second, None, 4).is_none(),
        "{right}"
    );
    if twice {
        assert!(shown::<O>(Some(right), None, why, 5).is_none(), "{right}");
        let same = Some(STAFF_ONE);
        assert!(shown::<O>(Some(right), same, why, 6).is_none(), "{right}");
    }
}

// Verifies: STF-015.
#[test]
fn the_right_the_reason_and_two_persons_are_needed() {
    needs::<op::BookProvisionalCredit>("wallet.support.credit", true);
    needs::<op::Compensate>("wallet.support.compensate", true);
    needs::<op::GetDisputeEvidence>("wallet.support.evidence", false);
    needs::<op::ClaimComplaint>("wallet.support.claim", false);
    needs::<op::AskComplaintQuestion>("wallet.support.question", false);
    needs::<op::NameConcernedStaff>("wallet.support.concerned", false);
    needs::<op::ReleaseFile>("wallet.support.files", false);
}

// Verifies: STF-015, SUP-048, SUP-062.
#[tokio::test]
async fn nothing_on_the_own_case_above_the_role_or_without_a_record() {
    let world = World::new().await;
    let made = world.open(CUSTOMER, 1, 1, "not_me").await.unwrap();
    let id = made.dispute_id;
    let credit = signed::<op::BookProvisionalCredit>("wallet.support.credit", true, 2);
    for limit in [None, Some(99)] {
        world.stub.state().role_limit = limit;
        assert!(world.book_as(&credit, id, xaf(100)).await.is_err());
    }
    world.stub.state().role_limit = Some(100);
    for conflicted in [Some(true), None] {
        world.stub.state().conflicted = conflicted;
        assert!(world.book_as(&credit, id, xaf(100)).await.is_err());
    }
    assert_eq!(world.records(), "0", "a refused act did nothing");
    world.stub.state().conflicted = Some(false);

    // Every reading is a record, also the second with the same key.
    let see = signed::<op::GetDisputeEvidence>("wallet.support.evidence", false, 3);
    for expected in ["1", "2"] {
        let body = json!({ "disputeId": id.to_string() });
        let asked = request::<op::GetDisputeEvidence>(&body);
        let mut ctx = world.context();
        let done = world
            .module
            .get_dispute_evidence(&mut ctx, &see, asked)
            .await;
        done.unwrap();
        assert_eq!(world.records(), expected);
    }
    for change in [
        "UPDATE support.ability_record SET staff = 'stf_x'",
        "DELETE FROM support.ability_record",
    ] {
        let why = world.refusal(change);
        assert!(
            why.contains("permission denied") || why.contains("WC"),
            "{why}"
        );
    }
}

// Verifies: STF-015, SUP-049, SUP-044.
#[tokio::test]
async fn a_complaint_is_claimed_asked_about_and_names_who_it_concerns() {
    let world = World::new().await;
    let id = world.complaint().await;
    let body = json!({ "complaintId": id.to_string() });
    let claim = || signed::<op::ClaimComplaint>("wallet.support.claim", false, 2);
    for conflicted in [Some(true), None] {
        world.stub.state().conflicted = conflicted;
        let asked = request::<op::ClaimComplaint>(&body);
        assert!(act!(world, claim(), claim_complaint, asked).is_err());
    }
    world.stub.state().conflicted = Some(false);
    world.stub.state().role_limit = Some(4);
    assert!(
        world.compensate(id, CLERK, 5).await.is_err(),
        "above the role"
    );
    assert_eq!(world.records(), "0", "a refused act did nothing");
    let asked = request::<op::ClaimComplaint>(&body);
    let done = act!(world, claim(), claim_complaint, asked);
    assert_eq!(done.unwrap().state, SupportComplaintState::InProgress);
    let question = signed::<op::AskComplaintQuestion>("wallet.support.question", false, 3);
    let mut body = body.clone();
    body["question"] = "Which day was it?".into();
    let asked = request::<op::AskComplaintQuestion>(&body);
    let done = act!(world, question, ask_complaint_question, asked);
    assert_eq!(done.unwrap().state, SupportComplaintState::WaitingCustomer);
    let name = |staff: &str, key| {
        let admitted = signed::<op::NameConcernedStaff>("wallet.support.concerned", false, key);
        let body = json!({"complaintId": id.to_string(), "staffId": staff});
        (admitted, request::<op::NameConcernedStaff>(&body))
    };
    let (admitted, asked) = name(STAFF_ONE, 4);
    let own = act!(world, admitted, name_concerned_staff, asked);
    assert!(own.is_err(), "nobody names themselves");
    let (admitted, asked) = name(STAFF_TWO, 5);
    act!(world, admitted, name_concerned_staff, asked).unwrap();
    assert_eq!(world.column("about_staff"), STAFF_TWO);
    let why = world.refusal(
        "INSERT INTO support.ability_record (id, ability, staff, subject, party_id, reason)
         SELECT gen_random_uuid(), 'claim_complaint', about_staff, id, party_id, 'x'
         FROM support.complaint",
    );
    assert!(why.contains("who is concerned"), "{why}");
}

// Verifies: STF-015, SUP-015.
#[tokio::test]
async fn a_file_leaves_only_after_the_check_and_each_time_recorded() {
    let world = World::new().await;
    let file = "00000000-0000-4000-8000-00000000f11e";
    let admitted = signed::<op::ReleaseFile>("wallet.support.files", false, 2);
    let release = async || {
        let body = json!({"attachmentId": file, "position": 0});
        let asked = request::<op::ReleaseFile>(&body);
        let mut ctx = world.context();
        world.module.release_file(&mut ctx, &admitted, asked).await
    };
    assert!(release().await.is_err(), "no such file");
    world.conversation('1', PERSON);
    world.photo_as(file, "rejected").await;
    let refused = release().await;
    assert!(matches!(
        refused,
        Err(Refusal::Module(SupportError::FileNotAccepted))
    ));
    assert_eq!(world.records(), "0");
    world.set(
        "attachment",
        &format!("UPDATE support.attachment SET scan = 'clean' WHERE id = '{file}'"),
    );
    world.stub.state().conflicted = Some(true);
    assert!(release().await.is_err(), "a relative of the customer");
    assert_eq!(world.records(), "0");
    world.stub.state().conflicted = Some(false);
    for expected in ["1", "2"] {
        assert_eq!(release().await.unwrap().parts, 1);
        assert_eq!(world.records(), expected, "each reading is recorded");
    }
}

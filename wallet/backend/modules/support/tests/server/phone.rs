// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls, attacked: who claims to be somebody with a code that proves nothing, a confirmation
//! by another person, twice or late, and a member of staff without a call.

use kit_errors::GeneralError;
use serde_json::json;
use support::{Alert, SupportConfirmationState, SupportError, op};

use crate::calls::{general, not_found, own, refused};
use crate::world::{CLERK, CLERK_TWO, CUSTOMER, PERSON, STRANGER, World, request};

const AGED: &str = "UPDATE support.call SET code_until = now() - interval '1 s',
    confirm_until = now() - interval '1 s'";

// Verifies: SUP-030, SUP-031. Example: SUP-031/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_proves_once_and_wrong_ones_are_recorded_and_alerted() {
    let world = World::new().await;
    let first = world.start_call(1, "cards").await.unwrap();
    let code = world.start_call(2, "payments").await.unwrap();
    // The newer code ends the older one.
    own(
        world.check(3, first.call_code.as_str()).await,
        SupportError::CallCodeInvalid,
    );
    let code = code.call_code.as_str().to_owned();
    let (a, b) = tokio::join!(world.check(4, &code), world.check(5, &code));
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert_eq!(world.stub.state().alerts, []);
    assert!(world.check(6, &code).await.is_err());
    let recorded = world.db.ask("SELECT count(*) FROM support.call_attempt");
    assert_eq!(recorded, "3");
    let staff = world
        .db
        .ask("SELECT staff FROM support.call_attempt LIMIT 1");
    let staff = kit_ids::StaffId::parse(&staff).unwrap();
    assert_eq!(world.stub.state().alerts, [Alert::WrongCallCodes(staff, 3)]);
    // An old code proves nobody.
    let old = world.start_call(7, "cards").await.unwrap();
    world.set("call", AGED);
    own(
        world.check(8, old.call_code.as_str()).await,
        SupportError::CallCodeInvalid,
    );
    // Nor does a right code help staff with their own case.
    let other = world.start_call(9, "cards").await.unwrap();
    world.stub.state().conflicted = Some(true);
    not_found(world.check(10, other.call_code.as_str()).await);
}

// Verifies: SUP-032.
#[tokio::test]
async fn a_confirmation_is_asked_only_in_a_call_and_answered_once_in_time() {
    let world = World::new().await;
    let started = world.start_call(1, "cards").await.unwrap();
    let call = started.call_id.to_string();
    // No call before the code was checked, and none of another member of staff.
    not_found(world.ask(CLERK, 2, &call).await);
    world.check(3, started.call_code.as_str()).await.unwrap();
    not_found(world.ask(CLERK_TWO, 4, &call).await);
    let asked = world.ask(CLERK, 5, &call).await.unwrap();
    let id = asked.confirmation_id.to_string();
    refused(
        world.ask(CLERK, 6, &call).await,
        &general(GeneralError::InvalidRequest { field: "call_id" }),
    );
    let state = world.call_state().await.unwrap();
    assert_eq!(state.confirmation, SupportConfirmationState::Asked);
    assert!(!state.institution_calling);
    not_found(world.answer(STRANGER, 7, &id, true).await);
    let said = world.answer(CUSTOMER, 8, &id, true).await.unwrap();
    assert_eq!(said.state, SupportConfirmationState::Confirmed);
    refused(
        world.answer(CUSTOMER, 9, &id, false).await,
        &general(GeneralError::InvalidRequest {
            field: "confirmation_id",
        }),
    );
    // After its time, also before the sweep and afterwards.
    let next = world.start_call(10, "cards").await.unwrap();
    world.check(11, next.call_code.as_str()).await.unwrap();
    let asked = world.ask(CLERK, 12, &next.call_id.to_string()).await;
    let id = asked.unwrap().confirmation_id.to_string();
    world.set(
        "call",
        "UPDATE support.call SET confirm_until = now() WHERE confirmation = 'asked'",
    );
    let late = world.answer(CUSTOMER, 13, &id, true).await;
    own(late, SupportError::ConfirmationExpired);
    world.module.sweep(&mut world.context()).await.unwrap();
    own(
        world.answer(CUSTOMER, 14, &id, true).await,
        SupportError::ConfirmationExpired,
    );
    let found = world.refusal(
        "UPDATE support.call SET confirmation = 'confirmed', approval_id = gen_random_uuid()
         WHERE confirmation = 'expired'",
    );
    assert!(found.contains("answered once and in time"), "{found}");
    let found = world.refusal("UPDATE support.call SET used_at = NULL");
    assert!(found.contains("what a call is stays"), "{found}");
}

// Verifies: SUP-033. Example: SUP-033/a.
#[tokio::test]
async fn the_institution_is_calling_only_while_a_registered_call_is_open() {
    let world = World::new().await;
    assert!(!world.call_state().await.unwrap().institution_calling);
    world.stub.state().conflicted = None;
    assert!(world.verify(CLERK, 1).await.is_err());
    world.stub.state().conflicted = Some(false);
    let call = world.verify(CLERK, 2).await.unwrap();
    let state = world.call_state().await.unwrap();
    assert!(state.institution_calling);
    assert_eq!(state.calling_until, Some(call.expires_at));
    world.set(
        "call",
        "UPDATE support.call SET open_until = now() - interval '1 s'",
    );
    assert!(!world.call_state().await.unwrap().institution_calling);
    not_found(world.ask(CLERK, 3, &call.call_id.to_string()).await);
    let found = world.refusal(&format!(
        "INSERT INTO support.call (id, party_id, direction, topic, staff_id, open_until)
         VALUES (gen_random_uuid(), '{}', 'out', 'x', 'stf_1', now() + interval '2 hours')",
        crate::world::party(PERSON)
    ));
    assert!(found.contains("half an hour at most"), "{found}");
}

// Verifies: SUP-034.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_call_back_replaces_the_first_and_an_unserved_one_is_missed() {
    let world = World::new().await;
    let (from, to) = ("2026-12-01T09:15:04.120Z", "2026-12-01T12:00:00.000Z");
    let night = "2026-12-01T22:00:00.000Z";
    own(
        world.callback(1, from, night).await,
        SupportError::OutsideHours,
    );
    let (a, b) = tokio::join!(world.callback(2, from, to), world.callback(3, from, to));
    assert!(a.is_ok() && b.is_ok());
    let open = "SELECT count(*) FROM support.callback WHERE state = 'requested'";
    assert_eq!(world.db.ask(open), "1");
    world.module.sweep(&mut world.context()).await.unwrap();
    world.module.sweep(&mut world.context()).await.unwrap();
    assert_eq!(world.stub.state().callbacks.len(), 1);
    world.set(
        "callback",
        "UPDATE support.callback SET wanted_from = wanted_from - interval '10 years',
             wanted_to = wanted_to - interval '10 years' WHERE state = 'requested'",
    );
    world.module.sweep(&mut world.context()).await.unwrap();
    let missed = "SELECT priority FROM support.callback WHERE state = 'missed'";
    assert_eq!(world.db.ask(missed), "high");
    assert_eq!(world.stub.state().alerts, [Alert::CallbacksMissed(1)]);
    let told = "SELECT count(*) FROM support.kit_outbox";
    assert_eq!(world.db.ask(told), "1");
}

impl World {
    pub(crate) async fn start_call(
        &self,
        key: u8,
        topic: &str,
    ) -> crate::world::Result<support::StartCallResponse> {
        let request = request::<op::StartCall>(&json!({ "topic": topic }));
        crate::world::write!(self, StartCall, start_call, CUSTOMER, key, request)
    }

    pub(crate) async fn check(
        &self,
        key: u8,
        code: &str,
    ) -> crate::world::Result<support::CheckCallCodeResponse> {
        let admitted = crate::world::admit::<op::CheckCallCode>(CLERK, key);
        let request = request::<op::CheckCallCode>(&json!({ "callCode": code }));
        let mut context = self.context();
        let found =
            support::SupportApi::check_call_code(&self.module, &mut context, &admitted, request)
                .await;
        found.map_err(|halt| match halt {
            kit_contract::Halt::Module(error) => kit_contract::Refusal::Module(error),
            kit_contract::Halt::Passed(refused) => kit_contract::Refusal::Passed(refused),
            kit_contract::Halt::Unknown(unknown) => panic!("unknown: {unknown:?}"),
        })
    }

    async fn ask(
        &self,
        who: (kit_contract::Caller, bool),
        key: u8,
        call: &str,
    ) -> crate::world::Result<support::AskCallConfirmationResponse> {
        let request = request::<op::AskCallConfirmation>(&json!({ "callId": call }));
        crate::world::write!(
            self,
            AskCallConfirmation,
            ask_call_confirmation,
            who,
            key,
            request
        )
    }

    async fn answer(
        &self,
        who: (kit_contract::Caller, bool),
        key: u8,
        id: &str,
        confirmed: bool,
    ) -> crate::world::Result<support::AnswerCallConfirmationResponse> {
        let request = request::<op::AnswerCallConfirmation>(&json!({
            "confirmationId": id, "confirmed": confirmed,
        }));
        crate::world::write!(
            self,
            AnswerCallConfirmation,
            answer_call_confirmation,
            who,
            key,
            request
        )
    }

    async fn verify(
        &self,
        who: (kit_contract::Caller, bool),
        key: u8,
    ) -> crate::world::Result<support::VerifyCallerResponse> {
        let request = request::<op::VerifyCaller>(&json!({
            "partyId": PERSON, "reasonCode": "asked",
        }));
        crate::world::write!(self, VerifyCaller, verify_caller, who, key, request)
    }

    async fn call_state(&self) -> crate::world::Result<support::GetCallStateResponse> {
        let admitted = crate::world::admit::<op::GetCallState>(CUSTOMER, 92);
        let request = request::<op::GetCallState>(&json!({}));
        let mut context = self.context();
        support::SupportApi::get_call_state(&self.module, &mut context, &admitted, request).await
    }

    async fn callback(
        &self,
        key: u8,
        from: &str,
        to: &str,
    ) -> crate::world::Result<support::RequestCallbackResponse> {
        let request = request::<op::RequestCallback>(&json!({
            "wantedFrom": from, "wantedTo": to, "topic": "cards",
        }));
        crate::world::write!(
            self,
            RequestCallback,
            request_callback,
            CUSTOMER,
            key,
            request
        )
    }
}

impl World {
    async fn release(&self, who: (kit_contract::Caller, bool), key: u8, staff: &str) -> Released {
        let asked = json!({ "staffId": staff, "reasonCode": "spoken_to" });
        let asked = request::<op::ReleaseCallCheck>(&asked);
        crate::world::write!(self, ReleaseCallCheck, release_call_check, who, key, asked).map(drop)
    }
}

type Released = crate::world::Result<()>;

// Verifies: SUP-031.
#[tokio::test(flavor = "multi_thread")]
async fn five_wrong_codes_refuse_until_a_lead_has_looked_also_on_two_connections() {
    let world = World::new().await;
    let code = world.start_call(1, "cards").await.unwrap().call_code;
    let code = code.as_str().to_owned();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for key in 2..6 {
        own(world.check(key, wrong).await, SupportError::CallCodeInvalid);
    }
    let (a, b) = tokio::join!(world.check(6, wrong), world.check(7, wrong));
    let shown = [a, b].map(|r| format!("{:?}", r.unwrap_err()));
    assert_ne!(shown[0], shown[1], "one guesses, one waits: {shown:?}");
    let recorded = "SELECT count(*) FROM support.call_attempt";
    assert_eq!(world.db.ask(recorded), "5");
    let blocked = general(GeneralError::NotAllowed);
    // The right code proves nothing for this member of staff, also by a direct write.
    refused(world.check(8, &code).await, &blocked);
    let by_hand = "UPDATE support.call SET used_at = now(), open_until = now(),
        staff_id = (SELECT staff FROM support.code_block)";
    let why = world.refusal(by_hand);
    assert!(why.contains("waits for a team lead"), "{why}");
    let looked = "UPDATE support.code_block SET looked_by = staff, looked_at = now(),
        reason = 'x'";
    let why = world.refusal(looked);
    assert!(why.contains("23514"), "{why}");

    let waiting = world.db.ask("SELECT staff FROM support.code_block");
    refused(world.release(CLERK, 9, &waiting).await, &blocked);
    world.release(CLERK_TWO, 10, &waiting).await.unwrap();
    not_found(world.release(CLERK_TWO, 11, &waiting).await);
    world.check(12, &code).await.unwrap();
    // The count starts anew.
    for key in 13..17 {
        own(world.check(key, wrong).await, SupportError::CallCodeInvalid);
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM support.code_block"), "1");
}

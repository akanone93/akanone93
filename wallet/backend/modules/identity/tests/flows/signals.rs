// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signals of what was refused (§15): one for each cause, in the history of the person,
//! with no number and no secret.

use identity::{IdentitySignalKind as Kind, Settings, Sim};
use kit_ids::{Instant, SessionId};
use pin_fake::PinFake;
use proofs::Keys;

use crate::codes::{by_number, send};
use crate::newphone::count;
use crate::phone::{Phone, base64, begin, complete, content, row_id, trusted};
use crate::pin::{ENVELOPE, sealed};
use crate::recovery::events;
use crate::recovery_done::{complete as finish_recovery, entries, ready};
use crate::recovery_pin::{Recovering, SetAnswer, recovering};
use crate::world::{DEVICE, PARTY, World, shown};

/// The signals of one kind that name this person.
fn noted<P: Send + Sync>(world: &World<P>, kind: &str) -> String {
    let person = row_id(PARTY);
    world.db.ask(&format!(
        "SELECT count(*) FROM identity.signal WHERE kind = '{kind}' AND party_id = '{person}'"
    ))
}

/// A script of the PIN service that refuses the sealed PIN of this sign-in with this code.
fn refusing(phone: &Phone, (session, until): (SessionId, Instant), code: &str) -> String {
    let (content, shown) = (content(session, until), shown());
    format!(
        r#"[{{ "name": "refused", "operation": "CheckPin", "caller": "system",
        "request": {{"partyId": "{PARTY}", "purpose": "PIN_PURPOSE_SIGN_IN",
        "maker": {{"phone": {{"deviceId": "{DEVICE}", "phoneKey": "{}"}}}},
        "envelope": {{"envelope": "{}", "content": "{}", "shown": "{}"}}}},
        "refusal": {{"code": "{code}"}} }}]"#,
        phone.phone_key.thumbprint(),
        base64(ENVELOPE),
        base64(content.as_bytes()),
        base64(shown.as_bytes()),
    )
}

// Verifies: IDN-123.
#[tokio::test]
async fn a_locked_pin_and_a_refused_envelope_are_noted_once_for_each_cause() {
    for (code, kind) in [("WLT-1353", "pin_locked"), ("WLT-1356", "envelope_refused")] {
        let empty = World::new().await;
        let phone = trusted(&empty);
        let (session, until) = begin(&empty).await;
        let script = refusing(&phone, (session, until), code);
        let world = empty.again(
            PinFake::new(&script).unwrap(),
            Keys::new(Vec::new()).unwrap(),
        );
        for _ in 0..2 {
            let confirmation = sealed(&phone.phone_key, session, until);
            complete(&world, session, confirmation).await.unwrap_err();
        }
        assert_eq!(noted(&world, kind), "1", "{kind}");
        let told = if kind == "pin_locked" { "1" } else { "0" };
        assert_eq!(events(&world, "pinLocked"), told);
        let party = kit_ids::PartyId::parse(PARTY).unwrap();
        let staff = kit_contract::testing::admitted::<identity::op::ListSecurityEvents>;
        let admitted = staff(kit_contract::Caller::Staff).unwrap();
        let request = identity::ListSecurityEventsRequest {
            party_id: Some(party),
            page_size: None,
            page_token: None,
            from: None,
        };
        let mut context = world.context();
        let listed = world
            .sign_in
            .list_security_events(&mut context, &admitted, request)
            .await
            .unwrap();
        assert!(listed.events.iter().any(|e| Some(e.kind) == Kind::of(kind)));
    }
}

// Verifies: IDN-123, IDN-023.
#[tokio::test]
async fn a_refused_number_is_noted_once_and_without_the_number() {
    for (changed, kind) in [(true, "sim_changed"), (false, "sim_check_missing")] {
        let world = World::new().await;
        trusted(&world);
        let session = by_number(&world).await;
        let sim = changed.then(|| Sim {
            changed_at: Some(world.now()),
        });
        *world.answers.sim.lock().unwrap() = sim;
        for _ in 0..2 {
            let refused = send(&world, session).await;
            let refused = format!("{:?}", refused.unwrap_err());
            assert!(refused.contains("SMS_CODE_NOT_ACCEPTED"), "{refused}");
        }
        assert_eq!(noted(&world, kind), "1", "{kind}");
        // For a number that nobody has the same row is written, and it names no person.
        "nobody".clone_into(&mut world.answers.person.lock().unwrap());
        let stranger = by_number(&world).await;
        send(&world, stranger).await.unwrap_err();
        let nobody = "signal WHERE party_id = '00000000-0000-0000-0000-000000000000'";
        assert_eq!(count(&world, nobody), "1");
        let held = "signal AS s WHERE to_jsonb(s)::text LIKE '%99955500101%'";
        assert_eq!(count(&world, held), "0");
    }
}

// Verifies: IDN-123, IDN-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_recovery_with_proofs_that_do_not_hold_is_noted() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    let id = ready(&world, &phone).await;
    *told.set_answer.lock().unwrap() = SetAnswer::Refused;
    let _ = finish_recovery(&world, id, entries(&phone.phone_key)).await;
    assert_eq!(noted(&world, "recovery_proof_refused"), "0");
    *told.set_answer.lock().unwrap() = SetAnswer::BadProof;
    let refused = finish_recovery(&world, id, entries(&phone.phone_key)).await;
    assert!(refused.is_err());
    assert_eq!(noted(&world, "recovery_proof_refused"), "1");
    let named = "signal WHERE kind = 'recovery_proof_refused' AND approval_id IS NOT NULL";
    let found = world
        .db
        .ask(&format!("SELECT count(*) FROM identity.{named}"));
    assert_eq!(found, "1");
}

// Verifies: IDN-123, IDN-072.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_check_is_noted_once_for_a_repeat() {
    let (world, phone, session) = crate::approvals::ready().await;
    let submit = "movement.Submit";
    let prepared = crate::approvals::prepare(&world, &phone, session, submit).await;
    let content = crate::approvals::content_of(&prepared.unwrap());
    let stranger = crate::world::PhoneKey::new();
    let proof = crate::approvals::signed(&stranger, &content);
    let request = crate::approvals::request(submit, &content, vec![proof], 1);
    for _ in 0..2 {
        let answer = crate::approvals::verify(&world, request.clone()).await;
        answer.unwrap_err();
    }
    assert_eq!(noted(&world, "evidence_refused"), "1");
}

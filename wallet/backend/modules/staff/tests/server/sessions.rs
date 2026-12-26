// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sign-in and sessions: refusals, repeats and races first.

use staff::{
    BeginSignInRequest, BeginSignInResponse, EndSessionRequest, FinishSignInRequest,
    FinishSignInResponse, ListSessionsRequest, RenewTokenRequest, StaffApi, StaffSession,
    SuspendPersonRequest, op,
};

use kit_ids::Clock as _;

use crate::flow::{held, row};
use crate::world::{Key, PORTAL, Person, World, base64, bytes, change, why};

pub(crate) async fn begin(world: &World, browser: &Key) -> Result<BeginSignInResponse, String> {
    let request = BeginSignInRequest {
        browser_key: base64(&browser.public()),
    };
    let done = world
        .module
        .begin_sign_in(
            &mut world.context(),
            &world.public::<op::BeginSignIn>(),
            request,
        )
        .await;
    done.map_err(|halt| format!("{halt:?}"))
}

pub(crate) fn answer(
    begun: &BeginSignInResponse,
    key: &Key,
    origin: &str,
    marks: u8,
) -> FinishSignInRequest {
    let challenge = bytes(&begun.challenge);
    FinishSignInRequest {
        ceremony_id: begun.ceremony_id.clone(),
        signature: key.sign(&challenge, &challenge, origin, marks),
    }
}

pub(crate) async fn finish(
    world: &World,
    request: FinishSignInRequest,
) -> Result<FinishSignInResponse, String> {
    let done = world
        .module
        .finish_sign_in(
            &mut world.context(),
            &world.public::<op::FinishSignIn>(),
            request,
        )
        .await;
    done.map_err(|halt| format!("{halt:?}"))
}

pub(crate) async fn sign_in(world: &World, key: &Key) -> Result<StaffSession, String> {
    let begun = begin(world, &Key::new("browser")).await?;
    let request = answer(&begun, key, PORTAL, 0x05);
    finish(world, request).await.map(|done| done.session)
}

pub(crate) async fn renew(
    world: &World,
    who: &Person,
    session: &StaffSession,
) -> Result<(), String> {
    let request = RenewTokenRequest {
        session_id: session.id,
    };
    let done = world
        .module
        .renew_token(
            &mut world.context(),
            &world.by::<op::RenewToken>(who.id, None),
            request,
        )
        .await;
    done.map(|_| ()).map_err(|halt| format!("{halt:?}"))
}

async fn open_world() -> (World, Person, Person) {
    let world = World::new().await;
    let (a, b) = (world.person("a"), world.person("b"));
    world.without_computers(1, &[]);
    (world, a, b)
}

const OPEN: &str = "SELECT count(*) FROM staff.session WHERE ended_at IS NULL";

// Verifies: STF-004, STF-006.
#[tokio::test]
async fn by_default_an_unknown_computer_signs_nobody_in_and_it_is_recorded() {
    let world = World::new().await;
    let refused = begin(&world, &Key::new("browser")).await.unwrap_err();
    assert!(refused.contains("COMPUTER_NOT_KNOWN"), "{refused}");
    let recorded = "SELECT reason FROM staff.refusal";
    assert_eq!(world.db.ask(recorded), "COMPUTER_NOT_KNOWN");
}

// Verifies: STF-001, STF-002.
// Example: STF-001/a.
#[tokio::test]
async fn only_the_key_of_the_person_at_the_right_origin_signs_in_and_each_answer_counts_once() {
    let (world, a, _) = open_world().await;
    world.without_computers(2, &[("staff.refusalsMax", "20")]);
    let browser = Key::new("browser");
    let cases = [
        (&a.keys[0], "https://evil.example", 0x05),
        // No check of the person, and no presence.
        (&a.keys[0], PORTAL, 0x01),
        (&a.keys[0], PORTAL, 0x04),
    ];
    for (key, origin, marks) in cases {
        let begun = begin(&world, &browser).await.unwrap();
        let refused = finish(&world, answer(&begun, key, origin, marks))
            .await
            .unwrap_err();
        assert!(refused.contains("KEY_NOT_ACCEPTED"), "{refused}");
    }
    // Another key under the credential ID of the person, and an unknown credential.
    let mut thief = Key::new("thief");
    thief.id.clone_from(&a.keys[0].id);
    for key in [&thief, &Key::new("nobody")] {
        let begun = begin(&world, &browser).await.unwrap();
        let refused = finish(&world, answer(&begun, key, PORTAL, 0x05))
            .await
            .unwrap_err();
        assert!(refused.contains("KEY_NOT_ACCEPTED"), "{refused}");
    }
    // An answer for one ceremony is worth nothing in another, and counts once in its own.
    let (one, two) = (
        begin(&world, &browser).await.unwrap(),
        begin(&world, &browser).await.unwrap(),
    );
    let request = answer(&one, &a.keys[0], PORTAL, 0x05);
    let mut moved = request.clone();
    moved.ceremony_id = two.ceremony_id;
    assert!(finish(&world, moved).await.is_err());
    let session = finish(&world, request.clone()).await.unwrap().session;
    assert_eq!(session.person_id, a.id);
    let again = finish(&world, request).await.unwrap_err();
    assert!(again.contains("STAFF_NOT_SIGNED_IN"), "{again}");
    assert_eq!(world.db.ask(OPEN), "1");
    let claims = world.parts.claims.lock().unwrap();
    assert_eq!(claims[0].browser_key.as_bytes(), &browser.thumbprint());
}

// Verifies: STF-002.
#[tokio::test(flavor = "multi_thread")]
async fn two_answers_to_one_challenge_open_one_session() {
    let (world, a, _) = open_world().await;
    let begun = begin(&world, &Key::new("browser")).await.unwrap();
    let request = answer(&begun, &a.keys[0], PORTAL, 0x05);
    let (one, two) = tokio::join!(finish(&world, request.clone()), finish(&world, request));
    assert_eq!(usize::from(one.is_ok()) + usize::from(two.is_ok()), 1);
    assert_eq!(world.db.ask(OPEN), "1");
}

// Verifies: STF-005, STF-006.
#[tokio::test]
async fn sessions_and_tries_are_limited() {
    let (world, a, b) = open_world().await;
    sign_in(&world, &a.keys[0]).await.unwrap();
    sign_in(&world, &a.keys[1]).await.unwrap();
    let third = sign_in(&world, &a.keys[0]).await.unwrap_err();
    assert!(third.contains("STAFF_NOT_SIGNED_IN"), "{third}");
    assert_eq!(world.db.ask(OPEN), "2");
    for _ in 0..5 {
        let begun = begin(&world, &Key::new("browser")).await.unwrap();
        finish(&world, answer(&begun, &b.keys[0], PORTAL, 0x01))
            .await
            .unwrap_err();
    }
    let good = sign_in(&world, &b.keys[0]).await.unwrap_err();
    assert!(good.contains("STAFF_NOT_SIGNED_IN"), "{good}");
    let last = "SELECT count(*) FROM staff.refusal WHERE reason = 'TOO_MANY_TRIES'";
    assert_eq!(world.db.ask(last), "1");
}

// Verifies: STF-003.
#[tokio::test]
async fn a_suspended_person_loses_the_open_session_and_every_own_operation() {
    let (world, a, b) = open_world().await;
    let session = sign_in(&world, &a.keys[0]).await.unwrap();
    renew(&world, &a, &session).await.unwrap();
    // Somebody else's session is neither renewed nor ended.
    assert!(renew(&world, &b, &session).await.is_err());
    let end = EndSessionRequest {
        session_id: session.id,
    };
    let foreign = change!(
        world,
        end_session,
        world.by::<op::EndSession>(b.id, None),
        end.clone()
    );
    assert!(why(foreign).contains("STAFF_NOT_SIGNED_IN"));
    let request = SuspendPersonRequest {
        person_id: a.id,
        reason_code: kit_contract::Code::parse("lost").unwrap(),
    };
    let by_b = world.by::<op::SuspendPerson>(b.id, None);
    change!(world, suspend_person, by_b, request).unwrap();
    assert_eq!(world.db.ask(OPEN), "0");
    let refused = renew(&world, &a, &session).await.unwrap_err();
    assert!(refused.contains("PERSON_NOT_ACTIVE"), "{refused}");
    let list = ListSessionsRequest {
        page_size: None,
        page_token: None,
    };
    let listed = world
        .module
        .list_sessions(
            &mut world.context(),
            &world.by::<op::ListSessions>(a.id, None),
            list,
        )
        .await;
    assert!(format!("{listed:?}").contains("PERSON_NOT_ACTIVE"));
    let refused = sign_in(&world, &a.keys[0]).await.unwrap_err();
    assert!(refused.contains("PERSON_NOT_ACTIVE"), "{refused}");
}

// Verifies: STF-001, STF-004.
#[tokio::test]
async fn a_setting_without_two_signatures_counts_for_nothing_and_none_is_wider_than_the_document() {
    let world = World::new().await;
    let (a, b) = (world.person("a"), world.person("b"));
    let optional = [("staff.managedComputers", "optional")];
    let stranger = Key::new("stranger");
    let (editor, approver) = world.releasers();
    let second_editor = world.member("editor2");
    world.grant(second_editor.id, "config_editor", &["wallet.config.edit"]);
    let signers: [&[&Key]; 7] = [
        &[],
        &[&approver.keys[0]],
        &[&approver.keys[0], &approver.keys[1]],
        &[&approver.keys[0], &stranger],
        // Two keys of active persons without the right to release.
        &[&a.keys[0], &b.keys[0]],
        &[&a.keys[0], &approver.keys[0]],
        // Two who may prepare and nobody who may approve.
        &[&editor.keys[0], &second_editor.keys[0]],
    ];
    for signers in signers {
        world.publish(World::version(1, &optional, signers), world.clock.now());
        assert!(
            begin(&world, &stranger)
                .await
                .unwrap_err()
                .contains("COMPUTER_NOT_KNOWN")
        );
    }
    let wider = [
        ("staff.sessionLife", "43201"),
        ("staff.sessionsMax", "6"),
        ("staff.keyModels", "model-three"),
        ("staff.openOwnWork", "staff.RenewToken"),
        ("staff.openOwnWork", "staff.EndSession,staff.SuspendPerson"),
        ("staff.unknown", "1"),
    ];
    for (number, entry) in (2..).zip(wider) {
        let both = [("staff.managedComputers", "optional"), entry];
        let version = World::version(number, &both, &world.releasing_keys());
        world.publish(version, world.clock.now());
        let refused = begin(&world, &stranger).await.unwrap_err();
        assert!(refused.contains("COMPUTER_NOT_KNOWN"), "{entry:?}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.setting"), "0");
    // The same values with the signatures of those who hold the right are taken.
    let version = World::version(20, &optional, &world.releasing_keys());
    world.publish(version, world.clock.now());
    let _ = begin(&world, &stranger).await;
    assert_eq!(world.db.ask("SELECT max(number) FROM staff.setting"), "20");
    // A signer whose right has ended counts no more.
    world.arrange(&format!(
        "UPDATE staff.assignment_right SET ended_at = now() \
         WHERE right_name = 'wallet.config.approve' AND person_id = '{}'",
        row(approver.id)
    ));
    let version = World::version(21, &optional, &world.releasing_keys());
    world.publish(version, world.clock.now());
    let _ = begin(&world, &stranger).await;
    assert_eq!(world.db.ask("SELECT max(number) FROM staff.setting"), "20");
}

// Verifies: STF-003.
#[tokio::test]
async fn a_person_without_a_sign_in_for_45_days_is_suspended_without_trying_again() {
    let (world, a, b) = open_world().await;
    let unused = |person: &Person, days: u32| {
        world.arrange(&format!(
            "ALTER TABLE staff.person DISABLE TRIGGER guard_person; \
             UPDATE staff.person SET changed_at = now() - interval '{days} days', \
                 last_signed_in_at = NULL WHERE id = '{}'; \
             ALTER TABLE staff.person ENABLE ALWAYS TRIGGER guard_person",
            row(person.id)
        ));
    };
    unused(&a, 46);
    unused(&b, 44);
    let mut context = world.context();
    world.module.follow_time(&mut context).await.unwrap();
    let state = |person: &Person| {
        let id = row(person.id);
        world
            .db
            .ask(&format!("SELECT state FROM staff.person WHERE id = '{id}'"))
    };
    assert_eq!(
        (state(&a), state(&b)),
        ("suspended".into(), "active".into())
    );
    // With the person go the rights.
    assert!(!held(&world, a.id, "wallet.staff.view"));
    let told = "SELECT count(*) FROM staff.kit_outbox WHERE kind = 'staff.personChanged.v1'";
    assert_eq!(world.db.ask(told), "1");
}

// Verifies: STF-003.
#[tokio::test]
async fn signatures_that_are_over_or_of_a_stopped_key_and_a_reading_from_ahead_open_nothing() {
    let (world, a, _) = open_world().await;
    let session = sign_in(&world, &a.keys[0]).await.unwrap();
    let signers = world.releasing_keys();
    let narrow = [
        ("staff.managedComputers", "optional"),
        ("staff.sessionsMax", "1"),
    ];
    let over = World::expired(World::version(2, &narrow, &signers), &signers);
    world.publish(over, world.clock.now());
    renew(&world, &a, &session).await.unwrap();
    world
        .parts
        .stopped
        .lock()
        .unwrap()
        .push(signers[1].thumbprint());
    world.publish(World::version(3, &narrow, &signers), world.clock.now());
    renew(&world, &a, &session).await.unwrap();
    assert_eq!(world.db.ask("SELECT max(number) FROM staff.setting"), "1");
    let ahead = world.clock.now().unix_millis() + 3_600_000;
    let ahead = kit_ids::Instant::from_unix_millis(ahead).unwrap();
    world.publish(World::version(1, &narrow, &signers), ahead);
    let refused = renew(&world, &a, &session).await.unwrap_err();
    assert!(refused.contains("LISTS_TOO_OLD"), "{refused}");
}

// Verifies: STF-003, STF-005.
#[tokio::test]
async fn narrowing_acts_at_once_on_open_sessions() {
    let (world, a, _) = open_world().await;
    let first = sign_in(&world, &a.keys[0]).await.unwrap();
    let second = sign_in(&world, &a.keys[1]).await.unwrap();
    world.without_computers(2, &[("staff.sessionsMax", "1")]);
    assert!(renew(&world, &a, &second).await.is_err());
    renew(&world, &a, &first).await.unwrap();
    assert_eq!(world.db.ask(OPEN), "1");
    world.without_computers(3, &[("staff.keyModels", "model-two")]);
    let refused = renew(&world, &a, &first).await.unwrap_err();
    assert!(refused.contains("KEY_NOT_ACCEPTED"), "{refused}");
    assert_eq!(world.db.ask(OPEN), "0");
    // An older version never returns, and a narrowed network is one that no request shows.
    world.without_computers(2, &[]);
    assert!(sign_in(&world, &a.keys[0]).await.is_err());
    world.without_computers(4, &[("staff.networks", "10.0.0.0/8")]);
    let refused = sign_in(&world, &a.keys[0]).await.unwrap_err();
    assert!(refused.contains("STAFF_NOT_SIGNED_IN"), "{refused}");
}

// Verifies: STF-003.
#[tokio::test]
async fn old_settings_leave_only_sign_out_and_reading_and_a_stop_always_acts() {
    let (world, a, b) = open_world().await;
    let session = sign_in(&world, &a.keys[0]).await.unwrap();
    let other = sign_in(&world, &b.keys[0]).await.unwrap();
    *world.parts.settings.lock().unwrap() = None;
    let refused = renew(&world, &a, &session).await.unwrap_err();
    assert!(refused.contains("LISTS_TOO_OLD"), "{refused}");
    let refused = sign_in(&world, &a.keys[1]).await.unwrap_err();
    assert!(refused.contains("LISTS_TOO_OLD"), "{refused}");
    let end = EndSessionRequest {
        session_id: session.id,
    };
    change!(
        world,
        end_session,
        world.by::<op::EndSession>(a.id, None),
        end
    )
    .unwrap();
    world
        .parts
        .stopped
        .lock()
        .unwrap()
        .push(b.keys[0].thumbprint());
    world
        .module
        .follow_stops(&mut world.context())
        .await
        .unwrap();
    assert_eq!(world.db.ask(OPEN), "0", "{other:?}");
}

// Verifies: STF-001, STF-006.
#[tokio::test]
async fn a_counter_of_a_key_that_goes_back_is_refused_and_reported() {
    let (world, a, _) = open_world().await;
    sign_in(&world, &a.keys[0]).await.unwrap();
    // As if the key had since been used elsewhere, or this one were its copy.
    world.arrange("UPDATE staff.credential SET sign_count = 4000000000");
    let refused = sign_in(&world, &a.keys[0]).await.unwrap_err();
    assert!(refused.contains("KEY_NOT_ACCEPTED"), "{refused}");
    let recorded = "SELECT reason FROM staff.refusal";
    assert_eq!(world.db.ask(recorded), "KEY_COUNTER_BACK");
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Signatures, what a part refuses, and the emergency switch.

use std::sync::Arc;
use std::time::Duration;

use configuration::{
    ActivateRequest, ConfigApi, ConfigState, Configuration, GetSnapshotRequest, LoadError, Reader,
    SetFeatureRequest, SubmitRequest, ValidateRequest, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Code, Declared, PersonalText, Token};
use kit_db::Cause;
use kit_ids::ConfigVersionId;

use crate::release::{PAST, approve, put};
use crate::staff::{Mode, Staff, trust_with};
use crate::{AUTHOR, Failed, Rules, SIGNER_1, World, admitted, clock, module_with, pack, serving};

const FEATURES: &str = r#"{"features":{"pay":{"on":true,"owner":"ops","setting":true},"loan":{"on":false,"owner":"ops","setting":true},"more":{"on":false,"owner":"ops","setting":true,"requires":["loan"]}}}"#;

/// A module with a `staff` of its own over the serving world, and a checked release.
async fn checked(
    kind: &str,
    content: &str,
) -> (
    World,
    Arc<Reader>,
    Configuration,
    Arc<Staff>,
    ConfigVersionId,
) {
    let (mut world, reader, _) = serving().await;
    let staff = Staff::new();
    let module = module_with(Arc::clone(&reader), Arc::clone(&staff));
    let release = put(&mut world, &module, "second", kind, "default", content).await;
    validate(&mut world, &module, release).await;
    (world, reader, module, staff, release)
}

async fn validate(world: &mut World, module: &Configuration, release: ConfigVersionId) {
    let request = ValidateRequest {
        release_id: release,
    };
    let done: Result<_, Failed> = world
        .ctx
        .transaction(Cause::operation("config.Validate"), async |tx| {
            let allowed = admitted::<op::Validate>();
            let answer = module.validate(tx, &allowed, request.clone());
            answer.await.map_err(Failed::Refused)
        })
        .await;
    assert_eq!(done.unwrap().release.state, ConfigState::Checked);
}

fn value(world: &World, question: &str) -> String {
    world.db.ask(&format!(
        "SELECT {question} FROM config.release WHERE title = 'second'"
    ))
}

fn tag(world: &World) -> Token {
    Token::parse(&value(world, "'v' || etag")).unwrap()
}

async fn submit(world: &mut World, module: &Configuration, release: ConfigVersionId) -> String {
    let request = SubmitRequest {
        release_id: release,
        etag: tag(world),
        reason: PersonalText::new("why".to_owned()),
    };
    let allowed = admitted::<op::Submit>();
    format!(
        "{:?}",
        module.submit(&mut world.ctx, &allowed, request).await
    )
}

async fn activate(
    world: &mut World,
    module: &Configuration,
    release: ConfigVersionId,
    at: &str,
) -> String {
    let request = ActivateRequest {
        release_id: release,
        etag: tag(world),
        effective_at: kit_ids::Instant::parse(at).unwrap(),
    };
    let allowed = admitted::<op::Activate>();
    format!(
        "{:?}",
        module.activate(&mut world.ctx, &allowed, request).await
    )
}

// Verifies: CFG-040, CFG-048, CFG-047, CFG-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_signed_release_acts_and_its_evidence_is_handed_out() {
    let (mut world, reader, module, _, release) = checked("features", FEATURES).await;
    let answer = submit(&mut world, &module, release).await;
    assert!(answer.starts_with("Ok"), "{answer}");
    assert_eq!(value(&world, "effect"), "loosens");
    assert_eq!(module.collect(&mut world.ctx).await.unwrap(), 1);
    assert_eq!(value(&world, "state"), "approved");
    let answer = activate(&mut world, &module, release, PAST).await;
    assert!(answer.starts_with("Ok"), "{answer}");
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 1);
    assert!(reader.refresh(&mut world.ctx).await.unwrap());
    assert_eq!(reader.snapshot().number, 2);
    let snapshot = module
        .get_snapshot(
            &mut world.ctx,
            &kit_contract::testing::admitted::<op::GetSnapshot>(Caller::System).unwrap(),
            GetSnapshotRequest { number: None },
        )
        .await
        .unwrap()
        .snapshot;
    assert_eq!(
        (
            snapshot.number,
            snapshot.documents.len(),
            snapshot.evidence.len()
        ),
        (2, 2, 2)
    );
    assert_eq!(snapshot.evidence[1].signatures.len(), 2);
}

// Verifies: CFG-040, CFG-043, CFG-047.
#[tokio::test(flavor = "multi_thread")]
async fn the_author_a_foreign_key_and_an_ended_change_give_no_approval() {
    let (mut world, _, module, staff, release) = checked("features", FEATURES).await;
    let author = value(&world, "created_by");
    let seed = |s: &str| s.bytes().last().unwrap();
    for mode in [
        // The author signs with one other person.
        Mode::Sign(vec![
            (author.clone(), seed(&author)),
            (SIGNER_1.to_owned(), seed(SIGNER_1)),
        ]),
        // A key that the staff list does not have for this person.
        Mode::Sign(vec![(SIGNER_1.to_owned(), 7), (AUTHOR.to_owned(), 7)]),
        // One person twice.
        Mode::Sign(vec![(SIGNER_1.to_owned(), seed(SIGNER_1)); 2]),
        Mode::Ended,
    ] {
        validate(&mut world, &module, release).await;
        staff.set(Mode::Ended);
        let answer = submit(&mut world, &module, release).await;
        assert!(answer.starts_with("Ok"), "{answer}");
        staff.set(mode);
        assert_eq!(module.collect(&mut world.ctx).await.unwrap(), 0);
        assert_eq!(value(&world, "state"), "draft");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM config.approval a JOIN config.release r ON r.id = a.release_id WHERE r.title = 'second'"), "0");
}

// Verifies: CFG-046, CFG-044.
#[tokio::test(flavor = "multi_thread")]
async fn without_staff_nothing_is_signed_and_a_feature_still_goes_off() {
    let (mut world, _, module, staff, release) = checked("features", FEATURES).await;
    staff.set(Mode::Down);
    let answer = submit(&mut world, &module, release).await;
    assert!(answer.contains("WLT-0010"), "{answer}");
    approve(&world, "second");
    let answer = activate(&mut world, &module, release, PAST).await;
    assert!(answer.starts_with("Ok"), "{answer}");
    module.activate_due(&mut world.ctx).await.unwrap();
    let answer = switch(
        &mut world,
        &module,
        "pay",
        false,
        &[Approval::Permission, Approval::Reason],
    )
    .await;
    assert!(answer.starts_with("Ok"), "{answer}");
}

async fn switch(
    world: &mut World,
    module: &Configuration,
    name: &str,
    on: bool,
    shown: &[Approval],
) -> String {
    let ask = Ask::new(op::SetFeature::OPERATION, Caller::Staff)
        .unwrap()
        .showing(shown);
    let allowed = Admitted::<op::SetFeature>::check(&ask.call().unwrap()).unwrap();
    let request = SetFeatureRequest {
        name: Code::parse(name).unwrap(),
        on,
        reason: PersonalText::new("fraud".to_owned()),
    };
    format!(
        "{:?}",
        module.set_feature(&mut world.ctx, &allowed, request).await
    )
}

// Verifies: CFG-044, CFG-071.
// Example: CFG-044/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_emergency_switch_only_takes_away() {
    let (mut world, reader, module, _, release) = checked("features", FEATURES).await;
    approve(&world, "second");
    activate(&mut world, &module, release, PAST).await;
    module.activate_due(&mut world.ctx).await.unwrap();
    let one = [Approval::Permission, Approval::Reason];
    let two = [Approval::FourEyes, Approval::Reason];
    assert!(
        switch(&mut world, &module, "pay", false, &one)
            .await
            .starts_with("Ok")
    );
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.switched_off("pay"));
    let answer = switch(&mut world, &module, "pay", true, &one).await;
    assert!(answer.contains("WLT-0012"), "{answer}");
    // A dependency that the documents have off stays off, and the refusal names it.
    let answer = switch(&mut world, &module, "more", true, &two).await;
    assert!(answer.contains("FEATURE_DEPENDENCY"), "{answer}");
    let answer = switch(&mut world, &module, "loan", true, &two).await;
    assert!(answer.starts_with("Ok"), "{answer}");
    let answer = switch(&mut world, &module, "nothing", false, &one).await;
    assert!(answer.contains("NOT_FOUND"), "{answer}");
    // One person cannot clear the switch, also not by hand.
    world
        .run(true, "UPDATE config.feature_state SET emergency_off = false, second_staff = by_staff WHERE name = 'pay'")
        .unwrap_err();
    assert!(
        switch(&mut world, &module, "pay", true, &two)
            .await
            .starts_with("Ok")
    );
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(!reader.switched_off("pay"));
}

fn refused(result: Result<bool, LoadError>, why: &str) {
    let Err(LoadError::Unsigned { why: found, .. }) = &result else {
        panic!("{result:?}");
    };
    assert_eq!(*found, why);
}

// Verifies: CFG-047.
// Example: CFG-047/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_refuses_content_that_nobody_signed() {
    let (mut world, reader, module, _, release) = checked("features", FEATURES).await;
    approve(&world, "second");
    activate(&mut world, &module, release, PAST).await;
    module.activate_due(&mut world.ctx).await.unwrap();
    // An intruder who owns the database changes one byte.
    world
        .db
        .psql(
            "postgres",
            &[
                "ALTER TABLE config.document_version DISABLE TRIGGER USER",
                "UPDATE config.document_version SET content = convert_to(replace(convert_from(content, 'UTF8'), 'false', 'true'), 'UTF8') WHERE kind = 'features'",
            ],
        )
        .unwrap();
    refused(reader.refresh(&mut world.ctx).await, "signatures");
    assert_eq!(reader.snapshot().number, 1);
    assert!(reader.ready(), "the earlier release stays in force");
    let again = Reader::start(
        &mut world.ctx,
        pack(),
        Arc::new(Rules("")),
        clock(),
        crate::staff::trust(),
    )
    .await;
    assert!(again.is_err());
}

// Verifies: CFG-047, CFG-048.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_refuses_an_old_release_put_back_and_another_cell() {
    let (mut world, reader, module, _, release) = checked("features", FEATURES).await;
    approve(&world, "second");
    activate(&mut world, &module, release, PAST).await;
    module.activate_due(&mut world.ctx).await.unwrap();
    let live = Reader::start(
        &mut world.ctx,
        pack(),
        Arc::new(Rules("")),
        clock(),
        trust_with("live", Duration::ZERO),
    )
    .await;
    assert!(matches!(live, Err(LoadError::Unsigned { why: "cell", .. })));
    let waiting = Reader::start(
        &mut world.ctx,
        pack(),
        Arc::new(Rules("")),
        clock(),
        trust_with("test", Duration::from_secs(86_400 * 400)),
    )
    .await;
    assert!(matches!(
        waiting,
        Err(LoadError::Unsigned { why: "time", .. })
    ));
    assert!(reader.refresh(&mut world.ctx).await.unwrap());
    // The first release once more, as number 3, with its old versions and signatures.
    world
        .db
        .psql(
            "postgres",
            &[
                "ALTER TABLE config.release DISABLE TRIGGER USER",
                "UPDATE config.release SET snapshot_number = 3 WHERE snapshot_number = 1",
            ],
        )
        .unwrap();
    refused(reader.refresh(&mut world.ctx).await, "old_version");
    assert_eq!(reader.snapshot().number, 2);
}

// Verifies: CFG-040, CFG-048.
// Example: CFG-048/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_loosening_waits_and_a_program_catches_up_release_by_release() {
    let (mut world, reader, module, _, release) = checked("features", FEATURES).await;
    let slow = Reader::start(
        &mut world.ctx,
        pack(),
        Arc::new(Rules("")),
        clock(),
        trust_with("test", Duration::from_secs(86_400 * 400)),
    )
    .await;
    assert!(slow.is_err(), "the first release has not waited");
    let patient = module_with(
        Arc::new(Reader::empty(
            pack(),
            Arc::new(Rules("")),
            clock(),
            trust_with("test", Duration::from_secs(86_400)),
        )),
        Staff::new(),
    );
    submit(&mut world, &patient, release).await;
    assert_eq!(value(&world, "not_before = '2026-01-02T00:00:00Z'"), "t");
    approve(&world, "second");
    let early = activate(&mut world, &patient, release, "2026-01-01T12:00:00.000Z").await;
    assert!(early.contains("VERSION_STATE"), "{early}");
    drop(module);
    let other = put(
        &mut world,
        &patient,
        "third",
        "residency",
        "default",
        r#"{"places":{}}"#,
    )
    .await;
    validate(&mut world, &patient, other).await;
    approve(&world, "third");
    world.run(false, "UPDATE config.release SET state = 'scheduled', effective_at = '2026-02-01' WHERE title = 'third'").unwrap();
    world.run(false, "UPDATE config.release SET state = 'scheduled', effective_at = '2026-02-02' WHERE title = 'second'").unwrap();
    let mut two = world.db.context("staff", AUTHOR);
    let (a, b) = tokio::join!(
        patient.activate_due(&mut world.ctx),
        patient.activate_due(&mut two)
    );
    assert_eq!(a.unwrap() + b.unwrap(), 2);
    assert!(reader.refresh(&mut world.ctx).await.unwrap());
    assert_eq!(reader.snapshot().number, 3);
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The emergency switch: one person stops, and only signatures over that stop clear it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use configuration::sign::{Clearing, Signature, Subject};
use configuration::{ConfigApi, Configuration, LoadError, Reader, SetFeatureRequest, op};
use kit_contract::testing::{Ask, Less};
use kit_contract::{Admitted, Approval, Caller, Code, Declared, PersonalText, UuidText};
use kit_ids::Instant;

use crate::release::{PAST, approve};
use crate::signing::{FEATURES, activate, checked, refused};
use crate::staff::{Mode, Staff, sign, trust_with};
use crate::{NOW, Rules, SIGNER_1, SIGNER_2, World, clock, pack};

const ONE: [Approval; 2] = [Approval::Permission, Approval::Reason];
const TWO: [Approval; 2] = [Approval::FourEyes, Approval::Reason];

/// A call under the key with this number.
async fn keyed(
    world: &mut World,
    module: &Configuration,
    key: u64,
    name: &str,
    on: bool,
    shown: &[Approval],
) -> String {
    let ask = Ask::new(op::SetFeature::OPERATION, Caller::Staff)
        .unwrap()
        .showing(shown)
        .without(Less::Key);
    let key = UuidText::parse(&format!("01890000-0000-7000-8000-{key:012}")).unwrap();
    let call = ask.call().unwrap().with_key(key);
    let allowed = Admitted::<op::SetFeature>::check(&call).unwrap();
    let request = SetFeatureRequest {
        name: Code::parse(name).unwrap(),
        on,
        reason: PersonalText::new("fraud".to_owned()),
    };
    match module.set_feature(&mut world.ctx, &allowed, request).await {
        Ok(answer) => {
            let f = answer.feature;
            let waits = f.change_id.is_some();
            format!("Ok on={} off={} waits={waits}", f.on, f.emergency_off)
        }
        Err(refused) => format!("{refused:?}"),
    }
}

/// A call under a key of its own.
pub(crate) async fn switch(
    world: &mut World,
    module: &Configuration,
    name: &str,
    on: bool,
    shown: &[Approval],
) -> String {
    static KEY: AtomicU64 = AtomicU64::new(1);
    let key = KEY.fetch_add(1, Ordering::Relaxed);
    keyed(world, module, key, name, on, shown).await
}

/// A serving world whose features are active.
async fn features() -> (World, Arc<Reader>, Configuration, Arc<Staff>) {
    let (mut world, reader, module, staff, release) = checked("features", FEATURES).await;
    approve(&world, "second");
    activate(&mut world, &module, release, PAST).await;
    module.activate_due(&mut world.ctx).await.unwrap();
    reader.refresh(&mut world.ctx).await.unwrap();
    (world, reader, module, staff)
}

fn state(world: &World, name: &str) -> String {
    world.db.ask(&format!(
        "SELECT emergency_off || ' ' || number FROM config.feature_state WHERE name = '{name}'"
    ))
}

// Verifies: CFG-044, CFG-046, CFG-071.
// Example: CFG-044/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_emergency_switch_only_takes_away() {
    let (mut world, reader, module, staff) = features().await;
    staff.set(Mode::Wait);
    let answer = switch(&mut world, &module, "pay", false, &ONE).await;
    assert_eq!(answer, "Ok on=false off=true waits=false");
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.switched_off("pay"));
    let answer = switch(&mut world, &module, "pay", true, &ONE).await;
    assert!(answer.contains("WLT-0012"), "{answer}");
    // A dependency that the documents have off stays off, and the refusal names it.
    let answer = switch(&mut world, &module, "more", true, &TWO).await;
    assert!(answer.contains("FEATURE_DEPENDENCY"), "{answer}");
    let answer = switch(&mut world, &module, "loan", true, &TWO).await;
    assert_eq!(answer, "Ok on=false off=false waits=false");
    let answer = switch(&mut world, &module, "nothing", false, &ONE).await;
    assert!(answer.contains("NOT_FOUND"), "{answer}");
    // Without `staff` nothing is cleared, and a feature still goes off.
    staff.set(Mode::Down);
    let answer = switch(&mut world, &module, "pay", true, &TWO).await;
    assert!(answer.contains("WLT-0010"), "{answer}");
    let answer = switch(&mut world, &module, "more", false, &ONE).await;
    assert!(answer.starts_with("Ok"), "{answer}");
    // Asked by two persons, it waits for the signatures.
    staff.set(Mode::Wait);
    let answer = switch(&mut world, &module, "pay", true, &TWO).await;
    assert_eq!(answer, "Ok on=false off=true waits=true");
    module.collect(&mut world.ctx).await.unwrap();
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.switched_off("pay"));
    // One signature, or one person twice, clears nothing.
    for signers in [vec![SIGNER_1], vec![SIGNER_1, SIGNER_1]] {
        let answer = switch(&mut world, &module, "pay", true, &TWO).await;
        assert!(answer.ends_with("waits=true"), "{answer}");
        let signers = signers.iter().map(|s| (s.to_string(), seed(s))).collect();
        staff.set(Mode::Sign(signers));
        module.collect(&mut world.ctx).await.unwrap();
        assert_eq!(state(&world, "pay"), "true 1");
        staff.set(Mode::Wait);
    }
    for by_hand in [
        "UPDATE config.feature_state SET emergency_off = false, second_staff = by_staff WHERE name = 'pay'",
        "UPDATE config.feature_state SET number = 1, emergency_off = false WHERE name = 'pay'",
        "INSERT INTO config.switch_signature (name, number, signer, key_id, signature, signed_at) VALUES ('pay', 1, 'stf_01m8qedc00e008000000000011', 'k', 'x', now())",
    ] {
        world.run(true, by_hand).unwrap_err();
    }
    let answer = switch(&mut world, &module, "pay", true, &TWO).await;
    assert!(answer.ends_with("waits=true"), "{answer}");
    let both = [SIGNER_1, SIGNER_2].map(|s| (s.to_owned(), seed(s)));
    staff.set(Mode::Sign(both.to_vec()));
    module.collect(&mut world.ctx).await.unwrap();
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(!reader.switched_off("pay"));
    assert_eq!(state(&world, "pay"), "false 1");
}

// Verifies: CFG-044.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeated_call_gives_the_stored_answer() {
    let (mut world, _, module, staff) = features().await;
    staff.set(Mode::Wait);
    let first = keyed(&mut world, &module, 900, "pay", false, &ONE).await;
    let again = keyed(&mut world, &module, 900, "pay", false, &ONE).await;
    assert_eq!(first, again);
    assert_eq!(state(&world, "pay"), "true 1");
    let other = keyed(&mut world, &module, 900, "loan", false, &ONE).await;
    assert!(other.contains("WLT-0007"), "{other}");
    let asked = keyed(&mut world, &module, 901, "pay", true, &TWO).await;
    let again = keyed(&mut world, &module, 901, "pay", true, &TWO).await;
    assert_eq!(asked, again);
    let other = keyed(&mut world, &module, 901, "loan", true, &TWO).await;
    assert!(other.contains("WLT-0007"), "{other}");
    // The stop that was answered once is not made again after it was cleared.
    let both = [SIGNER_1, SIGNER_2].map(|s| (s.to_owned(), seed(s)));
    staff.set(Mode::Sign(both.to_vec()));
    module.collect(&mut world.ctx).await.unwrap();
    assert_eq!(state(&world, "pay"), "false 1");
    assert_eq!(
        keyed(&mut world, &module, 900, "pay", false, &ONE).await,
        first
    );
    assert_eq!(state(&world, "pay"), "false 1");
}

fn seed(signer: &str) -> u8 {
    signer.bytes().last().unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// An owner of the database writes a clearing with these signatures.
fn forge(world: &World, name: &str, signatures: &[Signature]) {
    let mut statements = vec![format!(
        "UPDATE config.feature_state SET emergency_off = false, change_id = uuidv7(), \
         asked_by = 'stf_01m8qedc00e008000000000019', asked_second = '{SIGNER_1}', \
         asked_reason = 'r', asked_at = '{NOW}', second_staff = '{SIGNER_1}' WHERE name = '{name}'"
    )];
    statements.extend(signatures.iter().map(|s| {
        format!(
            "INSERT INTO config.switch_signature (name, number, signer, key_id, signature, signed_at) \
             SELECT name, number, '{}', 'key1', '\\x{}', '{NOW}' FROM config.feature_state WHERE name = '{name}'",
            s.signer,
            hex(&s.bytes)
        )
    }));
    let off = "ALTER TABLE config.feature_state DISABLE TRIGGER c_switch";
    let on = "ALTER TABLE config.feature_state ENABLE ALWAYS TRIGGER c_switch";
    let all = format!("{off}; {}; {on}", statements.join("; "));
    world.run(false, &all).unwrap();
}

fn signed_over(feature: &str, number: i64, environment: &str, signers: &[&str]) -> Vec<Signature> {
    let subject = Subject::Clearing(Clearing {
        feature: feature.to_owned(),
        number,
        asked_at: Instant::parse(NOW).unwrap(),
    });
    let sign = |s: &&str| sign(&subject, environment, s, seed(s));
    signers.iter().map(sign).collect()
}

// Verifies: CFG-044, CFG-047.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_checks_the_signatures_of_a_clearing_itself() {
    let (mut world, reader, module, _) = features().await;
    let both = [SIGNER_1, SIGNER_2];
    let author = "stf_01m8qedc00e008000000000019";
    let forged = [
        ("one signature", signed_over("pay", 1, "test", &[SIGNER_1])),
        ("another feature", signed_over("loan", 2, "test", &both)),
        ("another cell", signed_over("pay", 3, "live", &both)),
        ("another number", signed_over("pay", 3, "test", &both)),
        (
            "the asker",
            signed_over("pay", 5, "test", &[SIGNER_1, author]),
        ),
    ];
    for (number, (why, signatures)) in (1_i64..).zip(forged) {
        switch(&mut world, &module, "pay", false, &ONE).await;
        reader.refresh(&mut world.ctx).await.unwrap();
        forge(&world, "pay", &signatures);
        let result = reader.refresh(&mut world.ctx).await;
        refused(result, "switch");
        assert!(reader.switched_off("pay"), "{why} {number}");
        // A program that starts afresh serves, with the feature off.
        let fresh = fresh_reader(&mut world).await;
        assert!(fresh.switched_off("pay"), "{why} {number}");
    }
}

async fn fresh_reader(world: &mut World) -> Reader {
    Reader::start(
        &mut world.ctx,
        pack(),
        Arc::new(Rules("")),
        clock(),
        trust_with("test", std::time::Duration::ZERO),
    )
    .await
    .unwrap()
}

// Verifies: CFG-044, CFG-047.
#[tokio::test(flavor = "multi_thread")]
async fn a_clearing_of_an_earlier_stop_is_never_taken_again() {
    let (mut world, reader, module, staff) = features().await;
    switch(&mut world, &module, "pay", false, &ONE).await;
    switch(&mut world, &module, "pay", true, &TWO).await;
    module.collect(&mut world.ctx).await.unwrap();
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(!reader.switched_off("pay"));
    let old = signed_over("pay", 1, "test", &[SIGNER_1, SIGNER_2]);
    staff.set(Mode::Wait);
    switch(&mut world, &module, "pay", false, &ONE).await;
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.switched_off("pay"));
    // The old signatures on the new stop.
    forge(&world, "pay", &old);
    refused(reader.refresh(&mut world.ctx).await, "switch");
    assert!(reader.switched_off("pay"));
    // The whole earlier row put back.
    world
        .run(false, "ALTER TABLE config.feature_state DISABLE TRIGGER c_switch; UPDATE config.feature_state SET number = 1 WHERE name = 'pay'; ALTER TABLE config.feature_state ENABLE ALWAYS TRIGGER c_switch")
        .unwrap();
    assert!(matches!(
        reader.refresh(&mut world.ctx).await,
        Err(LoadError::Unsigned { .. })
    ));
    assert!(reader.switched_off("pay"));
    // A row that is gone clears nothing.
    world
        .run(false, "ALTER TABLE config.switch_signature DISABLE TRIGGER ALL; ALTER TABLE config.feature_state DISABLE TRIGGER ALL; DELETE FROM config.switch_signature; DELETE FROM config.feature_state")
        .unwrap();
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.switched_off("pay"));
}

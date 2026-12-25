// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of a PIN for a payment: without the signature of the enrolled phone key over the
//! same bytes the PIN is never compared.

use kit_ids::{DeviceId, PartyId};
use proofs::{SignedBytes, Word};

use crate::phone::{Phone, base64, declaration, trusted};
use crate::world::{DEVICE, PARTY, PhoneKey, World, cell, hex, shown};

const OTHER_PARTY: &str = "pty_01jv000000e00800000000000b";
/// A content that a part has declared, for this approval.
fn content(reference: &str) -> String {
    let binding = proofs::Binding {
        reference: Word::read(reference).unwrap(),
        until: proofs::Instant::from_millis(1_800_000_000_000).unwrap(),
    };
    let (declared, _) = declaration("movement.Submit", &binding).unwrap();
    declared.write().unwrap()
}

/// What the module answers for a sealed PIN with this signature.
async fn check(
    world: &World,
    phone: &Phone,
    (party, content): (&str, &str),
    signature: &str,
) -> String {
    let thumbprint = proofs::Hash::read(&phone.phone_key.thumbprint()).unwrap();
    let who = (
        PartyId::parse(party).unwrap(),
        DeviceId::parse(DEVICE).unwrap(),
        &*hex(thumbprint.as_bytes()),
    );
    let sealed = [&*base64(b"envelope"), content, &*shown(), signature];
    let later = kit_ids::Instant::from_unix_millis(world.now().unix_millis() + 30_000).unwrap();
    let mut ctx = world.context();
    let answer = world
        .sign_in
        .check_sealed_pin(later, &mut ctx, who, sealed)
        .await;
    format!("{:?}", answer.unwrap_err())
}

fn signed(key: &PhoneKey, content: &str) -> String {
    let bytes = SignedBytes::new(&cell(), content.as_bytes(), shown().as_bytes());
    base64(&key.sign(bytes.as_bytes()))
}

// Verifies: PRF-015, IDN-031.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_signature_of_this_phone_over_these_bytes_lets_the_pin_be_asked() {
    let world = World::new().await;
    let phone = trusted(&world);
    let asked = content("apr_01jv000000e00800000000000a");
    let right = signed(&phone.phone_key, &asked);
    let other = content("apr_01jv000000e00800000000000b");
    for (party, signature) in [
        (PARTY, String::new()),
        (PARTY, signed(&PhoneKey::new(), &asked)),
        (PARTY, signed(&phone.approval_key, &asked)),
        (PARTY, signed(&phone.phone_key, &other)),
        (OTHER_PARTY, right.clone()),
    ] {
        let answer = check(&world, &phone, (party, &asked), &signature).await;
        assert!(answer.contains("WLT-0012"), "{party}: {answer}");
    }
    // The fake of the PIN service has no sample: the right signature alone gets to it.
    let answer = check(&world, &phone, (PARTY, &asked), &right).await;
    assert!(!answer.contains("WLT-0012"), "{answer}");
    world.write("UPDATE identity.device_key SET ended_at = now(), end_reason = 'replaced' WHERE kind = 'phone'");
    let ended = check(&world, &phone, (PARTY, &asked), &right).await;
    assert!(ended.contains("WLT-0012"), "{ended}");
}

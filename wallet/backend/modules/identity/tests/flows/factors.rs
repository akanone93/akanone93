// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A way of proof that the pack forbids is refused when it is used, for each way that a pack
//! may forbid; a confirmation in a branch is in `code_owner`, and no pack forbids `pin`,
//! `device` or `document`.

use identity::{IdentityCodePurpose, IdentityError as E, IdentityProof, SendCodeRequest};
use identity::{Settings, check_factors, op};
use kit_contract::{Halt, Token};

use crate::newphone::{NUMBER, add_proof, face, register, start_by_number};
use crate::passkeys::{Authenticator, add, addition, number};
use crate::phone::{Phone, trusted};
use crate::sessions::sign_in;
use crate::world::{ORIGIN, PhoneKey, World, public};

fn without(way: &str) -> Settings {
    Settings {
        factors_forbidden: check_factors(&[way.to_owned()]).unwrap(),
        ..Settings::default()
    }
}

/// A sign-in by number with a registered phone, in a world without this way.
async fn joining(way: &str) -> (World, kit_ids::SessionId) {
    let world = World::new().await.settle(without(way));
    trusted(&world);
    let (session, _) = start_by_number(&world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    register(&world, session, &keys).await.unwrap();
    (world, session)
}

// Verifies: IDN-131.
#[tokio::test(flavor = "multi_thread")]
async fn a_forbidden_face_check_and_code_by_message_are_refused() {
    let (world, session) = joining("face").await;
    let refused = add_proof(&world, session, face()).await;
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(
        world.db.ask(
            "SELECT count(*) FROM identity.pending_phone
        WHERE face_proof IS NOT NULL"
        ),
        "0"
    );

    let (world, session) = joining("sms_code").await;
    let request = SendCodeRequest {
        purpose: IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    let admitted = public::<op::SendCode>();
    let mut ctx = world.context();
    let sent = world.sign_in.send_code(&mut ctx, &admitted, request).await;
    assert!(
        matches!(sent, Err(Halt::Module(E::ProofInvalid))),
        "{sent:?}"
    );
    assert!(world.answers.codes.lock().unwrap().is_empty());
    let code = IdentityProof::SmsCode(Token::parse("000000").unwrap());
    assert!(add_proof(&world, session, code).await.is_err());
}

// Verifies: IDN-131.
#[tokio::test(flavor = "multi_thread")]
async fn a_forbidden_passkey_is_neither_given_out_nor_added() {
    let world = World::new().await.settle(without("passkey"));
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let own = (session, &phone.phone_key);
    let passkey = Authenticator::new(1);
    // No number to sign is given, or the passkey that signs it is refused.
    if let Ok(fresh) = number(&world, session).await {
        let refused = add(&world, own, 1, addition(&passkey, &fresh, ORIGIN)).await;
        let refused = refused.unwrap_err();
        assert!(refused.contains("PROOF_INVALID"), "{refused}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM identity.passkey"), "0");
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What of a session's claims becomes a token.
#![allow(clippy::unwrap_used, reason = "test")]

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use identity::{IdentityChannel, IdentityRole, IdentityWay, TokenClaims};
use kit_contract::Module;
use kit_ids::{CellId, Instant, PartyId, SessionId, SystemClock, SystemRandom as Ids};
use kit_program::signing::TokenKeys;
use kit_request::{Home, Part};
use proofs::{Env, Word as _};

use crate::tokens::token;

// Verifies: IDN-051.
#[test]
fn a_session_that_ends_before_its_token_would_gets_none() {
    #[expect(
        clippy::disallowed_methods,
        reason = "a key for this test is made by the generator of the library"
    )]
    let random = SystemRandom::new();
    let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random).unwrap();
    let folder = std::env::temp_dir().join(format!("person-token-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("token-token-1"), document.as_ref()).unwrap();
    let home = Home {
        cell: CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
        env: Env::Test,
        part: Part::home(Module::Identity).unwrap(),
    };
    let keys = TokenKeys::new(folder, home);
    let at = Instant::from_unix_millis(1_800_000_000_000).unwrap();
    let mut claims = TokenClaims {
        session: SessionId::new(&SystemClock, &Ids),
        party: PartyId::new(&SystemClock, &Ids),
        device: None,
        key: proofs::Hash::of(b"phone").write(),
        way: IdentityWay::Key,
        channel: IdentityChannel::App,
        until: None,
        at,
        role: IdentityRole::Customer,
        acting_for: None,
    };
    assert!(token(&keys, &claims, "token-1").is_some());
    assert!(token(&keys, &claims, "token-2").is_none());
    claims.until = Some(Instant::from_unix_millis(1_800_000_299_999).unwrap());
    assert!(token(&keys, &claims, "token-1").is_none());
    claims.until = None;
    claims.way = IdentityWay::None;
    assert!(
        token(&keys, &claims, "token-1").is_none(),
        "no sign-in outside USSD"
    );
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A token is signed with the key that was chosen, or not at all.

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_contract::Module;
use kit_ids::{CellId, Instant};
use kit_program::signing::TokenKeys;
use kit_request::{Home, Part};
use proofs::{
    Algorithm, Env, Expected, Hash, Key, Keys, Refusal, SessionId, StaffId, StaffSession,
    Statement, Tolerance, Word as _,
};

const CELL: &str = "cel_01m8qedc00e008000000000001";
const AT: i64 = 1_800_000_000_000;

fn home(module: Module) -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part: Part::home(module).unwrap(),
    }
}

fn body() -> StaffSession {
    StaffSession {
        subject: StaffId::read("stf_01m8qedc00e008000000000011").unwrap(),
        session: SessionId::read("ses_01jv000000e00800000000000e").unwrap(),
        key: Hash::of(b"browser"),
    }
}

fn folder(name: &str) -> (std::path::PathBuf, Vec<u8>) {
    let random = SystemRandom::new();
    let algorithm = &ECDSA_P256_SHA256_FIXED_SIGNING;
    let document = EcdsaKeyPair::generate_pkcs8(algorithm, &random).unwrap();
    let pair = EcdsaKeyPair::from_pkcs8(algorithm, document.as_ref()).unwrap();
    let folder = std::env::temp_dir().join(format!("signing-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("token-staff-1"), document.as_ref()).unwrap();
    (folder, pair.public_key().as_ref().to_vec())
}

/// Checks the token as a part of `staff` would, `after` milliseconds after it was made.
fn check(token: String, public: &[u8], after: i64, cell: &str) -> Result<(), Refusal> {
    let home = home(Module::Staff);
    let issuer = home.identity(home.part);
    let cell = proofs::CellId::read(cell).unwrap();
    let name = proofs::Text::read("staff-1").unwrap();
    let signer = proofs::Text::read(&issuer).unwrap();
    let key = Key::new::<StaffSession>(
        name,
        Algorithm::Es256,
        signer,
        cell.clone(),
        Env::Test,
        public,
    )?;
    let expected = Expected {
        issuer: &issuer,
        audience: &issuer,
        cell: &cell,
        env: Env::Test,
        now: proofs::Instant::from_millis(u64::try_from(AT + after).unwrap()).unwrap(),
        tolerance: Tolerance::default(),
    };
    Statement::received(token)
        .check_token::<StaffSession>(&expected, &Keys::new(vec![key])?)
        .map(drop)
}

// Verifies: IDN-051.
#[test]
fn a_token_holds_under_its_key_and_in_its_cell_alone() {
    let (folder, public) = folder("holds");
    let keys = TokenKeys::new(folder.clone(), home(Module::Staff));
    let at = Instant::from_unix_millis(AT).unwrap();
    let token = keys.sign("staff-1", at, 300_000, &body()).unwrap();
    assert_eq!(check(token.clone(), &public, 1000, CELL), Ok(()));
    let other = "cel_01m8qedc00e008000000000002";
    assert!(check(token.clone(), &public, 1000, other).is_err());
    let (_, stranger) = self::folder("stranger");
    assert!(check(token.clone(), &stranger, 1000, CELL).is_err());
    assert!(check(token.clone(), &public, 600_000, CELL).is_err());
    let (rest, signature) = token.rsplit_once('.').unwrap();
    let first = if signature.starts_with('A') { "B" } else { "A" };
    let changed = format!("{rest}.{first}{}", &signature[1..]);
    assert!(check(changed, &public, 1000, CELL).is_err());
}

// Verifies: IDN-051.
#[test]
fn nothing_is_signed_without_the_key_of_the_name() {
    let (folder, _) = folder("none");
    let keys = TokenKeys::new(folder.join("inner"), home(Module::Staff));
    let at = Instant::from_unix_millis(AT).unwrap();
    assert!(keys.sign("staff-1", at, 300_000, &body()).is_none());
    std::fs::create_dir_all(folder.join("inner")).unwrap();
    // A name that walks out of the folder names no key, though the file is there.
    for name in ["x/../../token-staff-1", "../token-staff-1", "staff-2", ""] {
        assert!(keys.sign(name, at, 300_000, &body()).is_none(), "{name}");
    }
}

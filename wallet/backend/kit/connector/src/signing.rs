// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements of the program (§4.2). It states only what stood in a message.

use proofs::{
    Algorithm, Amount, Common, Connector, Currency, Draft, Env, Hash, HoldSeen, Match, OutcomeSeen,
    PayeeSeen, Seen, SeenResult, Word,
};

use crate::Trust;

/// How long a statement is valid.
const LIFE_MS: u64 = 86_400_000;

/// Signs bytes with Ed25519.
pub type Signer = Box<dyn Fn(&[u8]) -> Vec<u8> + Send + Sync>;

/// The key with which the program signs; the private part stays with whoever signs.
pub struct Signing {
    /// Name of the key.
    pub kid: String,
    /// Signs the bytes with Ed25519.
    pub sign: Signer,
}

fn word<W: Word>(text: &str) -> Option<W> {
    W::read(text).ok()
}

impl Signing {
    fn statement(
        &self,
        trust: &Trust,
        (connector, external_ref): (&str, &str),
        raw_hash: [u8; 32],
        seen: Seen,
        now_ms: u64,
    ) -> Option<String> {
        let body = Connector {
            connector: word(connector)?,
            external_ref: word(external_ref)?,
            raw_hash: Hash::from(raw_hash),
            seen,
        };
        let unique = Hash::of(format!("{external_ref}.{now_ms}.{}", hex(&raw_hash)).as_bytes());
        let jti = format!("evt_{}", hex(unique.as_bytes()).get(..26)?);
        let common = Common {
            iss: word(&trust.program)?,
            aud: vec![word(&trust.engine)?],
            cell: trust.cell.clone(),
            env: if trust.env == Env::Live {
                Env::Live
            } else {
                Env::Test
            },
            iat: proofs::Instant::from_millis(now_ms).ok()?,
            exp: proofs::Instant::from_millis(now_ms.checked_add(LIFE_MS)?).ok()?,
            jti: word(&jti)?,
        };
        let draft = Draft::new(Algorithm::EdDsa, &word(&self.kid)?, &common, &body).ok()?;
        let signature = (self.sign)(draft.bytes());
        Some(draft.sign(&signature).ok()?.as_str().to_owned())
    }

    /// `outcome`: what became of an instruction.
    pub(crate) fn outcome(
        &self,
        trust: &Trust,
        names: (&str, &str),
        raw_hash: [u8; 32],
        (instruction, permit): (Hash, Hash),
        result: SeenResult,
        now_ms: u64,
    ) -> Option<String> {
        let seen = Seen::Outcome(OutcomeSeen {
            instruction,
            permit,
            result,
            network_time: proofs::Instant::from_millis(now_ms).ok()?,
        });
        self.statement(trust, names, raw_hash, seen, now_ms)
    }

    /// `payee`: the answer to a name check.
    #[must_use]
    pub fn payee(
        &self,
        trust: &Trust,
        names: (&str, &str),
        raw_hash: [u8; 32],
        (to, name): (&str, &str),
        result: &str,
        now_ms: u64,
    ) -> Option<String> {
        let matched = match result {
            "match" => Match::Exact,
            "close_match" => Match::Close,
            "no_match" => Match::None,
            "not_possible" => Match::NotChecked,
            _ => return None,
        };
        let seen = Seen::Payee(PayeeSeen {
            to_hash: Hash::of(to.as_bytes()),
            name_hash: Hash::of(name.as_bytes()),
            matched,
        });
        self.statement(trust, names, raw_hash, seen, now_ms)
    }

    /// `hold`: the system of the bank has reserved money.
    #[must_use]
    pub fn hold(
        &self,
        trust: &Trust,
        names: (&str, &str),
        raw_hash: [u8; 32],
        (account, movement): (&str, &str),
        (amount, currency, until_ms): (u64, &str, u64),
        now_ms: u64,
    ) -> Option<String> {
        let seen = Seen::Hold(HoldSeen {
            account: word(account)?,
            movement: word(movement)?,
            amount: Amount::new(amount).ok()?,
            currency: Currency::read(currency).ok()?,
            until: proofs::Instant::from_millis(until_ms).ok()?,
        });
        self.statement(trust, names, raw_hash, seen, now_ms)
    }
}

/// Lower-case hexadecimal.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from_digit(u32::from(half), 16);
    let halves = bytes.iter().flat_map(|b| [b >> 4, b & 15]);
    halves.filter_map(digit).collect()
}

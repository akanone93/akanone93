// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The parts `engine` and guard of a run, with keys that are valid only in `test`, and the
//! check of the statements that the program signs.

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use kit_connector::{Signing, Trust};
use proofs::{
    Algorithm, Amount, CellId, Common, Connector, Draft, Env, Exit, Expected, Hash, Instruction,
    Key, Keys, Kind, Permit, ProofClass, Statement, Tolerance, Word,
};

/// The cell of a run.
pub(crate) const CELL: &str = "cel_01jv0000000000000000000000";
const ENGINE: u8 = 1;
const GUARD: u8 = 2;
const PROGRAM: u8 = 3;

/// Signs bytes with the Ed25519 key of a seed.
#[must_use]
pub fn sign_with(seed: [u8; 32], bytes: &[u8]) -> Vec<u8> {
    let pair = Ed25519KeyPair::from_seed_unchecked(&seed).ok();
    pair.map_or_else(Vec::new, |p| p.sign(bytes).as_ref().to_vec())
}

fn word<W: Word>(text: &str) -> Option<W> {
    W::read(text).ok()
}

fn identity(part: &str) -> String {
    format!("spiffe://{CELL}.test/{part}")
}

fn at(millis: u64) -> Option<proofs::Instant> {
    proofs::Instant::from_millis(millis).ok()
}

/// What a case orders, so that one part of it can differ from the request.
#[derive(Clone)]
pub(crate) struct Order {
    pub(crate) cell: &'static str,
    pub(crate) connector: String,
    pub(crate) operation: String,
    pub(crate) key: String,
    pub(crate) amount: u64,
    pub(crate) currency: String,
    pub(crate) to: String,
    pub(crate) not_after_ms: u64,
    pub(crate) issued_ms: u64,
}

/// The keys of a run.
pub struct Keyring {
    seeds: [[u8; 32]; 3],
    orders: u32,
}

impl Keyring {
    /// Keys made from the seed of a run.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let made = |part: u8| {
            let text = format!("conformance.{seed}.{part}");
            *Hash::of(text.as_bytes()).as_bytes()
        };
        Self {
            seeds: [made(ENGINE), made(GUARD), made(PROGRAM)],
            orders: 0,
        }
    }

    fn seed(&self, part: u8) -> [u8; 32] {
        let index = usize::from(part.saturating_sub(1));
        self.seeds.get(index).copied().unwrap_or_default()
    }

    fn key<T: Kind>(&self, part: u8, name: &str) -> Option<Key> {
        let pair = Ed25519KeyPair::from_seed_unchecked(&self.seed(part)).ok()?;
        let public = pair.public_key().as_ref().to_vec();
        let (kid, owner, cell) = (word(name)?, word(&identity(name))?, word(CELL)?);
        Key::new::<T>(kid, Algorithm::EdDsa, owner, cell, Env::Test, &public).ok()
    }

    /// The keys and names by which instruction and permit are proven.
    pub(crate) fn trust(&self) -> Option<Trust> {
        let keys = vec![
            self.key::<Instruction>(ENGINE, "engine")?,
            self.key::<Permit>(GUARD, "guard")?,
        ];
        Some(Trust {
            cell: word(CELL)?,
            env: Env::Test,
            engine: identity("engine"),
            guard: identity("guard"),
            program: identity("program"),
            keys: Keys::new(keys).ok()?,
        })
    }

    /// What the program signs with.
    pub(crate) fn signing(&self) -> Signing {
        let seed = self.seed(PROGRAM);
        Signing {
            kid: "program".to_owned(),
            sign: Box::new(move |bytes| sign_with(seed, bytes)),
        }
    }

    fn signed<T: Kind>(&self, part: u8, name: &str, order: &Order, body: &T) -> Option<String> {
        let prefix = if part == ENGINE { "itr" } else { "prm" };
        let common = Common {
            iss: word(&identity(name))?,
            aud: vec![word(&identity("program"))?],
            cell: word::<CellId>(order.cell)?,
            env: Env::Test,
            iat: at(order.issued_ms)?,
            exp: at(order.not_after_ms)?,
            jti: word(&format!("{prefix}_01m8qedc00e0080000{:08}", self.orders))?,
        };
        let draft = Draft::new(Algorithm::EdDsa, &word(name)?, &common, body).ok()?;
        let signature = sign_with(self.seed(part), draft.bytes());
        Some(draft.sign(&signature).ok()?.as_str().to_owned())
    }

    /// Instruction of `engine` and permit of the guard for this order.
    pub(crate) fn order(&mut self, order: &Order) -> Option<(String, String)> {
        self.orders = self.orders.checked_add(1)?;
        let instruction = Instruction {
            movement: word(&format!("mov_01m8qedc00e0080000{:08}", self.orders))?,
            act: word("send")?,
            exit: Exit::Network,
            connector: Some(word(&order.connector)?),
            op: Some(word(&order.operation)?),
            request_key: word(&order.key)?,
            amount: Amount::new(order.amount).ok()?,
            currency: word(&order.currency)?,
            from: word("lac_01jv0000000000000000000000")?,
            to: word(&order.to)?,
            payer: word("pty_01jv0000000000000000000000")?,
            class: ProofClass::Person,
            not_after: at(order.not_after_ms)?,
        };
        let first = self.signed(ENGINE, "engine", order, &instruction)?;
        let permit = Permit {
            instruction: Hash::of(first.as_bytes()),
            request_key: instruction.request_key.clone(),
            connector: instruction.connector.clone(),
            op: instruction.op.clone(),
            amount: instruction.amount,
            currency: instruction.currency.clone(),
            to_hash: Hash::of(instruction.to.as_str().as_bytes()),
        };
        let second = self.signed(GUARD, "guard", order, &permit)?;
        Some((first, second))
    }

    /// The permit with one member more, signed by the guard itself.
    pub(crate) fn widened(&self, permit: &str) -> Option<String> {
        let mut parts = permit.split('.');
        let (header, payload) = (parts.next()?, parts.next()?);
        let mut content = String::from_utf8(unbase64(payload)?).ok()?;
        content.pop()?;
        content.push_str(",\"zz_more\":\"1\"}");
        let signed = format!("{header}.{}", base64(content.as_bytes(), true));
        let signature = sign_with(self.seed(GUARD), signed.as_bytes());
        Some(format!("{signed}.{}", base64(&signature, true)))
    }

    /// The content of a statement of the program, if it is genuine.
    pub(crate) fn stated(&self, statement: &str, now_ms: u64) -> Option<Connector> {
        let keys = Keys::new(vec![self.key::<Connector>(PROGRAM, "program")?]).ok()?;
        let cell: CellId = word(CELL)?;
        let (program, engine) = (identity("program"), identity("engine"));
        let expected = Expected {
            issuer: &program,
            audience: &engine,
            cell: &cell,
            env: Env::Test,
            now: at(now_ms)?,
            tolerance: Tolerance::from_millis(5_000).ok()?,
        };
        let received = Statement::received(statement.to_owned());
        let unused = received.verify::<Connector>(&expected, &keys).ok()?;
        let entry = unused.entry();
        let checked = unused.use_once(entry.entered()).ok()?;
        Some(checked.body().clone())
    }
}

const PLAIN: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64, in the form for addresses without padding.
pub(crate) fn base64(bytes: &[u8], url: bool) -> String {
    let alphabet = if url { URL } else { PLAIN };
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0_u8; 4];
        for (to, from) in word.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let word = u32::from_be_bytes(word);
        for place in 0..4_u32 {
            if usize::try_from(place).is_ok_and(|p| p <= chunk.len()) {
                let shift = 18_u32.saturating_sub(place.saturating_mul(6));
                let index = usize::try_from((word >> shift) & 63).unwrap_or(0);
                out.extend(alphabet.get(index).map(|b| char::from(*b)));
            } else if !url {
                out.push('=');
            }
        }
    }
    out
}

fn unbase64(text: &str) -> Option<Vec<u8>> {
    let (mut held, mut bits, mut out) = (0_u32, 0_u32, Vec::new());
    for letter in text.bytes() {
        let value = URL.iter().position(|b| *b == letter)?;
        held = (held << 6 | u32::try_from(value).ok()?) & 0x00ff_ffff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            out.push(u8::try_from((held >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

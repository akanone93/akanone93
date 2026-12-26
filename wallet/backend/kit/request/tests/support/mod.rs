// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A cell with its keys, one customer with a phone, and the passes that the phone makes.
#![allow(
    dead_code,
    unreachable_pub,
    clippy::unwrap_used,
    clippy::disallowed_methods,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::manual_string_new,
    clippy::map_unwrap_or,
    reason = "fixtures of a test cell, of which each test file uses its own share"
)]

use std::collections::BTreeSet;
use std::time::Duration;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use kit_contract::{Access, Approval, Assurance, Caller, Effect, Module, Operation};
use kit_ids::{CellId, FixedClock, Instant, PartyId, SeededRandom, SessionId};
use kit_request::{
    Checker, EdgePart, Home, Part, PassFault, Passed, Received, Registers, SessionState, Setup,
    signed_bytes,
};
use proofs::{
    Algorithm, Channel, Common, Draft, Env, Key, Keys, Role, Session, SignInWay, StaffSession, Word,
};

pub const NOW: i64 = 1_900_000_000_000;
pub const CONTENT: &[u8] = br#"{"quoteId":"q"}"#;

pub fn at(millis: i64) -> Instant {
    Instant::from_unix_millis(millis).unwrap()
}

pub const fn op(full_name: &'static str, effect: Effect, access: &'static [Access]) -> Operation {
    Operation {
        name: "Op",
        full_name,
        effect,
        access,
        permissions: &[],
        feature: "",
        assurance: Assurance::Al0,
        steps: &[],
        acts: &[],
        confirmation: "",
        part: "",
        takes_id: false,
    }
}

const PERSON: &[Access] = &[
    Access::new(Caller::Customer, &[Approval::Session]),
    Access::modules(&[Module::Transfers], &[Approval::Session]),
];
pub static SUBMIT: Operation = op("movement.Submit", Effect::Acts, PERSON);
pub static QUOTE: Operation = op("movement.Quote", Effect::Writes, PERSON);
/// A step below that asks for an approval of its own, which opens nothing by itself.
const HANDED: &[Access] = &[
    Access::new(Caller::Customer, &[Approval::Session]),
    Access::modules(&[Module::Movement], &[Approval::Approve]),
];
pub static POST: Operation = op("ledger.Post", Effect::Writes, HANDED);
/// The same without one.
pub static BARE: Operation = op("ledger.Post", Effect::Writes, PERSON);
/// A step below whose document names the passes it takes.
const NAMED: &[Access] = &[Access::modules(&[Module::Merchants], &[Approval::Session])
    .passes(&["merchant.EndPayoutAccount"])];
pub static END: Operation = op("settlement.EndPayoutAccount", Effect::Acts, NAMED);
const BOOKING: &[Access] = &[Access::modules(
    &[Module::Savings, Module::Settlement, Module::Wallets],
    &[Approval::None],
)];
pub static OPEN_ACCOUNT: Operation = op("ledger.OpenAccount", Effect::Writes, BOOKING);
pub static PAYEES: Operation = op("transfer.ListPayees", Effect::Reads, PERSON);
pub static PARTY: Operation = op("party.Get", Effect::Reads, PERSON);

pub fn word<W: Word>(text: &str) -> W {
    W::read(text).unwrap()
}

pub fn b64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut held = [0_u8; 4];
        held[1..=chunk.len()].copy_from_slice(chunk);
        let number = u32::from_be_bytes(held);
        for place in 0..=chunk.len() {
            let index = (number >> (18 - 6 * place)) & 63;
            out.push(char::from(LETTERS[index as usize]));
        }
    }
    out
}

pub struct Signer(EcdsaKeyPair);

impl Signer {
    pub fn new() -> Self {
        Self(EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap())
    }

    pub fn public(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }

    pub fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        let signed = self.0.sign(&SystemRandom::new(), bytes).unwrap();
        signed.as_ref().to_vec()
    }
}

pub struct World {
    pub cell: CellId,
    pub token_key: Signer,
    pub staff_key: Signer,
    pub phone: Signer,
    pub keys: Keys,
    pub party: PartyId,
    pub session: SessionId,
    pub state: SessionState,
    /// The thumbprints of keys that have ended.
    pub ended: BTreeSet<[u8; 32]>,
}

/// What the phone puts into a pass.
#[derive(Clone)]
pub struct Make<'a> {
    pub op: &'a str,
    pub content: &'a [u8],
    pub made: i64,
    pub nonce: u8,
    pub phone: Option<&'a Signer>,
    /// The public key shown in the pass; that of `phone` if nothing.
    pub shown: Option<&'a [u8]>,
    pub channel: Channel,
    pub way: SignInWay,
    pub cell: Option<CellId>,
}

impl<'a> Make<'a> {
    pub fn of(op: &'a str, phone: &'a Signer) -> Self {
        Self {
            op,
            content: CONTENT,
            made: NOW,
            nonce: 1,
            phone: Some(phone),
            shown: None,
            channel: Channel::App,
            way: SignInWay::Pin,
            cell: None,
        }
    }
}

pub fn thumbprint(public: &[u8]) -> proofs::Hash {
    proofs::PersonKey::new(public).unwrap().thumbprint()
}

impl World {
    pub fn new() -> Self {
        let clock = FixedClock::new(at(NOW));
        let random = SeededRandom::new(7);
        let cell = CellId::new(&clock, &random);
        let token_key = Signer::new();
        let key = Key::new::<Session>(
            word("token-1"),
            Algorithm::Es256,
            word(&format!("spiffe://{cell}.test/identity")),
            word(&cell.to_string()),
            Env::Test,
            &token_key.public(),
        )
        .unwrap();
        let staff_key = Signer::new();
        let of_staff = Key::new::<StaffSession>(
            word("staff-1"),
            Algorithm::Es256,
            word(&format!("spiffe://{cell}.test/staff/staff")),
            word(&cell.to_string()),
            Env::Test,
            &staff_key.public(),
        )
        .unwrap();
        let phone = Signer::new();
        Self {
            cell,
            keys: Keys::new(vec![key, of_staff]).unwrap(),
            staff_key,
            token_key,
            phone,
            party: PartyId::new(&clock, &random),
            session: SessionId::new(&clock, &random),
            state: SessionState::Live,
            ended: BTreeSet::new(),
        }
    }

    /// The ID of a cell that is not the one of a world.
    pub fn other_cell() -> CellId {
        CellId::new(&FixedClock::new(at(NOW)), &SeededRandom::new(99))
    }

    pub fn home(&self, part: &str) -> Home {
        Home {
            cell: self.cell,
            env: Env::Test,
            part: Part::named(part).unwrap(),
        }
    }

    pub fn setup(&self, part: &str) -> Setup {
        let home = self.home(part);
        Setup {
            identity_issuer: format!("spiffe://{}.test/identity", self.cell),
            staff_issuer: format!("spiffe://{}.test/staff/staff", self.cell),
            tolerance: Duration::from_secs(1),
            home,
        }
    }

    /// The session token, for every part of the cell that stands in its audience.
    pub fn token(&self, make: &Make<'_>) -> String {
        let cell = make.cell.unwrap_or(self.cell);
        let ussd = make.channel == Channel::Ussd;
        let key = make.phone.map(|phone| thumbprint(&phone.public()));
        let bound = if ussd {
            "operator-7".to_owned()
        } else {
            b64(key.unwrap().as_bytes())
        };
        let audience = Part::all()
            .into_iter()
            .filter(|part| *part != Part::Edge(EdgePart::Ussd))
            .map(|part| word(&format!("spiffe://{cell}.test/{}", part.name())));
        let iat = proofs::Instant::from_millis(u64::try_from(make.made).unwrap()).unwrap();
        let common = Common {
            iss: word(&format!("spiffe://{cell}.test/identity")),
            aud: audience.collect(),
            cell: word(&cell.to_string()),
            env: Env::Test,
            iat,
            exp: proofs::Instant::from_millis(iat.as_millis() + 300_000).unwrap(),
            jti: word("token-jti-1"),
        };
        let body = Session {
            subject: word(&self.party.to_string()),
            session: word(&self.session.to_string()),
            role: Role::Customer,
            acting_for: None,
            bound_to: word(&bound),
            channel: make.channel,
            way: make.way,
            at: iat,
        };
        let draft =
            Draft::new::<Session>(Algorithm::Es256, &word("token-1"), &common, &body).unwrap();
        let signature = self.token_key.sign(draft.bytes());
        draft.sign(&signature).unwrap().as_str().to_owned()
    }

    pub fn pass(&self, make: &Make<'_>) -> Vec<u8> {
        let token = self.token(make);
        let content = b64(proofs::Hash::of(make.content).as_bytes());
        let iat = proofs::Instant::from_millis(u64::try_from(make.made).unwrap()).unwrap();
        let (iat, nonce) = (iat.write(), b64(&[make.nonce; 16]));
        let signed = signed_bytes(&token, make.op, &content, &iat, &nonce).unwrap();
        let signature = make
            .phone
            .filter(|_| make.channel != Channel::Ussd)
            .map(|phone| format!(r#","sig":"{}""#, b64(&phone.sign(&signed))))
            .unwrap_or_default();
        let key = make
            .phone
            .filter(|_| make.channel != Channel::Ussd)
            .map(|phone| make.shown.map_or_else(|| phone.public(), <[u8]>::to_vec))
            .map(|public| format!(r#","key":"{}""#, b64(&public)))
            .unwrap_or_default();
        format!(
            r#"{{"bh":"{content}","iat":"{iat}"{key},"nonce":"{nonce}","op":"{}"{signature},"token":"{token}"}}"#,
            make.op
        )
        .into_bytes()
    }

    /// The pass of a person of the staff, signed with the key of the browser.
    pub fn staff_pass(&self, op: &str, browser: &Signer, made: i64, nonce: u8) -> String {
        let cell = self.cell;
        let iat = proofs::Instant::from_millis(u64::try_from(made).unwrap()).unwrap();
        let common = Common {
            iss: word(&format!("spiffe://{cell}.test/staff/staff")),
            aud: Part::all()
                .into_iter()
                .filter(|part| *part != Part::Edge(EdgePart::Ussd))
                .map(|part| word(&format!("spiffe://{cell}.test/{}", part.name())))
                .collect(),
            cell: word(&cell.to_string()),
            env: Env::Test,
            iat,
            exp: proofs::Instant::from_millis(iat.as_millis() + 300_000).unwrap(),
            jti: word("token-jti-3"),
        };
        let body = StaffSession {
            subject: word("stf_01jv000000e00800000000000b"),
            session: word(&self.session.to_string()),
            key: thumbprint(&browser.public()),
        };
        let name = word("staff-1");
        let draft = Draft::new::<StaffSession>(Algorithm::Es256, &name, &common, &body).unwrap();
        let signature = self.staff_key.sign(draft.bytes());
        let token = draft.sign(&signature).unwrap().as_str().to_owned();
        keyed_pass(&token, op, CONTENT, made, nonce, browser)
    }

    pub fn check(
        &self,
        part: &str,
        pass: &[u8],
        operation: &'static Operation,
        now: i64,
    ) -> Result<Passed, PassFault> {
        let setup = self.setup(part);
        let checker = Checker {
            setup: &setup,
            keys: &self.keys,
            registers: self,
        };
        let received = Received {
            pass,
            operation,
            content: CONTENT,
            edge: None,
            assertion: None,
        };
        checker.check(&received, at(now))
    }
}

impl Registers for World {
    fn session(&self, id: SessionId) -> SessionState {
        if id == self.session {
            self.state
        } else {
            SessionState::Unknown
        }
    }

    fn key_ended(&self, thumbprint: &proofs::Hash) -> bool {
        self.ended.contains(thumbprint.as_bytes())
    }

    fn platform_covers(&self, assertion: &str, session: &str, signed: &[u8]) -> bool {
        session == "operator-7" && assertion == b64(proofs::Hash::of(signed).as_bytes())
    }
}
pub static BALANCE_READ: Operation = op("wallet.GetBalance", Effect::Reads, PERSON);

/// A pass signed with this key, which it shows; without a token if `token` is empty.
pub fn keyed_pass(
    token: &str,
    op: &str,
    content: &[u8],
    made: i64,
    nonce: u8,
    key: &Signer,
) -> String {
    let content = b64(proofs::Hash::of(content).as_bytes());
    let iat = proofs::Instant::from_millis(u64::try_from(made).unwrap()).unwrap();
    let (iat, nonce) = (iat.write(), b64(&[nonce; 16]));
    let signed = signed_bytes(token, op, &content, &iat, &nonce).unwrap();
    let (public, signature) = (b64(&key.public()), b64(&key.sign(&signed)));
    let token = if token.is_empty() {
        String::new()
    } else {
        format!(r#","token":"{token}""#)
    };
    format!(
        r#"{{"bh":"{content}","iat":"{iat}","key":"{public}","nonce":"{nonce}","op":"{op}","sig":"{signature}"{token}}}"#
    )
}

/// One staff signature as it travels, over the content of this operation and digest. The
/// request layer holds no key list, so the signature itself is not one of a real key.
pub fn staff_signature(op: &str, complete: &[u8], credential: u8, expires: i64) -> String {
    let at = |millis: i64| proofs::Instant::from_millis(u64::try_from(millis).unwrap()).unwrap();
    let content = proofs::StaffContent {
        kind: proofs::StaffKind::Access,
        op: word(op),
        reference: word("ref-1"),
        digest: proofs::Hash::of(complete),
        effect: proofs::Effect::Neutral,
        amount: None,
        currency: None,
        to: None,
        not_before: at(expires - 61_000),
        expires: at(expires),
    };
    let nonce = [credential; 32];
    let challenge = b64(content.challenge(&nonce).unwrap().as_bytes());
    let client = format!(r#"{{"type":"webauthn.get","challenge":"{challenge}"}}"#);
    [
        content.write().unwrap().as_bytes(),
        &nonce,
        &[credential; 16],
        &[1; 37],
        client.as_bytes(),
        &[credential; 70],
    ]
    .map(b64)
    .join(";")
}

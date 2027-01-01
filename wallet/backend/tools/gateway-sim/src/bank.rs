// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A cell with one customer and one phone: session tokens, passes and the `api` in front.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use api::base64url as b64;
use api::sealed::{AnswerKey, Inner};
use api::{Api, Config, KeyDocument, Outer, PublicEntry, TokenKeys};
use kit_contract::{Assurance, Operation};
use kit_ids::{CellId, Instant, PartyId, SessionId};
use kit_request::{Home, Part, Registers, SessionState, Setup, signed_bytes};
use proofs::{Algorithm, Channel, Common, Draft, Env, Key, Keys, Role, Session, SignInWay, Word};

use crate::phone::{Phone, seal};
use crate::platform::Gateway;
use crate::stores::{MemoryKeys, MemoryShared};
use crate::sure::{Counted, Still, Sure as _, held};

/// The instant at which the tests play.
pub const NOW: i64 = 1_900_000_000_000;

/// An instant from milliseconds.
#[must_use]
pub fn at(millis: i64) -> Instant {
    Instant::from_unix_millis(millis).sure()
}

fn word<W: Word>(text: &str) -> W {
    W::read(text).sure()
}

/// What the phone puts into a call.
#[derive(Clone)]
pub struct Make {
    /// The operation of the pass.
    pub op: String,
    /// The content.
    pub content: Vec<u8>,
    /// The idempotency key; empty for none.
    pub key: String,
    /// When the pass is made.
    pub made: i64,
    /// Another number gives another nonce.
    pub nonce: u64,
    /// The channel of the session.
    pub channel: Channel,
    /// How the person signed in.
    pub way: SignInWay,
    /// The role.
    pub role: Role,
    /// Without it the pass of somebody who has not signed in.
    pub token: bool,
}

/// What the cell keeps to check passes.
#[derive(Default)]
struct Kept {
    session: Option<SessionId>,
    ended: Mutex<bool>,
    /// The thumbprints of the keys that stand.
    phones: BTreeSet<[u8; 32]>,
}

impl Registers for Kept {
    fn session(&self, id: SessionId) -> SessionState {
        match (Some(id) == self.session, *held(&self.ended)) {
            (true, false) => SessionState::Live,
            (true, true) => SessionState::Ended,
            (false, _) => SessionState::Unknown,
        }
    }

    fn key_ended(&self, thumbprint: &proofs::Hash) -> bool {
        !self.phones.contains(thumbprint.as_bytes())
    }

    fn platform_covers(&self, assertion: &str, session: &str, _: &[u8]) -> bool {
        session == "operator-7" && !assertion.is_empty()
    }
}

/// The cell.
pub struct Bank {
    /// Its ID.
    pub cell: CellId,
    /// The phone of the customer.
    pub phone: Phone,
    token_key: Phone,
    party: PartyId,
    session: SessionId,
    kept: Arc<Kept>,
    /// The shared store of all instances.
    pub shared: MemoryShared,
    /// The key service of all instances.
    pub service: Arc<MemoryKeys>,
}

impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}

impl Bank {
    /// A cell with fresh keys.
    #[must_use]
    pub fn new() -> Self {
        let clock = Still(at(NOW));
        let random = Counted::default();
        let cell = CellId::new(&clock, &random);
        let phone = Phone::new();
        let session = SessionId::new(&clock, &random);
        let thumbprint = proofs::PersonKey::new(&phone.public()).sure().thumbprint();
        let kept = Arc::new(Kept {
            session: Some(session),
            ended: Mutex::new(false),
            phones: BTreeSet::from([*thumbprint.as_bytes()]),
        });
        Self {
            cell,
            phone,
            token_key: Phone::new(),
            party: PartyId::new(&clock, &random),
            session,
            kept,
            shared: MemoryShared::default(),
            service: Arc::default(),
        }
    }

    /// Ends the session of the customer.
    pub fn end_session(&self) {
        *held(&self.kept.ended) = true;
    }

    /// The setup of one program of the cell.
    #[must_use]
    pub fn setup(&self, part: &str) -> Setup {
        let cell = self.cell;
        Setup {
            identity_issuer: format!("spiffe://{cell}.test/identity"),
            staff_issuer: format!("spiffe://{cell}.test/staff/staff"),
            tolerance: Duration::from_secs(1),
            home: Home {
                cell,
                env: Env::Test,
                part: Part::named(part).sure(),
            },
        }
    }

    /// The keys that sign session tokens.
    #[must_use]
    pub fn token_keys(&self) -> Keys {
        let issuer = word(&format!("spiffe://{}.test/identity", self.cell));
        let cell = word(&self.cell.to_string());
        let public = self.token_key.public();
        let key = Key::new::<Session>(
            word("token-1"),
            Algorithm::Es256,
            issuer,
            cell,
            Env::Test,
            &public,
        );
        Keys::new(vec![key.sure()]).sure()
    }

    /// The name and the public key of the one that signs tokens, as an installation lists them.
    #[must_use]
    pub fn token_public(&self) -> (String, Vec<u8>) {
        ("token-1".to_owned(), self.token_key.public())
    }

    /// These keys, as `api` asks for them.
    pub fn exchanged_keys(&self) -> TokenKeys {
        let keys = Arc::new(self.token_keys());
        Box::new(move || Some(keys.clone()))
    }

    /// The registers of sessions and phone keys.
    #[must_use]
    pub fn registers(&self) -> Arc<dyn Registers> {
        self.kept.clone()
    }

    /// The configuration of the `api` of this cell.
    #[must_use]
    pub fn config(&self, platform: &impl Gateway) -> Config {
        Config {
            setup: self.setup("api"),
            platform: platform.registered(),
            floor: Assurance::Al0,
            ussd: Vec::new(),
            most: 262_144,
            refusal_floor: Duration::from_millis(100),
        }
    }

    /// One instance of `api` with a channel key.
    pub fn api<G: Gateway + Clone>(
        &self,
        platform: &G,
        operations: &[&'static Operation],
        config: Config,
    ) -> Api<G, MemoryShared> {
        let api = Api::new(
            config,
            Outer {
                platform_keys: platform.clone(),
                shared: self.shared.clone(),
                token_keys: self.exchanged_keys(),
                registers: self.registers(),
                operations: operations.to_vec(),
                random: Arc::new(Counted::default()),
            },
        );
        api.turn_keys(self.service.as_ref(), at(NOW)).sure();
        api
    }

    /// The key document that `api` would have signed, with these further keys.
    pub fn document<G: Gateway>(
        &self,
        api: &Api<G, MemoryShared>,
        others: &[PublicEntry],
        now: i64,
    ) -> KeyDocument {
        api.key_document(self.service.as_ref(), others, at(now))
            .sure()
    }

    /// A call of the signed-in customer in the app.
    #[must_use]
    pub fn make(&self, op: &str, nonce: u64) -> Make {
        Make {
            op: op.to_owned(),
            content: b"{}".to_vec(),
            key: String::new(),
            made: NOW,
            nonce,
            channel: Channel::App,
            way: SignInWay::Pin,
            role: Role::Customer,
            token: true,
        }
    }

    fn token(&self, make: &Make) -> String {
        let thumbprint = proofs::PersonKey::new(&self.phone.public())
            .sure()
            .thumbprint();
        let bound = if make.channel == Channel::Ussd {
            "operator-7".to_owned()
        } else {
            b64(thumbprint.as_bytes())
        };
        let audience = Part::all().into_iter().filter(|p| p.name() != "ussd");
        let audience = audience.map(|p| word(&format!("spiffe://{}.test/{}", self.cell, p.name())));
        let iat = proofs::Instant::from_millis(u64::try_from(make.made).sure()).sure();
        let common = Common {
            iss: word(&format!("spiffe://{}.test/identity", self.cell)),
            aud: audience.collect(),
            cell: word(&self.cell.to_string()),
            env: Env::Test,
            iat,
            exp: proofs::Instant::from_millis(iat.as_millis().saturating_add(300_000)).sure(),
            jti: word("token-jti-1"),
        };
        let body = Session {
            subject: word(&self.party.to_string()),
            session: word(&self.session.to_string()),
            role: make.role,
            acting_for: None,
            bound_to: word(&bound),
            channel: make.channel,
            way: make.way,
            at: iat,
        };
        let draft =
            Draft::new::<Session>(Algorithm::Es256, &word("token-1"), &common, &body).sure();
        let signature = self.token_key.sign(draft.bytes());
        draft.sign(&signature).sure().as_str().to_owned()
    }

    /// The pass of a call.
    #[must_use]
    pub fn pass(&self, make: &Make) -> Vec<u8> {
        let content = b64(proofs::Hash::of(&make.content).as_bytes());
        let iat = proofs::Instant::from_millis(u64::try_from(make.made).sure()).sure();
        let mut nonce = [0; 16];
        for (to, from) in nonce.iter_mut().zip(make.nonce.to_be_bytes()) {
            *to = from;
        }
        let (iat, nonce, op) = (iat.write(), b64(&nonce), &make.op);
        if !make.token {
            let pass =
                format!(r#"{{"bh":"{content}","iat":"{iat}","nonce":"{nonce}","op":"{op}"}}"#);
            return pass.into_bytes();
        }
        let token = self.token(make);
        let signed = signed_bytes(&token, op, &content, &iat, &nonce).sure();
        let (key, signature) = if make.channel == Channel::Ussd {
            (String::new(), String::new())
        } else {
            (
                format!(r#","key":"{}""#, b64(&self.phone.public())),
                format!(r#","sig":"{}""#, b64(&self.phone.sign(&signed))),
            )
        };
        format!(
            r#"{{"bh":"{content}","iat":"{iat}"{key},"nonce":"{nonce}","op":"{op}"{signature},"token":"{token}"}}"#
        )
        .into_bytes()
    }

    /// Pass and content with what travels with them.
    #[must_use]
    pub fn inner(&self, make: &Make) -> Inner {
        Inner {
            pass: self.pass(make),
            language: "en".to_owned(),
            plugin: "send".to_owned(),
            digest: "digest-1".to_owned(),
            app_version: "1.0.0".to_owned(),
            key: make.key.clone(),
            approval: String::new(),
            content: make.content.clone(),
        }
    }

    /// A sealed call to the channel key that this document names.
    #[must_use]
    pub fn call(&self, document: &KeyDocument, make: &Make) -> (Vec<u8>, AnswerKey) {
        let channel = document.key(api::Purpose::Channel, at(make.made)).sure();
        seal(&channel.public, &self.cell.to_string(), &self.inner(make))
    }
}

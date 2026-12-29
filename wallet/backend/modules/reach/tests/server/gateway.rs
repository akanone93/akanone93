// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small simulator of the USSD gateway and of its line (`PLT-090`): it stands in until the
//! platform delivers the program. The cell's PIN service is played by `Vault`. The seal stands
//! in for HPKE; what counts here is what it is bound to.

use std::collections::{BTreeMap, BTreeSet};

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use proofs::{
    Algorithm, CellId, Common, Content, Draft, Env, Expected, Hash, Instant, Key, Keys, Phone,
    Statement, Text, Tolerance, Unchecked, UssdInput, Word,
};
use reach::ussd::{PageWords, asks_for_pin, secret_page};

pub(crate) const CELL: &str = "cel_01jv0000000000000000000000";
const GATEWAY: &str = "spiffe://cel_01jv0000000000000000000000.live/ussd";
const PIN_SERVICE: &str = "spiffe://cel_01jv0000000000000000000000.live/pin";
const IDENTITY: &str = "spiffe://cel_01jv0000000000000000000000.live/identity";
const NOW: &str = "2026-12-22T09:15:04.120Z";
const UNTIL: &str = "2026-12-22T09:17:04.120Z";

pub(crate) fn w<W: Word>(text: &str) -> W {
    W::read(text).unwrap_or_else(|_| panic!("a wrong sample: {text}"))
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Stopped {
    NoSession,
    NoSecretPage,
    PageDiffers,
    ReleaseNotApproved,
    PinWordOnOrdinaryPage,
}

#[expect(
    clippy::disallowed_methods,
    reason = "a signer outside of the cell has its own randomness"
)]
fn system_random() -> SystemRandom {
    SystemRandom::new()
}

struct Line {
    /// The text of the secret page that waits for digits, and its content.
    waiting: Option<(String, Vec<u8>)>,
}

pub(crate) struct Sealed {
    pub(crate) envelope: Vec<u8>,
    pub(crate) statement: String,
}

/// What the platform hands the gateway for a page with a secret.
#[derive(Clone)]
pub(crate) struct SecretStep {
    pub(crate) content: Vec<u8>,
    pub(crate) wanted: String,
    pub(crate) release: &'static str,
}

pub(crate) struct Gateway {
    signer: EcdsaKeyPair,
    seal: [u8; 32],
    lines: BTreeMap<String, Line>,
    approved: BTreeSet<&'static str>,
    pub(crate) words: PageWords,
    /// Signals for the watch.
    pub(crate) signals: Vec<&'static str>,
    /// Everything that left the gateway towards platform or phone.
    pub(crate) out: Vec<Vec<u8>>,
    made: u32,
}

impl Gateway {
    pub(crate) fn new(words: PageWords) -> Self {
        Self {
            signer: EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap(),
            seal: [7; 32],
            lines: BTreeMap::new(),
            approved: BTreeSet::from(["release-1"]),
            words,
            signals: Vec::new(),
            out: Vec::new(),
            made: 0,
        }
    }

    pub(crate) fn vault(&self) -> Vault {
        let public = self.signer.public_key().as_ref().to_vec();
        let key = Key::new::<UssdInput>(
            w("ussd-1"),
            Algorithm::Es256,
            w(GATEWAY),
            w(CELL),
            Env::Live,
            &public,
        );
        Vault {
            keys: Keys::new(vec![key.unwrap()]).unwrap(),
            seal: self.seal,
            used: BTreeSet::new(),
        }
    }

    fn sign(&mut self, body: &UssdInput) -> String {
        self.made += 1;
        let common = Common {
            iss: w(GATEWAY),
            aud: vec![w(IDENTITY), w(PIN_SERVICE)],
            cell: w(CELL),
            env: Env::Live,
            iat: w(NOW),
            exp: w(UNTIL),
            jti: w(&format!("01900000-0000-7000-8000-{:012}", self.made)),
        };
        let draft = Draft::new(Algorithm::Es256, &w("ussd-1"), &common, body).unwrap();
        let signature = self.signer.sign(&system_random(), draft.bytes()).unwrap();
        draft.sign(signature.as_ref()).unwrap().as_str().to_owned()
    }

    /// The operator says which number has dialled; only the gateway hears the operator.
    pub(crate) fn dialled(&mut self, session: &str, number: &str) -> String {
        let line = Line { waiting: None };
        self.lines.insert(session.to_owned(), line);
        let number: Phone = w(number);
        self.sign(&UssdInput::start(w(session), &number))
    }

    pub(crate) fn hung_up(&mut self, session: &str) {
        self.lines.remove(session);
    }

    pub(crate) fn is_open(&self, session: &str) -> bool {
        self.lines.contains_key(session)
    }

    /// An ordinary page passes unchanged, unless it asks for a PIN.
    pub(crate) fn ordinary(&mut self, session: &str, page: &str) -> Result<String, Stopped> {
        let line = self.lines.get_mut(session).ok_or(Stopped::NoSession)?;
        line.waiting = None;
        if asks_for_pin(page, &self.words) {
            self.signals.push("pin_word");
            self.lines.remove(session);
            return Err(Stopped::PinWordOnOrdinaryPage);
        }
        self.out.push(page.as_bytes().to_vec());
        Ok(page.to_owned())
    }

    /// The gateway writes the page itself and sends nothing if one character differs.
    pub(crate) fn secret(
        &mut self,
        session: &str,
        step: &SecretStep,
    ) -> Result<Vec<String>, Stopped> {
        if !self.lines.contains_key(session) {
            return Err(Stopped::NoSession);
        }
        let written = self.approved.contains(step.release).then(|| {
            let content = Content::read(&step.content).ok()?;
            secret_page(&content, &self.words).ok()
        });
        let why = match written {
            None => Stopped::ReleaseNotApproved,
            Some(Some(page)) if page.shown() == step.wanted => {
                let line = self.lines.get_mut(session).ok_or(Stopped::NoSession)?;
                line.waiting = Some((page.shown(), step.content.clone()));
                self.out.push(page.shown().into_bytes());
                return Ok(page.pages().to_vec());
            }
            Some(_) => Stopped::PageDiffers,
        };
        self.signals.push("page");
        self.lines.remove(session);
        Err(why)
    }

    /// Digits typed on the line: sealed at once; they stand nowhere afterwards.
    pub(crate) fn digits(&mut self, session: &str, digits: Vec<u8>) -> Result<Sealed, Stopped> {
        let line = self.lines.get_mut(session).ok_or(Stopped::NoSession)?;
        let (shown, content) = line.waiting.take().ok_or(Stopped::NoSecretPage)?;
        let bound = bound(session, &content, &shown);
        let key = RandomizedNonceKey::new(&AES_256_GCM, &self.seal).unwrap();
        let mut sealed = digits;
        let nonce = key
            .seal_in_place_append_tag(Aad::from(bound), &mut sealed)
            .unwrap();
        let mut envelope = nonce.as_ref().to_vec();
        envelope.append(&mut sealed);
        let statement = self.sign(&UssdInput::secret(w(session), &envelope));
        self.out.push(envelope.clone());
        self.out.push(statement.clone().into_bytes());
        Ok(Sealed {
            envelope,
            statement,
        })
    }
}

fn bound(session: &str, content: &[u8], shown: &str) -> Vec<u8> {
    let mut bound = Vec::new();
    for part in [session.as_bytes(), content, shown.as_bytes()] {
        bound.extend_from_slice(Hash::of(part).as_bytes());
    }
    bound
}

/// Why the cell does not take what it was given.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Refused {
    Statement,
    Seal,
}

/// The PIN service of the cell, as far as the line needs it.
pub(crate) struct Vault {
    keys: Keys,
    seal: [u8; 32],
    used: BTreeSet<String>,
}

impl Vault {
    fn statement(&mut self, text: &str) -> Result<Statement<proofs::Checked<UssdInput>>, Refused> {
        let cell: CellId = w(CELL);
        let expected = Expected {
            issuer: GATEWAY,
            audience: PIN_SERVICE,
            cell: &cell,
            env: Env::Live,
            now: w::<Instant>(NOW),
            tolerance: Tolerance::default(),
        };
        let received: Statement<Unchecked> = Statement::received(text.to_owned());
        let used = &mut self.used;
        let checked = received.check::<UssdInput>(&expected, &self.keys, |entry| {
            if used.insert(format!("{}", text.len()) + text) {
                entry.entered()
            } else {
                let other = Hash::of(b"used");
                entry.found(other)
            }
        });
        checked.map_err(|_| Refused::Statement)
    }

    /// Takes the start of a session for this number.
    pub(crate) fn start(
        &mut self,
        statement: &str,
        session: &str,
        number: &str,
    ) -> Result<(), Refused> {
        let checked = self.statement(statement)?;
        let proven = checked.body().proves_start(&w::<Text>(session), &w(number));
        proven.map_err(|_| Refused::Statement)
    }

    /// Opens an envelope for the content that the cell has made itself from its own facts.
    pub(crate) fn open(
        &mut self,
        sealed: &Sealed,
        session: &str,
        content: &[u8],
        shown: &str,
    ) -> Result<Vec<u8>, Refused> {
        let checked = self.statement(&sealed.statement)?;
        let session_word: Text = w(session);
        let proven = checked
            .body()
            .proves_secret(&session_word, &sealed.envelope);
        proven.map_err(|_| Refused::Statement)?;
        let (nonce, text) = sealed.envelope.split_at_checked(12).ok_or(Refused::Seal)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Refused::Seal)?;
        let key = RandomizedNonceKey::new(&AES_256_GCM, &self.seal).unwrap();
        let mut text = text.to_vec();
        let aad = Aad::from(bound(session, content, shown));
        let plain = key
            .open_in_place(nonce, aad, &mut text)
            .map_err(|_| Refused::Seal)?;
        Ok(plain.to_vec())
    }
}

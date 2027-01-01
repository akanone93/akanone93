// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form of a sealed call and of its answer
//! ([platform](../../../../docs/platform-integration.md) §4.3).

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use aws_lc_rs::digest::{SHA256, digest};
use rustls::crypto::aws_lc_rs::hpke::DH_KEM_P256_HKDF_SHA256_AES_256;
use rustls::crypto::hpke::{EncapsulatedSecret, Hpke as _, HpkePrivateKey};
use zeroize::Zeroizing;

use crate::hpke::{self, AES_256, Schedule};

/// The version of the form.
pub const VERSION: u8 = 1;
/// The name of its methods in the key document.
pub const METHOD: &str = "hpke-p256-hkdfsha256-aes256gcm";
/// The `info` of HPKE.
pub const INFO: &[u8] = b"wallet sealed call";
/// The length of a key ID, of the encapsulated key and of the tag of the AEAD.
const ID: usize = 8;
const ENC: usize = 65;
const TAG: usize = 16;
/// The first step of the padding.
const SMALLEST: usize = 256;

/// The ID of a channel key.
#[must_use]
pub fn key_id(public: &[u8]) -> [u8; ID] {
    let hash = digest(&SHA256, public);
    let mut id = [0; ID];
    for (to, from) in id.iter_mut().zip(hash.as_ref()) {
        *to = *from;
    }
    id
}

/// The bytes bound to a sealed text: cell, direction and version.
#[must_use]
pub fn bound(cell: &str, direction: &str) -> Vec<u8> {
    let mut out = Vec::new();
    push(&mut out, cell.as_bytes());
    push(&mut out, direction.as_bytes());
    out.push(VERSION);
    out
}

/// The size to which a plaintext of this size is padded: 256 B, 1, 4, 16, 64 KB and then
/// multiples of 64 KB.
#[must_use]
pub fn padded(size: usize) -> usize {
    const STEPS: [usize; 5] = [SMALLEST, 1024, 4096, 16_384, 65_536];
    let step = STEPS.into_iter().find(|step| size <= *step);
    step.unwrap_or_else(|| size.div_ceil(65_536).saturating_mul(65_536))
}

fn push(out: &mut Vec<u8>, field: &[u8]) {
    let length = u32::try_from(field.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(field);
}

fn pull<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (length, after) = rest.split_first_chunk::<4>()?;
    let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;
    let (field, after) = after.split_at_checked(length)?;
    *rest = after;
    Some(field)
}

/// What a call holds inside its seal.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Inner {
    /// The pass of the request.
    pub pass: Vec<u8>,
    /// The language.
    pub language: String,
    /// The plugin.
    pub plugin: String,
    /// The digest of its release.
    pub digest: String,
    /// The version of the app.
    pub app_version: String,
    /// The idempotency key of an operation that changes something; otherwise empty.
    pub key: String,
    /// The ID of an approval that was granted on another phone; otherwise empty.
    pub approval: String,
    /// The content.
    pub content: Vec<u8>,
}

impl core::fmt::Debug for Inner {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Inner(..)")
    }
}

impl Inner {
    fn fields(&self) -> [&[u8]; 8] {
        [
            &self.pass,
            self.language.as_bytes(),
            self.plugin.as_bytes(),
            self.digest.as_bytes(),
            self.app_version.as_bytes(),
            self.key.as_bytes(),
            self.approval.as_bytes(),
            &self.content,
        ]
    }

    /// The fields, each after its length, without padding: the body of a `direct` call.
    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for field in self.fields() {
            push(&mut out, field);
        }
        out
    }

    /// The fields and what follows them.
    fn split(mut rest: &[u8]) -> Option<(Self, &[u8])> {
        let text = |field: &[u8]| String::from_utf8(field.to_vec()).ok();
        let pass = pull(&mut rest)?.to_vec();
        let language = text(pull(&mut rest)?)?;
        let plugin = text(pull(&mut rest)?)?;
        let digest = text(pull(&mut rest)?)?;
        let app_version = text(pull(&mut rest)?)?;
        let key = text(pull(&mut rest)?)?;
        let approval = text(pull(&mut rest)?)?;
        let content = pull(&mut rest)?.to_vec();
        let inner = Self {
            pass,
            language,
            plugin,
            digest,
            app_version,
            key,
            approval,
            content,
        };
        Some((inner, rest))
    }

    /// Reads the body of a `direct` call, which has no padding.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Option<Self> {
        Self::split(bytes).and_then(|(inner, rest)| rest.is_empty().then_some(inner))
    }

    /// Reads a plaintext of a sealed call: the fields and zeros up to the step of their size.
    #[must_use]
    pub fn read_padded(bytes: &[u8]) -> Option<Self> {
        let (inner, rest) = Self::split(bytes)?;
        let used = bytes.len().checked_sub(rest.len())?;
        let zeros = rest.iter().all(|byte| *byte == 0);
        (zeros && bytes.len() == padded(used)).then_some(inner)
    }
}

/// A call taken apart.
#[derive(Clone, Copy)]
pub struct CallParts<'a> {
    /// The channel key that it names.
    pub key_id: [u8; ID],
    /// The encapsulated key.
    pub enc: &'a [u8],
    /// The sealed bytes.
    pub sealed: &'a [u8],
}

/// Nothing for another version or a call that is too short.
#[must_use]
pub fn split(call: &[u8]) -> Option<CallParts<'_>> {
    let (version, rest) = call.split_first()?;
    let (key_id, rest) = rest.split_first_chunk::<ID>()?;
    let (enc, sealed) = rest.split_at_checked(ENC)?;
    (*version == VERSION && sealed.len() > TAG).then_some(CallParts {
        key_id: *key_id,
        enc,
        sealed,
    })
}

/// Opens a call with a channel key. Nothing for every cause.
pub(crate) fn open(private: &[u8], parts: CallParts<'_>, cell: &str) -> Option<(Inner, AnswerKey)> {
    let enc = EncapsulatedSecret(parts.enc.to_vec());
    let secret = HpkePrivateKey::from(private.to_vec());
    let mut opener = DH_KEM_P256_HKDF_SHA256_AES_256
        .setup_opener(&enc, INFO, &secret)
        .ok()?;
    let plain = opener.open(&bound(cell, "call"), parts.sealed);
    // The key of the answer is derived whether or not the call opens, for the same work.
    let shared = hpke::received(private, parts.enc);
    let schedule = shared.and_then(|s| Schedule::new(&s, INFO, AES_256, 32));
    let plain = Zeroizing::new(plain.ok()?);
    let inner = Inner::read_padded(&plain)?;
    Some((inner, AnswerKey::new(&schedule?, cell)?))
}

/// The key of the one answer of a call, exported from its context. It seals once.
pub struct AnswerKey {
    key: Zeroizing<[u8; 32]>,
    nonce: [u8; 12],
    bound: Vec<u8>,
}

impl core::fmt::Debug for AnswerKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("AnswerKey(..)")
    }
}

impl AnswerKey {
    /// The key of the context of a call; both sides compute it.
    #[must_use]
    pub fn new(schedule: &Schedule, cell: &str) -> Option<Self> {
        let bound = bound(cell, "answer");
        let mut key = Zeroizing::new([0; 32]);
        let mut nonce = [0; 12];
        let mut out = Zeroizing::new([0; 44]);
        schedule.export(&bound, out.as_mut_slice())?;
        let (head, tail) = out.split_at_checked(32)?;
        key.copy_from_slice(head);
        nonce.copy_from_slice(tail);
        Some(Self { key, nonce, bound })
    }

    fn cipher(&self) -> Option<LessSafeKey> {
        let key = UnboundKey::new(&AES_256_GCM, self.key.as_slice()).ok()?;
        Some(LessSafeKey::new(key))
    }

    /// `version ‖ sealed(status, content, padding)`.
    #[must_use]
    pub fn seal(self, status: u8, content: &[u8]) -> Option<Vec<u8>> {
        let mut plain = vec![status];
        push(&mut plain, content);
        plain.resize(padded(plain.len()), 0);
        self.cipher()?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(self.nonce),
                Aad::from(&self.bound),
                &mut plain,
            )
            .ok()?;
        Some([&[VERSION][..], &plain].concat())
    }

    /// What the app does with an answer: status and content; nothing for another one.
    #[must_use]
    pub fn open(&self, answer: &[u8]) -> Option<(u8, Vec<u8>)> {
        let (version, sealed) = answer.split_first()?;
        let mut buffer = Zeroizing::new(sealed.to_vec());
        let plain = self
            .cipher()?
            .open_in_place(
                Nonce::assume_unique_for_key(self.nonce),
                Aad::from(&self.bound),
                &mut buffer,
            )
            .ok()?;
        let (status, mut rest) = plain.split_first()?;
        let content = pull(&mut rest)?;
        (*version == VERSION).then(|| (*status, content.to_vec()))
    }
}

/// The length of the refusal of a call that is not answered under its context: that of the
/// shortest sealed answer.
pub const REFUSAL_LENGTH: usize = 1 + SMALLEST + TAG;

/// The one refusal of a call that cannot be opened or may not be told apart from such a one:
/// the form of a short answer, filled with random bytes.
#[must_use]
pub fn refusal(random: &dyn kit_ids::Random) -> Vec<u8> {
    let mut out = vec![0; REFUSAL_LENGTH];
    random.fill(&mut out);
    if let Some(first) = out.first_mut() {
        *first = VERSION;
    }
    out
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The key document (`PLT-072`, `PLT-083`, `SCR-036`): signed by one of the two cell roots, with
//! a number that only goes up. The root is never in this program.

use kit_ids::Instant;
use proofs::{Env, Object, Value, Word as _};

use crate::b64;
use crate::jose;
use crate::sealed::{METHOD, VERSION};

/// The type of the document in its header.
pub const DOCUMENT_TYPE: &str = "wallet-keys";
/// The longest document.
const LONGEST: usize = 16 * 1024;

/// What a public key of the document is for. Each serves one purpose (`PLT-081`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Opens sealed calls (K-02).
    Channel,
    /// Opens the sealed PIN (K-05).
    PinEnvelope,
    /// Signs the list of permitted releases (K-14).
    Releases,
}

impl Purpose {
    const WORDS: [(Self, &'static str); 3] = [
        (Self::Channel, "channel"),
        (Self::PinEnvelope, "pin-envelope"),
        (Self::Releases, "releases"),
    ];

    fn word(self) -> &'static str {
        let found = Self::WORDS.iter().find(|(purpose, _)| *purpose == self);
        found.map_or("", |(_, word)| word)
    }

    fn named(word: &str) -> Option<Self> {
        let found = Self::WORDS.iter().find(|(_, own)| *own == word);
        found.map(|(purpose, _)| *purpose)
    }
}

/// A public key with its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicEntry {
    /// What it is for.
    pub purpose: Purpose,
    /// Its ID, without blanks.
    pub id: String,
    /// The key.
    pub public: Vec<u8>,
    /// From this instant on it is not used, in milliseconds.
    pub end: i64,
}

/// What the document says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyDocument {
    /// The cell.
    pub cell: String,
    /// `test` or `live`.
    pub env: Env,
    /// Only goes up.
    pub number: u64,
    /// The versions of the sealed call.
    pub versions: Vec<String>,
    /// The methods.
    pub methods: Vec<String>,
    /// The public keys.
    pub keys: Vec<PublicEntry>,
}

/// A cell root key, kept outside of every program that serves calls.
pub trait Root {
    /// The name of the key.
    fn name(&self) -> String;
    /// ES256 over these bytes, 64 bytes.
    fn sign(&self, bytes: &[u8]) -> Option<Vec<u8>>;
}

/// One of the two roots that the reader has built in.
#[derive(Clone, Debug)]
pub struct TrustedRoot {
    /// Its name.
    pub name: String,
    /// Its public key, 65 bytes.
    pub public: Vec<u8>,
}

/// Why a document is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentFault {
    /// Size, form or type.
    Form,
    /// Not signed by one of the two roots.
    Signature,
    /// Another cell or environment.
    Cell,
    /// A lower number than the last one seen.
    Older,
    /// A weaker or unknown version or method.
    Weaker,
}

/// The versions that are accepted.
#[must_use]
pub fn known_versions() -> Vec<String> {
    vec![VERSION.to_string()]
}

impl KeyDocument {
    /// The key for this purpose that has not ended; nothing otherwise (`SCR-036`).
    #[must_use]
    pub fn key(&self, purpose: Purpose, now: Instant) -> Option<&PublicEntry> {
        let fits = |key: &&PublicEntry| key.purpose == purpose && key.end > now.unix_millis();
        self.keys.iter().filter(fits).max_by_key(|key| key.end)
    }

    fn payload(&self) -> Option<String> {
        let mut object = Object::new();
        let keys = self.keys.iter().map(|key| {
            let public = b64::encode(&key.public);
            format!("{} {} {public} {}", key.purpose.word(), key.id, key.end)
        });
        let members = [
            ("cell", Value::Text(self.cell.clone())),
            ("env", Value::Text(self.env.write())),
            ("number", Value::Text(self.number.to_string())),
            ("versions", Value::List(self.versions.clone())),
            ("methods", Value::List(self.methods.clone())),
            ("keys", Value::List(keys.collect())),
        ];
        for (name, value) in members {
            object.put(name, value).ok()?;
        }
        Some(object.write())
    }

    /// The signed document.
    #[must_use]
    pub fn sign(&self, root: &dyn Root) -> Option<String> {
        let header = serde_json::json!({
            "alg": "ES256", "kid": root.name(), "typ": DOCUMENT_TYPE,
        });
        let header = b64::encode(header.to_string().as_bytes());
        let signed = format!("{header}.{}", b64::encode(self.payload()?.as_bytes()));
        let signature = root.sign(signed.as_bytes())?;
        Some(format!("{signed}.{}", b64::encode(&signature)))
    }
}

fn entry(text: &str) -> Option<PublicEntry> {
    let mut words = text.split(' ');
    let entry = PublicEntry {
        purpose: Purpose::named(words.next()?)?,
        id: words.next()?.to_owned(),
        public: b64::decode(words.next()?)?,
        end: words.next()?.parse().ok()?,
    };
    words.next().is_none().then_some(entry)
}

fn parse(payload: &[u8]) -> Option<KeyDocument> {
    let mut object = Object::read(payload, LONGEST).ok()?;
    if object.write().as_bytes() != payload {
        return None;
    }
    let mut text = |name| match object.take(name) {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    };
    let (cell, env, number) = (text("cell")?, text("env")?, text("number")?);
    let mut list = |name| match object.take(name) {
        Some(Value::List(list)) => Some(list),
        _ => None,
    };
    let (versions, methods, keys) = (list("versions")?, list("methods")?, list("keys")?);
    object.finish().ok()?;
    Some(KeyDocument {
        cell,
        env: Env::read(&env).ok()?,
        number: number.parse().ok()?,
        versions,
        methods,
        keys: keys.iter().map(|key| entry(key)).collect::<Option<_>>()?,
    })
}

/// What the reader of a document knows.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    /// The two roots that are built in.
    pub roots: &'a [TrustedRoot; 2],
    /// The cell.
    pub cell: &'a str,
    /// The environment.
    pub env: Env,
    /// The highest number that was seen.
    pub last: u64,
}

impl Reader<'_> {
    /// Reads a document as the app and the PIN service do.
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn read(&self, document: &str) -> Result<KeyDocument, DocumentFault> {
        let compact = jose::read(document, LONGEST).ok_or(DocumentFault::Form)?;
        if compact.typ != DOCUMENT_TYPE {
            return Err(DocumentFault::Form);
        }
        let root = self.roots.iter().find(|root| root.name == compact.kid);
        if !root.is_some_and(|root| compact.signed_by(&root.public)) {
            return Err(DocumentFault::Signature);
        }
        let found = parse(&compact.payload).ok_or(DocumentFault::Form)?;
        if found.cell != self.cell || found.env != self.env {
            return Err(DocumentFault::Cell);
        }
        if found.number < self.last {
            return Err(DocumentFault::Older);
        }
        let all = |named: &[String], known: &[String]| {
            !named.is_empty() && named.iter().all(|name| known.contains(name))
        };
        if !all(&found.versions, &known_versions()) || !all(&found.methods, &[METHOD.to_owned()]) {
            return Err(DocumentFault::Weaker);
        }
        Ok(found)
    }
}

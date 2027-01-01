// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists from which a part fills its copies (`ARC-087`, `IDN-054`, `IDN-051`): keys
//! of tokens, ended sessions, persons and thumbprints of keys. No list holds a key of a person.
//! The part checks the signature, the cell and the number itself and only then writes. Lists of the rights of staff
//! are not taken: the signatures of the access administrators cannot be checked from what
//! `staff` publishes (`STF-020`), and the word of `staff` alone does not count.
//!
//! A list is a canonical object with `cell`, `env`, `owner`, `n`, `at`, `items` and `sig`
//! ([proofs](../../../../docs/contracts/proofs.md) §2.4). The key that signs it is installed
//! in each part. An item is `kind;value` or `token;name;key`.

use std::fmt::Write as _;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
#[cfg(feature = "store")]
use kit_db::{At, Context, DbError, Owner, RowId, Tx};
use kit_ids::{Instant, PartyId, SessionId};
use proofs::{Env, Object, PersonKey, Value, Word as _};

use crate::b64;
use crate::peer::Home;

/// The longest accepted list, in bytes: its Base64 text fits one field of an answer.
pub const LONGEST_LIST: usize = 49_152;
const DOMAIN: &[u8] = b"wallet copy 1\0";

#[cfg(feature = "store")]
kit_db::shared_queries! {
    list = list_checks;
    /// The number of the last list.
    read ListNumber = "queries/list_number.sql": (&'a str) -> (i64);
    /// Takes the next list.
    take TakeList = "queries/take_list.sql": (&'a str, i64, At, &'a str) -> (bool);
}

/// Who signs lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListOwner {
    /// `identity`: persons.
    Identity,
    /// `staff`: the staff.
    Staff,
}

impl ListOwner {
    /// Both.
    pub const ALL: [Self; 2] = [Self::Identity, Self::Staff];

    /// The name in the list and in the database.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::Staff => "staff",
        }
    }
}

/// The installed keys that sign lists, each 65 bytes. An owner without one is not believed.
#[derive(Clone, Default)]
pub struct ListKeys {
    /// Of `identity`.
    pub identity: Option<Vec<u8>>,
    /// Of `staff`.
    pub staff: Option<Vec<u8>>,
}

impl ListKeys {
    fn of(&self, owner: ListOwner) -> Option<&[u8]> {
        match owner {
            ListOwner::Identity => self.identity.as_deref(),
            ListOwner::Staff => self.staff.as_deref(),
        }
    }
}

/// Why a list changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListFault {
    /// Size or form, or an item that cannot be read.
    Form,
    /// Another owner, cell or environment than expected.
    Scope,
    /// Not signed by the key of its owner.
    Signature,
    /// Not the next number, or a time that goes back or lies ahead.
    Number,
    /// The database did not take it.
    Database,
}

#[cfg(feature = "store")]
impl From<DbError> for ListFault {
    fn from(_: DbError) -> Self {
        Self::Database
    }
}

/// A list whose form, scope and signature have been checked.
pub struct CheckedList {
    owner: ListOwner,
    number: i64,
    at: Instant,
    items: Vec<ListItem>,
}

impl CheckedList {
    /// Who signed it.
    #[must_use]
    pub const fn owner(&self) -> ListOwner {
        self.owner
    }

    /// The number of the list.
    #[must_use]
    pub const fn number(&self) -> i64 {
        self.number
    }

    /// Up to when it is complete.
    #[must_use]
    pub const fn at(&self) -> Instant {
        self.at
    }

    /// What has ended, and the new keys of tokens.
    #[must_use]
    pub fn items(&self) -> &[ListItem] {
        &self.items
    }
}

fn text(object: &mut Object, name: &str) -> Result<String, ListFault> {
    match object.take(name) {
        Some(Value::Text(text)) => Ok(text),
        _ => Err(ListFault::Form),
    }
}

/// The bytes that the owner signs: the canonical object without `sig`.
#[must_use]
pub fn list_bytes(unsigned: &str) -> Vec<u8> {
    [DOMAIN, unsigned.as_bytes()].concat()
}

fn hex_of(bytes: &[u8]) -> Option<String> {
    let mut text = String::new();
    for byte in bytes {
        write!(text, "{byte:02x}").ok()?;
    }
    Some(text)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

/// One entry of a list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ListItem {
    /// A session has ended.
    Session(SessionId),
    /// `identity` has ended a person.
    Person(PartyId),
    /// `identity` takes the end of a person back.
    PersonBack(PartyId),
    /// A key of a phone or browser has ended.
    Thumbprint(proofs::Hash),
    /// A key that signs session tokens: its name and the public key.
    Token(String, Vec<u8>),
    /// A key that signs session tokens has ended.
    TokenEnd(String),
}

fn plain(name: &str) -> bool {
    let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    !name.is_empty() && name.len() <= 100 && name.bytes().all(ok)
}

impl ListItem {
    /// The words of the item in a list; nothing for a name or key without a form.
    fn words(&self) -> Option<String> {
        Some(match self {
            Self::Session(id) => format!("session;{id}"),
            Self::Person(id) => format!("person;{id}"),
            Self::PersonBack(id) => format!("person_back;{id}"),
            Self::Thumbprint(hash) => format!("thumbprint;{}", b64::encode(hash.as_bytes())),
            Self::Token(name, public) => {
                PersonKey::new(public).ok()?;
                format!("token;{};{}", plain(name).then_some(name)?, hex_of(public)?)
            }
            Self::TokenEnd(name) => format!("token_end;{}", plain(name).then_some(name)?),
        })
    }

    fn read(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split(';').collect();
        Some(match words.as_slice() {
            ["session", id] => Self::Session(SessionId::parse(id).ok()?),
            ["person", id] => Self::Person(PartyId::parse(id).ok()?),
            ["person_back", id] => Self::PersonBack(PartyId::parse(id).ok()?),
            ["thumbprint", print] => Self::Thumbprint(proofs::Hash::read(print).ok()?),
            ["token", name, public] if plain(name) => {
                let public = unhex(public)?;
                PersonKey::new(&public).ok()?;
                Self::Token((*name).to_owned(), public)
            }
            ["token_end", name] if plain(name) => Self::TokenEnd((*name).to_owned()),
            _ => return None,
        })
    }

    /// The item as the database takes it. Names hold only letters, digits, `-` and `_`, so the
    /// text needs no escaping.
    #[cfg(feature = "store")]
    fn row(&self) -> Option<String> {
        let uuid = |id: [u8; 16]| hex_of(RowId::new(id).as_bytes());
        let (kind, id, public) = match self {
            Self::Session(id) => ("session", uuid(id.to_bytes())?, None),
            Self::Person(id) => ("person", uuid(id.to_bytes())?, None),
            Self::PersonBack(id) => ("person_back", uuid(id.to_bytes())?, None),
            Self::Thumbprint(hash) => ("thumbprint", hex_of(hash.as_bytes())?, None),
            Self::Token(name, public) => ("token", name.clone(), Some(hex_of(public)?)),
            Self::TokenEnd(name) => ("token_end", name.clone(), None),
        };
        let public = public.map_or_else(String::new, |key| format!(",\"public\":\"{key}\""));
        Some(format!("{{\"kind\":\"{kind}\",\"id\":\"{id}\"{public}}}"))
    }
}

const fn env_name(env: Env) -> &'static str {
    match env {
        Env::Test => "test",
        Env::Live => "live",
    }
}

/// The list number `n` of an owner, complete up to `at`, as every part takes it. `sign` signs
/// the bytes with the key of the lists of this owner.
///
/// # Errors
/// `Form` for an item without a form, a number that is not positive or a list that is too long;
/// `Signature` if `sign` gives no signature of 64 bytes.
pub fn make_list(
    owner: ListOwner,
    home: Home,
    n: i64,
    at: Instant,
    items: &[ListItem],
    sign: &dyn Fn(&[u8]) -> Option<Vec<u8>>,
) -> Result<Vec<u8>, ListFault> {
    let at = u64::try_from(at.unix_millis()).ok();
    let at = at.and_then(|millis| proofs::Instant::from_millis(millis).ok());
    if n <= 0 {
        return Err(ListFault::Form);
    }
    let mut object = Object::new();
    let texts = [
        ("at", at.ok_or(ListFault::Form)?.write()),
        ("cell", home.cell.to_string()),
        ("env", env_name(home.env).to_owned()),
        ("n", n.to_string()),
        ("owner", owner.name().to_owned()),
    ];
    for (name, value) in texts {
        let value = Value::Text(value);
        object.put(name, value).map_err(|_| ListFault::Form)?;
    }
    if !items.is_empty() {
        let words: Option<Vec<String>> = items.iter().map(ListItem::words).collect();
        let words = Value::List(words.ok_or(ListFault::Form)?);
        object.put("items", words).map_err(|_| ListFault::Form)?;
    }
    let signature = sign(&list_bytes(&object.write()));
    let signature = signature.filter(|signature| signature.len() == 64);
    let signature = Value::Text(b64::encode(&signature.ok_or(ListFault::Signature)?));
    object.put("sig", signature).map_err(|_| ListFault::Form)?;
    let list = object.write().into_bytes();
    if list.len() > LONGEST_LIST {
        return Err(ListFault::Form);
    }
    Ok(list)
}

const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// A list as the field of an answer carries it: Base64 with padding.
#[must_use]
pub fn list_text(list: &[u8]) -> String {
    let mut text = String::new();
    for chunk in list.chunks(3) {
        let byte = |at: usize| u32::from(chunk.get(at).copied().unwrap_or(0));
        let pool = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for (at, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let place = usize::try_from((pool >> shift) & 63).unwrap_or(0);
            let sign = SIGNS.get(place).filter(|_| at <= chunk.len());
            text.push(sign.map_or('=', |sign| char::from(*sign)));
        }
    }
    text
}

/// The list of such a text; nothing for any other text.
#[must_use]
pub fn list_of_text(text: &str) -> Option<Vec<u8>> {
    let mut list = Vec::new();
    let (mut pool, mut bits) = (0_u32, 0_u32);
    for byte in text.trim_end_matches('=').bytes() {
        let place = SIGNS.iter().position(|sign| *sign == byte)?;
        pool = ((pool << 6) | u32::try_from(place).ok()?) & 0x00ff_ffff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            list.push(u8::try_from((pool >> bits) & 0xff).ok()?);
        }
    }
    (list_text(&list) == text).then_some(list)
}

/// Checks form, scope and signature of a list of this owner. It writes nothing.
///
/// # Errors
/// The first check that was not passed.
pub fn check_list(
    list: &[u8],
    owner: ListOwner,
    home: Home,
    keys: &ListKeys,
) -> Result<CheckedList, ListFault> {
    let form = |_| ListFault::Form;
    let mut object = Object::read(list, LONGEST_LIST).map_err(form)?;
    if object.write().as_bytes() != list {
        return Err(ListFault::Form);
    }
    let signature = text(&mut object, "sig")?;
    let signature = b64::decode::<64>(&signature).ok_or(ListFault::Form)?;
    let signed = list_bytes(&object.write());
    let key = keys.of(owner).ok_or(ListFault::Signature)?;
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, key)
        .verify(&signed, &signature)
        .map_err(|_| ListFault::Signature)?;
    if text(&mut object, "owner")? != owner.name()
        || text(&mut object, "cell")? != home.cell.to_string()
        || text(&mut object, "env")? != env_name(home.env)
    {
        return Err(ListFault::Scope);
    }
    let number = text(&mut object, "n")?;
    let number = number.parse::<i64>().ok().filter(|n| *n > 0);
    let at = proofs::Instant::read(&text(&mut object, "at")?).map_err(form)?;
    let at = i64::try_from(at.as_millis()).ok();
    let at = at.and_then(|millis| Instant::from_unix_millis(millis).ok());
    let items = match object.take("items") {
        None => Vec::new(),
        Some(Value::List(items)) => items,
        Some(Value::Text(_)) => return Err(ListFault::Form),
    };
    object.finish().map_err(form)?;
    let items: Option<Vec<ListItem>> = items.iter().map(|one| ListItem::read(one)).collect();
    Ok(CheckedList {
        owner,
        number: number.ok_or(ListFault::Form)?,
        at: at.ok_or(ListFault::Form)?,
        items: items.ok_or(ListFault::Form)?,
    })
}

/// The number of the last list that the module has taken from this owner; 0 before the first.
///
/// # Errors
/// What the database says.
#[cfg(feature = "store")]
pub async fn last_list<M: Owner>(
    context: &mut Context,
    _: M,
    owner: ListOwner,
) -> Result<i64, ListFault> {
    let found = context
        .read_boxed(move |rx| {
            Box::pin(async move { rx.optional::<ListNumber<M>>((owner.name(),)).await })
        })
        .await?;
    Ok(found.map_or(0, |(number,)| number))
}

/// Writes a checked list in the transaction of the caller, which commits only if the database
/// takes it. It takes the next number only.
///
/// # Errors
/// `Number` for any other number or a time that goes back; `Database`.
#[cfg(feature = "store")]
pub async fn write_list<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    list: &CheckedList,
) -> Result<(), ListFault> {
    let rows: Option<Vec<String>> = list.items.iter().map(ListItem::row).collect();
    let items = format!("[{}]", rows.ok_or(ListFault::Form)?.join(","));
    let values = (
        list.owner().name(),
        list.number,
        At(list.at),
        items.as_str(),
    );
    match tx.take::<TakeList<M>>(values).await?.first() {
        Some((true,)) => Ok(()),
        _ => Err(ListFault::Number),
    }
}

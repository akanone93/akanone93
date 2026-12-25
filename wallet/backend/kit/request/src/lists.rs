// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists from which a part fills its copies (`ARC-087`, `IDN-054`, `IDN-051`): keys
//! of tokens, keys of phones and browsers, ended sessions and persons. The part checks the
//! signature, the cell and the number itself and only then writes. Lists of the rights of staff
//! are not taken: the signatures of the access administrators cannot be checked from what
//! `staff` publishes (`STF-020`), and the word of `staff` alone does not count.
//!
//! A list is a canonical object with `cell`, `env`, `owner`, `n`, `at`, `items` and `sig`. The
//! key that signs it is installed in each part. An item is `kind;value` or `token;name;key`.

use std::fmt::Write as _;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_db::{At, Context, DbError, Migration, Owner, RowId, Tx};
use kit_ids::{Instant, PartyId, SessionId};
use proofs::{Env, Object, PersonKey, Value, Word as _};

use crate::b64;
use crate::peer::Home;

/// The tables of the lists in every module. It comes after the migrations of the kit.
pub const LISTS_MIGRATION: Migration = Migration::new(
    10,
    "0010_lists",
    include_str!("../migrations/0010_lists.sql"),
);

/// The longest accepted list, in bytes.
pub const LONGEST_LIST: usize = 1 << 20;
const DOMAIN: &[u8] = b"wallet copy 1\0";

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
    items: String,
}

impl CheckedList {
    /// The number of the list.
    #[must_use]
    pub const fn number(&self) -> i64 {
        self.number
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

/// One item as the database takes it. Names hold only letters, digits, `-` and `_`, so the text
/// needs no escaping.
fn item(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split(';').collect();
    let row = |id: &[u8; 16]| RowId::new(*id).as_bytes().to_owned();
    let uuid = |id: [u8; 16]| hex_of(&row(&id));
    let plain = |name: &str| {
        let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
        !name.is_empty() && name.len() <= 100 && name.bytes().all(ok)
    };
    let thumbprint = |public: &[u8]| {
        let key = PersonKey::new(public).ok()?;
        hex_of(key.thumbprint().as_bytes())
    };
    let (kind, id, public) = match words.as_slice() {
        ["session", id] => (
            "session",
            uuid(SessionId::parse(id).ok()?.to_bytes())?,
            None,
        ),
        [kind @ ("person" | "person_back"), id] => {
            (*kind, uuid(PartyId::parse(id).ok()?.to_bytes())?, None)
        }
        ["key", public] => ("key", thumbprint(&unhex(public)?)?, Some(*public)),
        ["key_end", print] => {
            let print = unhex(print).filter(|print| print.len() == 32)?;
            ("key_end", hex_of(&print)?, None)
        }
        ["token", name, public] if plain(name) => {
            PersonKey::new(&unhex(public)?).ok()?;
            ("token", (*name).to_owned(), Some(*public))
        }
        ["token_end", name] if plain(name) => ("token_end", (*name).to_owned(), None),
        _ => return None,
    };
    let public = public.map_or_else(String::new, |key| format!(",\"public\":\"{key}\""));
    Some(format!("{{\"kind\":\"{kind}\",\"id\":\"{id}\"{public}}}"))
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
    let env = match home.env {
        Env::Test => "test",
        Env::Live => "live",
    };
    if text(&mut object, "owner")? != owner.name()
        || text(&mut object, "cell")? != home.cell.to_string()
        || text(&mut object, "env")? != env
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
    let items: Option<Vec<String>> = items.iter().map(|one| item(one)).collect();
    Ok(CheckedList {
        owner,
        number: number.ok_or(ListFault::Form)?,
        at: at.ok_or(ListFault::Form)?,
        items: format!("[{}]", items.ok_or(ListFault::Form)?.join(",")),
    })
}

/// The number of the last list that the module has taken from this owner; 0 before the first.
///
/// # Errors
/// What the database says.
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
pub async fn write_list<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    list: &CheckedList,
) -> Result<(), ListFault> {
    let values = (
        list.owner.name(),
        list.number,
        At(list.at),
        list.items.as_str(),
    );
    match tx.take::<TakeList<M>>(values).await?.first() {
        Some((true,)) => Ok(()),
        _ => Err(ListFault::Number),
    }
}

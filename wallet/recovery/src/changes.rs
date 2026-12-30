// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changes of phone, PIN, address, limit and consent (RCV-009). A change counts only with a
//! genuine PIN proof of that person over exactly that change; every other one is undone, and the
//! person is asked at the next sign-in.

use std::collections::{BTreeMap, BTreeSet};

use proofs::{Hash, Instant, Object, PinPurpose, SignedBytes};
use wallet_verify::put;

use crate::Fault;
use crate::model::sealed_bytes;
use crate::ports::{Keyring, Trust};
use crate::witnessed::Change;

/// What of a person can be changed.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Attribute {
    /// The phone number.
    Phone,
    /// The PIN.
    Pin,
    /// The address.
    Address,
    /// A limit of the person's own.
    Limit,
    /// A consent.
    Consent,
}

impl Attribute {
    /// The written form.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Pin => "pin",
            Self::Address => "address",
            Self::Limit => "limit",
            Self::Consent => "consent",
        }
    }
}

/// A table of the old cell that holds such a value, as the installation names it.
pub struct Tracked {
    /// Schema and name.
    pub table: String,
    /// What it holds.
    pub attribute: Attribute,
    /// The column with the person.
    pub party: String,
    /// The columns that tell one value of a person from another, such as the period of a limit.
    pub key: Vec<String>,
    /// The column with the value.
    pub value: String,
    /// The column with the sealed PIN proof.
    pub proof: String,
    /// The column with the time of the change in ms.
    pub at_ms: String,
}

/// A value as the new cell gets it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Profile {
    /// The person.
    pub party: String,
    /// What it is.
    pub attribute: Attribute,
    /// Which of its kind.
    pub key: String,
    /// The last value with a proof; none if no value ever had one.
    pub value: Option<String>,
    /// Whether something was undone, so that the person is asked.
    pub ask: bool,
}

/// What a PIN proof names in `sh` for one change: it ties the proof to the cell, the person,
/// the thing and its new value.
///
/// # Errors
/// [`Fault::Form`].
pub fn change_hash(
    cell: &proofs::CellId,
    party: &str,
    attribute: Attribute,
    key: &str,
    value: &str,
) -> Result<Hash, Fault> {
    let mut content = Object::new();
    for (name, text) in [
        ("attribute", attribute.word()),
        ("key", key),
        ("party", party),
        ("value", value),
    ] {
        // An empty text is left out: a value without a key, or one that was emptied.
        put(&mut content, name, text).map_err(|_| Fault::Form)?;
    }
    Ok(SignedBytes::new(cell, content.write().as_bytes(), b"").hash())
}

struct Told<'a> {
    party: &'a str,
    key: String,
    value: &'a str,
}

fn told<'a>(change: &'a Change, tracked: &Tracked) -> Option<Told<'a>> {
    let column = |name: &String| change.row.get(name).map(String::as_str);
    let key: Option<Vec<&str>> = tracked.key.iter().map(column).collect();
    Some(Told {
        party: column(&tracked.party)?,
        key: key?.join("/"),
        value: column(&tracked.value)?,
    })
}

/// Whether the change has a genuine proof; the proof is noted, so that it counts once.
fn proven<T: Trust>(
    (change, tracked, told): (&Change, &Tracked, &Told<'_>),
    keys: &Keyring<T>,
    used: &mut BTreeSet<[u8; 32]>,
) -> Result<bool, Fault> {
    let Some(sealed) = change.row.get(&tracked.proof).and_then(|p| sealed_bytes(p)) else {
        return Ok(false);
    };
    let at = change.row.get(&tracked.at_ms).and_then(|t| t.parse().ok());
    let Some(at) = at.and_then(|ms| Instant::from_millis(ms).ok()) else {
        return Ok(false);
    };
    let Ok(statement) = String::from_utf8(keys.trust.unseal(&sealed)?) else {
        return Ok(false);
    };
    let once = *Hash::of(statement.as_bytes()).as_bytes();
    let Some(proof) = keys.pin(statement, at) else {
        return Ok(false);
    };
    let body = proof.body();
    let purpose = match tracked.attribute {
        Attribute::Pin => PinPurpose::Change,
        _ => PinPurpose::Approve,
    };
    let hash = change_hash(
        &keys.cell,
        told.party,
        tracked.attribute,
        &told.key,
        told.value,
    )?;
    Ok(proofs::Word::write(&body.subject) == told.party
        && body.purpose == purpose
        && body.signed_hash == hash
        && used.insert(once))
}

/// Every tracked value with what of it is proven.
pub(crate) fn resolve<T: Trust>(
    changes: &[Change],
    tracked: &[Tracked],
    keys: &Keyring<T>,
) -> Result<Vec<Profile>, Fault> {
    let mut all: BTreeMap<(String, Attribute, String), (Option<String>, bool)> = BTreeMap::new();
    let mut used = BTreeSet::new();
    for change in changes {
        for one in tracked.iter().filter(|t| t.table == change.table) {
            let Some(told) = told(change, one) else {
                continue;
            };
            let at = (told.party.to_owned(), one.attribute, told.key.clone());
            let (value, ask) = all.entry(at).or_default();
            if value.as_deref() == Some(told.value) {
                continue;
            }
            if proven((change, one, &told), keys, &mut used)? {
                *value = Some(told.value.to_owned());
            } else {
                *ask = true;
            }
        }
    }
    Ok(all
        .into_iter()
        .map(|((party, attribute, key), (value, ask))| Profile {
            party,
            attribute,
            key,
            value,
            ask,
        })
        .collect())
}

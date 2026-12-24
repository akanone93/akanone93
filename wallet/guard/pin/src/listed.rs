// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The contents of the signed lists. Each is one canonical object that names its list and what
//! it does, so that no signature for one list counts in another.

use proofs::{Algorithm, Hash, Object, PartyId, Text, Value, Word};

use crate::request::{List, ListChange};
use crate::store::lists::{ConnectorKey, StaffKey};

/// The longest accepted entry, in bytes. The list of weak PINs is the longest one.
const MOST: usize = 32 * 1024;

/// One entry, read but not believed.
pub(crate) enum Listed {
    AddStaffKey(StaffKey),
    EndStaffKey(Text),
    AddConfirmer {
        key: Hash,
        party: PartyId,
    },
    EndConfirmer(Hash),
    AddConnectorKey(ConnectorKey),
    EndConnectorKey(Text),
    Setting {
        name: String,
        version: u64,
        value: Vec<String>,
    },
}

impl Listed {
    /// Reads the exact bytes. Refuses an unknown or missing member, another list or change than
    /// the call names, and every form but the canonical one.
    pub(crate) fn read(list: List, change: ListChange, bytes: &[u8]) -> Option<Self> {
        let mut object = Object::read(bytes, MOST).ok()?;
        let named = (text(&mut object, "list")?, text(&mut object, "change")?);
        let change_name = match change {
            ListChange::Add => "add",
            ListChange::End => "end",
        };
        if named != (name(list).to_owned(), change_name.to_owned()) {
            return None;
        }
        let from = &mut object;
        let listed = match (list, change) {
            (List::StaffKey, ListChange::Add) => Self::AddStaffKey(StaffKey {
                credential: word(from, "kid")?,
                staff: word(from, "staff")?,
                public: point(from)?,
                rights: texts(from, "rights")?,
                from: word(from, "from")?,
                until: word(from, "until")?,
            }),
            (List::StaffKey, ListChange::End) => Self::EndStaffKey(word(from, "kid")?),
            (List::Confirmer, ListChange::Add) => Self::AddConfirmer {
                key: word(from, "key")?,
                party: word(from, "party")?,
            },
            (List::Confirmer, ListChange::End) => Self::EndConfirmer(word(from, "key")?),
            (List::ConnectorKey, ListChange::Add) => {
                let alg = word(from, "alg")?;
                Self::AddConnectorKey(ConnectorKey {
                    kid: word(from, "kid")?,
                    alg,
                    issuer: word(from, "iss")?,
                    public: match alg {
                        Algorithm::Es256 => point(from)?.to_vec(),
                        Algorithm::EdDsa => word::<Hash>(from, "x")?.as_bytes().to_vec(),
                    },
                })
            }
            (List::ConnectorKey, ListChange::End) => Self::EndConnectorKey(word(from, "kid")?),
            (List::Setting, ListChange::Add) => Self::Setting {
                name: text(from, "name")?,
                version: text(from, "version")?.parse().ok()?,
                value: texts(from, "value")?,
            },
            // A stop order is a statement of the watch, and a setting is only replaced.
            (List::Stop | List::StaffKeyList, _) | (List::Setting, ListChange::End) => return None,
        };
        object.finish().ok()?;
        Some(listed)
    }

    /// The object that the signed content must name.
    pub(crate) fn object(&self) -> String {
        match self {
            Self::AddStaffKey(StaffKey {
                credential: kid, ..
            })
            | Self::EndStaffKey(kid)
            | Self::AddConnectorKey(ConnectorKey { kid, .. })
            | Self::EndConnectorKey(kid) => kid.write(),
            Self::AddConfirmer { key, .. } | Self::EndConfirmer(key) => key.write(),
            Self::Setting { name, .. } => name.clone(),
        }
    }
}

/// The name of a list in its entries and in the database.
pub(crate) const fn name(list: List) -> &'static str {
    match list {
        List::StaffKey => "staff_key",
        List::Confirmer => "confirmer",
        List::ConnectorKey => "connector_key",
        List::Stop => "stop",
        List::Setting => "setting",
        List::StaffKeyList => "staff_key_list",
    }
}

fn text(from: &mut Object, name: &str) -> Option<String> {
    match from.take(name)? {
        Value::Text(text) => Some(text),
        Value::List(_) => None,
    }
}

fn texts(from: &mut Object, name: &str) -> Option<Vec<String>> {
    match from.take(name)? {
        Value::List(texts) => Some(texts),
        Value::Text(_) => None,
    }
}

fn word<W: Word>(from: &mut Object, name: &str) -> Option<W> {
    W::read(&text(from, name)?).ok()
}

/// The two coordinates `x` and `y` as an uncompressed point.
fn point(from: &mut Object) -> Option<[u8; 65]> {
    let (x, y): (Hash, Hash) = (word(from, "x")?, word(from, "y")?);
    let bytes = [&[4], x.as_bytes().as_slice(), y.as_bytes()].concat();
    bytes.try_into().ok()
}

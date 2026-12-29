// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions to `parties` and `consent`.

use kit_contract::Value;
use kit_program::ask::NotDone;
use serde_json::json;

use super::{
    ADD_RELATION, CHECK_CONSENT, CHECK_RIGHT, END_RELATION, FIND_BY_VALUE, GET_ACCOUNT, GET_MASKED,
    GET_NOTE, GET_PARTY, LIST_RELATIONS, Net, PUT_ACCOUNT, PUT_NOTE, keyed, text, unread,
};

/// What everybody may see of a party.
pub(crate) struct Masked {
    pub(crate) id: String,
    pub(crate) organisation: bool,
    /// The word of the state, such as `ACTIVE`.
    pub(crate) state: String,
    /// The number of the level.
    pub(crate) level: u8,
    pub(crate) name: Option<String>,
    pub(crate) phone: Option<String>,
}

impl Masked {
    pub(crate) fn active(&self) -> bool {
        self.state == "ACTIVE"
    }

    fn of(value: &Value) -> Option<Self> {
        let party = value.get("party")?;
        let kind = text(party, "kind")?;
        let level = text(party, "level")?;
        let level = match level.strip_prefix("PARTY_LEVEL_LEVEL")? {
            "0" => 0,
            "1" => 1,
            "2" => 2,
            "3" => 3,
            _ => return None,
        };
        Some(Self {
            id: text(party, "partyId")?,
            organisation: match kind.as_str() {
                "PARTY_KIND_PERSON" => false,
                "PARTY_KIND_ORGANISATION" => true,
                _ => return None,
            },
            state: text(party, "state")?
                .strip_prefix("PARTY_STATE_")?
                .to_owned(),
            level,
            name: text(party, "displayName"),
            phone: text(party, "phone"),
        })
    }
}

/// An account outside, as `parties` keeps it.
pub(crate) struct Outside {
    pub(crate) kind: String,
    pub(crate) institution: Option<String>,
    pub(crate) number: Option<String>,
    pub(crate) country: Option<String>,
}

/// The kinds of private texts.
#[derive(Clone, Copy)]
pub(crate) enum Text {
    TransferNote,
    InvoiceText,
    Label,
}

impl Text {
    const fn word(self) -> &'static str {
        match self {
            Self::TransferNote => "PARTY_NOTE_KIND_TRANSFER_NOTE",
            Self::InvoiceText => "PARTY_NOTE_KIND_INVOICE_TEXT",
            Self::Label => "PARTY_NOTE_KIND_LABEL",
        }
    }
}

/// The purpose under which a module keeps and reads what is its own.
const OWN: &str = "own_records";

impl Net {
    /// The masked view of a party, or nothing for an unknown one.
    pub(crate) async fn masked(&self, party: &str) -> Result<Option<Masked>, NotDone> {
        match self.read(GET_MASKED, json!({"partyId": party})).await {
            Ok(answer) => Masked::of(&answer).map(Some).ok_or_else(unread),
            Err(fault) if fault.is(1300) => Ok(None),
            Err(fault) => Err(fault),
        }
    }

    /// The registered fields of a party for a purpose.
    pub(crate) async fn fields(
        &self,
        party: &str,
        purpose: &str,
        fields: &[&str],
    ) -> Result<Value, NotDone> {
        let body = json!({"partyId": party, "purpose": purpose, "fields": fields});
        let mut answer = self.read(GET_PARTY, body).await?;
        answer.get_mut("data").map(Value::take).ok_or_else(unread)
    }

    /// Whether `person` may act for `whom` with this right, asked anew at each call.
    pub(crate) async fn right(
        &self,
        person: &str,
        whom: &str,
        right: &str,
    ) -> Result<bool, NotDone> {
        let body = json!({"partyId": person, "forRef": whom, "right": right});
        match self.read(CHECK_RIGHT, body).await {
            Ok(answer) => text(&answer, "relationId").map(|_| true).ok_or_else(unread),
            Err(fault) if fault.is(1318) || fault.is(1300) => Ok(false),
            Err(fault) => Err(fault),
        }
    }

    /// The parties with exactly this phone number.
    pub(crate) async fn by_phone(
        &self,
        number: &str,
        reason: &str,
    ) -> Result<Vec<String>, NotDone> {
        let body = json!({"kind": "PARTY_VALUE_KIND_PHONE", "value": number, "reasonCode": reason});
        let answer = self.read(FIND_BY_VALUE, body).await?;
        let matches = answer.get("matches").and_then(Value::as_array);
        let matches = matches.map_or(&[][..], Vec::as_slice);
        let ids = matches.iter().map(|found| text(found, "partyId"));
        ids.collect::<Option<_>>().ok_or_else(unread)
    }

    /// The active relations of a party or place: identifier, kind, from and to.
    pub(crate) async fn relations(
        &self,
        entity: &str,
    ) -> Result<Vec<(String, String, String, String)>, NotDone> {
        let mut found = Vec::new();
        let mut page: Option<String> = None;
        // A party with more relations than these pages hold gets no answer.
        for _ in 0..PAGES {
            let mut body = json!({"entityRef": entity, "state": "PARTY_RELATION_STATE_ACTIVE",
                "pageSize": 100});
            if let (Some(token), Some(fields)) = (page.take(), body.as_object_mut()) {
                fields.insert("pageToken".to_owned(), token.into());
            }
            let answer = self.read(LIST_RELATIONS, body).await?;
            let rows = answer.get("relations").and_then(Value::as_array);
            for row in rows.map_or(&[][..], Vec::as_slice) {
                let kind = text(row, "kind").ok_or_else(unread)?;
                let kind = kind
                    .strip_prefix("PARTY_RELATION_KIND_")
                    .ok_or_else(unread)?;
                let id = text(row, "relationId").ok_or_else(unread)?;
                let from = text(row, "fromRef").ok_or_else(unread)?;
                let to = text(row, "toRef").ok_or_else(unread)?;
                found.push((id, kind.to_owned(), from, to));
            }
            page = text(&answer, "nextPageToken");
            if page.is_none() {
                return Ok(found);
            }
        }
        Err(unread())
    }

    /// Adds a relation and gives its identifier.
    pub(crate) async fn relate(
        &self,
        key: [u8; 16],
        kind: &str,
        (from, to): (&str, &str),
        rights: &[&str],
    ) -> Result<String, NotDone> {
        let body = json!({"kind": format!("PARTY_RELATION_KIND_{kind}"), "fromRef": from,
            "toRef": to, "rights": rights});
        let answer = self.act(ADD_RELATION, &keyed(key)?, body).await?;
        let relation = answer.get("relation").ok_or_else(unread)?;
        text(relation, "relationId").ok_or_else(unread)
    }

    pub(crate) async fn unrelate(
        &self,
        key: [u8; 16],
        relation: &str,
        reason: &str,
    ) -> Result<(), NotDone> {
        let body = json!({"relationId": relation, "reasonCode": reason});
        self.act(END_RELATION, &keyed(key)?, body).await.map(|_| ())
    }

    /// Keeps the details of an account outside and gives their reference.
    pub(crate) async fn put_outside(
        &self,
        key: [u8; 16],
        owner: &str,
        account: &Outside,
    ) -> Result<String, NotDone> {
        let mut entry = serde_json::Map::new();
        let kind = format!("PARTY_EXTERNAL_ACCOUNT_KIND_{}", account.kind);
        entry.insert("kind".to_owned(), kind.into());
        let given = [
            ("institutionCode", &account.institution),
            ("number", &account.number),
            ("country", &account.country),
        ];
        for (name, value) in given {
            if let Some(value) = value {
                entry.insert(name.to_owned(), value.as_str().into());
            }
        }
        let body = json!({"ownerId": owner, "accounts": [entry], "purpose": OWN});
        let answer = self.act(PUT_ACCOUNT, &keyed(key)?, body).await?;
        let stored = answer.get("stored").and_then(|all| all.get(0));
        stored
            .and_then(|first| text(first, "externalAccountId"))
            .ok_or_else(unread)
    }

    /// The details behind a reference with their owner, or nothing if they are gone.
    pub(crate) async fn outside(
        &self,
        reference: &str,
    ) -> Result<Option<(String, Outside)>, NotDone> {
        let body = json!({"externalAccountId": reference, "purpose": OWN});
        let answer = match self.read(GET_ACCOUNT, body).await {
            Ok(answer) => answer,
            Err(fault) if fault.is(1320) => return Ok(None),
            Err(fault) => return Err(fault),
        };
        let read = || {
            let account = answer.get("account")?;
            let kind = text(account, "kind")?;
            let kind = kind.strip_prefix("PARTY_EXTERNAL_ACCOUNT_KIND_")?;
            let outside = Outside {
                kind: kind.to_owned(),
                institution: text(account, "institutionCode"),
                number: text(account, "number"),
                country: text(account, "country"),
            };
            Some((text(&answer, "ownerId")?, outside))
        };
        read().map(Some).ok_or_else(unread)
    }

    pub(crate) async fn put_note(
        &self,
        key: [u8; 16],
        owner: &str,
        kind: Text,
        content: &str,
    ) -> Result<String, NotDone> {
        let note = json!({"kind": kind.word(), "lines": [{"text": content}]});
        let body = json!({"ownerId": owner, "notes": [note], "purpose": OWN});
        let answer = self.act(PUT_NOTE, &keyed(key)?, body).await?;
        let id = answer.get("noteIds").and_then(|ids| ids.get(0));
        let id = id.and_then(Value::as_str).map(str::to_owned);
        id.ok_or_else(unread)
    }

    /// The owner and the text of a note, or nothing if it is gone.
    pub(crate) async fn note(&self, reference: &str) -> Result<Option<(String, String)>, NotDone> {
        let body = json!({"noteId": reference, "purpose": OWN});
        let answer = match self.read(GET_NOTE, body).await {
            Ok(answer) => answer,
            Err(fault) if fault.is(1320) => return Ok(None),
            Err(fault) => return Err(fault),
        };
        let read = || {
            let lines = answer.get("lines")?.as_array()?;
            let lines = lines
                .iter()
                .map(|line| text(line, "text").unwrap_or_default());
            let lines: Vec<String> = lines.collect();
            Some((text(&answer, "ownerId")?, lines.join("\n")))
        };
        read().map(Some).ok_or_else(unread)
    }

    /// The texts behind references in the same order. They are asked one after the other, as
    /// `parties` has no reading of many.
    pub(crate) async fn notes(&self, references: &[&str]) -> Result<Vec<Option<String>>, NotDone> {
        let mut texts = Vec::with_capacity(references.len());
        for reference in references {
            texts.push(self.note(reference).await?.map(|(_, text)| text));
        }
        Ok(texts)
    }

    /// Whether the party has consented to this purpose; `purpose` as in `GUARDIAN_CONSENT`.
    pub(crate) async fn consented(
        &self,
        party: &str,
        purpose: &str,
        receiver: Option<&str>,
        scope: &[&str],
    ) -> Result<bool, NotDone> {
        let mut body = json!({"partyId": party, "scope": scope,
            "purpose": format!("CONSENT_PURPOSE_{purpose}")});
        if let (Some(receiver), Some(fields)) = (receiver, body.as_object_mut()) {
            fields.insert("receiver".to_owned(), receiver.into());
        }
        let answer = self.read(CHECK_CONSENT, body).await?;
        // `false` is left out of an answer.
        Ok(answer.get("allowed").and_then(Value::as_bool) == Some(true))
    }
}

/// The most pages that one question reads.
const PAGES: u8 = 10;

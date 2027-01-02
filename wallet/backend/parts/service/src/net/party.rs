// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions to `parties` and `consent`.

use std::collections::BTreeMap;

use kit_contract::Value;
use kit_contract::Wire as _;
use kit_errors::codes::consent::Consent;
use kit_ids::StaffId;
use kit_program::ask::{NotDone, person};
use serde_json::json;

use super::{
    ADD_RELATION, CHECK_CONSENT, CHECK_HOLD, CHECK_RIGHT, CHECK_STAFF, COMPARE_NAME, END_RELATION,
    FIND_BY_VALUE, GET_ACCOUNT, GET_CARE, GET_MASKED, GET_NOTE, GET_PARTY, GET_RATING,
    LIST_RELATIONS, Net, OPEN_CASE, PUT_ACCOUNT, PUT_NOTE, keyed, step, text, unread,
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
    /// The language of its messages.
    pub(crate) language: Option<String>,
    /// Whether a verified number and a verified address are there.
    pub(crate) phone: bool,
    pub(crate) email: bool,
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
            language: text(party, "language"),
            phone: text(party, "phone").is_some(),
            email: text(party, "email").is_some(),
        })
    }
}

/// An active relation between two parties or places.
pub(crate) struct Relation {
    pub(crate) id: String,
    /// The word of the kind, such as `GUARDIAN_OF`.
    pub(crate) kind: String,
    pub(crate) from: String,
    pub(crate) to: String,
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
}

impl Text {
    const fn word(self) -> &'static str {
        match self {
            Self::TransferNote => "PARTY_NOTE_KIND_TRANSFER_NOTE",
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

    /// Whether a mark is in force that the person needs more care; what the mark says is not read.
    pub(crate) async fn needs_care(&self, party: &str) -> Result<bool, NotDone> {
        let body = json!({"partyId": party, "purpose": "more_care"});
        let answer = self.read(GET_CARE, body).await?;
        let fields = answer.as_object().ok_or_else(unread)?;
        Ok(fields.get("care").is_some_and(|care| !care.is_null()))
    }

    /// Whether a legal hold covers the person, or may cover them.
    pub(crate) async fn under_hold(&self, party: &str) -> Result<bool, NotDone> {
        let answer = self.read(CHECK_HOLD, json!({"partyId": party})).await?;
        held_of(&answer).ok_or_else(unread)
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

    /// The active relations of a party or place.
    pub(crate) async fn relations(&self, entity: &str) -> Result<Vec<Relation>, NotDone> {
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
                found.push(Relation {
                    id: text(row, "relationId").ok_or_else(unread)?,
                    kind: kind.to_owned(),
                    from: text(row, "fromRef").ok_or_else(unread)?,
                    to: text(row, "toRef").ok_or_else(unread)?,
                });
            }
            page = text(&answer, "nextPageToken");
            if page.is_none() {
                return Ok(found);
            }
        }
        Err(unread())
    }

    /// Whether this person is the guardian of this child now.
    pub(crate) async fn guardian(&self, guardian: &str, child: &str) -> Result<bool, NotDone> {
        let held = self.relations(guardian).await?;
        Ok(held.iter().any(|relation| {
            relation.kind == "GUARDIAN_OF" && relation.from == guardian && relation.to == child
        }))
    }

    /// Whether anybody is the guardian of this person now.
    pub(crate) async fn guarded(&self, child: &str) -> Result<bool, NotDone> {
        let held = self.relations(child).await?;
        Ok(held
            .iter()
            .any(|relation| relation.kind == "GUARDIAN_OF" && relation.to == child))
    }

    /// Whether any relation stands between the two parties.
    pub(crate) async fn related(&self, one: &str, other: &str) -> Result<bool, NotDone> {
        let held = self.relations(one).await?;
        Ok(held
            .iter()
            .any(|held| held.from == other || held.to == other))
    }

    async fn between(
        &self,
        kind: &str,
        (from, to): (&str, &str),
    ) -> Result<Option<String>, NotDone> {
        let held = self.relations(from).await?.into_iter();
        let mut held = held.filter(|held| held.kind == kind && held.from == from && held.to == to);
        Ok(held.next().map(|held| held.id))
    }

    /// Sees to it that this relation stands and gives its identifier. `parties` itself refuses
    /// a second one.
    pub(crate) async fn hold(
        &self,
        kind: &str,
        both: (&str, &str),
        rights: &[&str],
    ) -> Result<String, NotDone> {
        if let Some(held) = self.between(kind, both).await? {
            return Ok(held);
        }
        let key = self.fresh().ok_or(NotDone::NotSent)?;
        let body = json!({"kind": format!("PARTY_RELATION_KIND_{kind}"), "fromRef": both.0,
            "toRef": both.1, "rights": rights});
        let answer = self.act(ADD_RELATION, &key, body).await?;
        let relation = answer.get("relation").ok_or_else(unread)?;
        text(relation, "relationId").ok_or_else(unread)
    }

    /// Ends this relation, if it stands.
    pub(crate) async fn let_go(&self, kind: &str, both: (&str, &str)) -> Result<(), NotDone> {
        match self.between(kind, both).await? {
            Some(relation) => self.end_relation(&relation).await,
            None => Ok(()),
        }
    }

    pub(crate) async fn end_relation(&self, relation: &str) -> Result<(), NotDone> {
        let key = step(&["end_relation", relation])?;
        let body = json!({"relationId": relation, "reasonCode": "role_ended"});
        self.act(END_RELATION, &key, body).await.map(|_| ())
    }

    /// Opens a case of fraud at `risk` under this name; the same name again opens nothing.
    pub(crate) async fn fraud_case(
        &self,
        name: &str,
        subject: &str,
        parties: &[String],
        reason: &str,
    ) -> Result<(), NotDone> {
        let mut parts = vec!["open_case", name, subject];
        parts.extend(parties.iter().map(String::as_str));
        let key = step(&parts)?;
        let body = json!({"kind": "RISK_CASE_KIND_FRAUD", "subjectId": subject,
            "partyIds": parties, "reasonCode": reason});
        self.act(OPEN_CASE, &key, body).await.map(|_| ())
    }

    /// Opens the case of a report of a customer and gives its number; the same key again gives
    /// the same case.
    pub(crate) async fn report_case(&self, order: &trust::ReportOrder) -> Result<String, NotDone> {
        let key = step(&["report_case", &order.key])?;
        let movements: Vec<String> = order.movements.iter().map(ToString::to_string).collect();
        let mut body = json!({"kind": "RISK_CASE_KIND_CUSTOMER_REPORT",
            "subjectId": order.report.to_string(), "partyIds": [order.party.to_string()],
            "movementIds": movements, "dueAt": order.decide_by.to_string()});
        if let (Some(words), Some(fields)) = (&order.text, body.as_object_mut()) {
            fields.insert("text".to_owned(), words.write());
        }
        let answer = self.act(OPEN_CASE, &key, body).await?;
        text(&answer, "caseId").ok_or_else(unread)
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

    /// Whether `risk` rates the party low or medium and nobody still has to accept that. Every
    /// other word is no.
    pub(crate) async fn rated_low(&self, party: &str) -> Result<bool, NotDone> {
        let rating = self.rating(party).await?;
        Ok(["LOW", "MEDIUM"].contains(&rating.as_str()))
    }

    /// The word of the rating of a party, such as `LOW`. One that somebody still has to accept
    /// is `HIGH`.
    pub(crate) async fn rating(&self, party: &str) -> Result<String, NotDone> {
        let answer = self.read(GET_RATING, json!({"partyId": party})).await?;
        let rating = answer.get("rating").ok_or_else(unread)?;
        let named = text(rating, "rating").ok_or_else(unread)?;
        let named = named.strip_prefix("RISK_RATING_").ok_or_else(unread)?;
        let state = text(rating, "state").ok_or_else(unread)?;
        let current = state == "RISK_RATING_STATE_CURRENT";
        Ok(if current { named } else { "HIGH" }.to_owned())
    }

    /// Whether the record of a party is closed to this member of staff (`STF-015`).
    pub(crate) async fn own_record(&self, staff: StaffId, party: &str) -> Result<bool, NotDone> {
        let body = json!({"staffId": staff.to_string(), "partyId": party});
        let answer = self.read(CHECK_STAFF, body).await?;
        // A default is left out of an answer; anything but a plain no or its absence is a yes.
        match answer.as_object().ok_or_else(unread)?.get("concerned") {
            None | Some(Value::Bool(false)) => Ok(false),
            Some(Value::Bool(true)) => Ok(true),
            Some(_) => Err(unread()),
        }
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

    /// The whole verified number or address of a party for a purpose that is registered.
    pub(crate) async fn contact(
        &self,
        party: &str,
        purpose: &str,
        kind: &'static str,
    ) -> Result<Option<String>, NotDone> {
        let found = self.fields(party, purpose, &[kind]).await?;
        let wanted = format!("PARTY_CONTACT_TYPE_{}", kind.to_uppercase());
        let contacts = found.get("contacts").and_then(Value::as_array);
        let mut contacts = contacts.map_or(&[][..], Vec::as_slice).iter();
        let own = contacts.find(|row| {
            text(row, "type").as_deref() == Some(&*wanted)
                && text(row, "state").as_deref() == Some("PARTY_CONTACT_STATE_VERIFIED")
        });
        Ok(own.and_then(|row| text(row, "value")))
    }

    /// A verified postal address of a party under its number, as its parts by their code.
    pub(crate) async fn address(
        &self,
        party: &str,
        purpose: &str,
        contact: &str,
    ) -> Result<Option<BTreeMap<String, String>>, NotDone> {
        let found = self.fields(party, purpose, &["address"]).await?;
        let contacts = found.get("contacts").and_then(Value::as_array);
        let mut contacts = contacts.map_or(&[][..], Vec::as_slice).iter();
        let own = contacts.find(|row| {
            text(row, "contactId").as_deref() == Some(contact)
                && text(row, "type").as_deref() == Some("PARTY_CONTACT_TYPE_ADDRESS")
                && text(row, "state").as_deref() == Some("PARTY_CONTACT_STATE_VERIFIED")
        });
        let Some(own) = own else {
            return Ok(None);
        };
        let lines = own.pointer("/address/parts").and_then(Value::as_array);
        let lines = lines.ok_or_else(unread)?.iter();
        let read = lines.map(|line| Some((text(line, "part")?, text(line, "value")?)));
        read.collect::<Option<_>>().map(Some).ok_or_else(unread)
    }

    /// The verified names of a person as shown, in Latin letters and in the local ones.
    pub(crate) async fn names(
        &self,
        party: &str,
        purpose: &str,
    ) -> Result<[Option<String>; 2], NotDone> {
        let found = self.fields(party, purpose, &["name_display"]).await?;
        let names = found.get("names").and_then(Value::as_array);
        let names = names.map_or(&[][..], Vec::as_slice);
        Ok(["LATIN", "LOCAL"].map(|script| {
            let script = format!("PARTY_NAME_SCRIPT_{script}");
            let mut names = names.iter();
            let one = names.find(|name| {
                text(name, "script").as_deref() == Some(&*script)
                    && name.get("verified").and_then(Value::as_bool) == Some(true)
            });
            one.and_then(|name| text(name, "display"))
        }))
    }

    /// How a typed name compares with the registered one of a party.
    pub(crate) async fn compare_name(&self, party: &str, name: &str) -> Result<Alike, NotDone> {
        let body = json!({"partyId": party, "name": name});
        let answer = self.read(COMPARE_NAME, body).await?;
        let result = text(&answer, "result").ok_or_else(unread)?;
        match result.as_str() {
            "PARTY_NAME_RESULT_MATCH" => Ok(Alike::Same),
            "PARTY_NAME_RESULT_CLOSE_MATCH" => {
                let right = text(&answer, "rightName").ok_or_else(unread)?;
                Ok(Alike::Nearly(right))
            }
            "PARTY_NAME_RESULT_NO_MATCH" => Ok(Alike::Other),
            _ => Err(unread()),
        }
    }

    /// Nothing that moves money is begun for a person who has not accepted terms whose day has
    /// passed (`CNS-031`, `WLT-1503`). A plan of a job was agreed earlier and goes on; without
    /// an answer nothing is begun.
    pub(crate) async fn may_begin(&self) -> Result<(), NotDone> {
        let Some(person) = person() else {
            return Ok(());
        };
        if self
            .consented(&person.to_string(), "TERMS", None, &[])
            .await?
        {
            return Ok(());
        }
        Err(NotDone::Refused(Terms::NotAccepted.into()))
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

/// `false` is left out of an answer; anything that is no answer is unreadable.
fn held_of(answer: &Value) -> Option<bool> {
    let fields = answer.as_object()?;
    match fields.get("held") {
        None => Some(false),
        Some(held) => held.as_bool(),
    }
}

kit_contract::module_errors! {
    /// What `consent` has answered with a no, as its register names it.
    pub enum Terms(Consent) {
        /// The day of the new terms has passed.
        NotAccepted = TERMS_NOT_ACCEPTED, FailedPrecondition, No;
    }
}

/// What a comparison of names says.
pub(crate) enum Alike {
    Same,
    /// With the right name.
    Nearly(String),
    Other,
}

/// The most pages that one question reads.
pub(super) const PAGES: u8 = 10;

#[cfg(test)]
mod hold_tests {
    use serde_json::json;

    use super::held_of;

    // Verifies: SUP-086, CNS-063.
    #[test]
    fn only_a_readable_answer_says_that_nobody_holds_a_person() {
        assert_eq!(held_of(&json!({"held": true})), Some(true));
        assert_eq!(held_of(&json!({})), Some(false));
        assert_eq!(held_of(&json!({"held": "no"})), None);
        assert_eq!(held_of(&json!(null)), None);
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What only the registration of a customer asks of `parties`, `risk` and `messages`.

use kit_contract::Wire as _;
use kit_contract::{UuidText, Value};
use kit_ids::Instant;
use kit_program::ask::NotDone;
use serde_json::json;

use configuration::terms::Version;

use super::{
    BLOCK_ACCESS, CONFIRM_CLOSED, CREATE_PARTY, FIND_BY_VALUE, GIVE_CONSENT, Net, SCREEN, SEND,
    SET_LEVEL, SET_STATUS, keyed, text, unread,
};

/// The reason that stands with every change of a registration.
const REASON: &str = "registration";

/// The script of a name: Latin only if every letter is.
fn script(name: &str) -> &'static str {
    let latin = |letter: char| {
        letter.is_ascii_alphabetic()
            || ('\u{c0}'..='\u{24f}').contains(&letter)
            || ('\u{1e00}'..='\u{1eff}').contains(&letter)
    };
    if name.chars().filter(|c| c.is_alphabetic()).all(latin) {
        "PARTY_NAME_SCRIPT_LATIN"
    } else {
        "PARTY_NAME_SCRIPT_LOCAL"
    }
}

fn prospect(name: &str, born: &str) -> Value {
    json!({"kind": "PARTY_KIND_PERSON", "dateOfBirth": born,
        "names": [{"script": script(name), "display": name, "verified": false}]})
}

/// An organisation under the name that its register gives.
fn organisation(name: &str) -> Value {
    json!({"kind": "PARTY_KIND_ORGANISATION",
        "names": [{"script": script(name), "display": name, "verified": false}],
        "organisation": {"legalName": name, "verified": false}})
}

fn identity(register: &str, number: &str) -> Value {
    json!({"kind": "PARTY_VALUE_KIND_IDENTITY_NUMBER", "value": number, "register": register,
        "reasonCode": REASON})
}

fn active(party: &str) -> Value {
    json!({"partyId": party, "state": "PARTY_STATE_ACTIVE", "reasonCode": REASON})
}

/// `level` as in `level1`.
fn leveled(party: &str, level: &str) -> Value {
    let level = format!("PARTY_LEVEL_{}", level.to_ascii_uppercase());
    json!({"partyId": party, "level": level, "reasonCode": REASON})
}

fn screening(party: &str) -> Value {
    json!({"partyId": party, "cause": "RISK_SCREENING_CAUSE_REGISTRATION"})
}

fn one_time(number: &str, code: &str) -> Value {
    json!({"templateKey": "code_registration", "number": number, "code": code,
        "values": [{"name": "purpose", "text": REASON}]})
}

/// The acceptance of a text on the screen of a registration, which is its proof.
fn accepted(
    (party, purpose): (&str, &str),
    (text, language): (&Version, &str),
    application: &str,
) -> Value {
    let purpose = format!("CONSENT_PURPOSE_{}", purpose.to_ascii_uppercase());
    json!({"partyId": party, "purpose": purpose, "textId": text.text.as_str(),
        "textVersion": text.version.as_str(), "language": language,
        "method": "CONSENT_METHOD_TICK", "proofRef": application, "scope": []})
}

impl Net {
    /// Records that this text was accepted in a registration, for its one purpose.
    pub(crate) async fn accept(
        &self,
        key: &UuidText,
        party: &str,
        purpose: &str,
        shown: (&Version, &str),
        application: &str,
    ) -> Result<(), NotDone> {
        let body = accepted((party, purpose), shown, application);
        self.act(GIVE_CONSENT, key, body).await.map(|_| ())
    }

    /// The record of a person who has proven nothing yet. The same key again gives the same.
    pub(crate) async fn prospect(
        &self,
        key: &UuidText,
        name: &str,
        born: &str,
    ) -> Result<String, NotDone> {
        let answer = self.act(CREATE_PARTY, key, prospect(name, born)).await?;
        text(&answer, "partyId").ok_or_else(unread)
    }

    /// The record of an organisation that has proven nothing yet, once for its key.
    pub(crate) async fn organisation(&self, key: &UuidText, name: &str) -> Result<String, NotDone> {
        let answer = self.act(CREATE_PARTY, key, organisation(name)).await?;
        text(&answer, "partyId").ok_or_else(unread)
    }

    /// The parties that hold this number of a register, those that are erased left out.
    pub(crate) async fn by_identity(
        &self,
        register: &str,
        number: &str,
    ) -> Result<Vec<String>, NotDone> {
        let body = identity(register, number);
        let answer = self.read(FIND_BY_VALUE, body).await?;
        let matches = answer.get("matches").and_then(Value::as_array);
        let mut found = Vec::new();
        for one in matches.map_or(&[][..], Vec::as_slice) {
            let state = text(one, "state").ok_or_else(unread)?;
            if state != "PARTY_STATE_ERASED" {
                found.push(text(one, "partyId").ok_or_else(unread)?);
            }
        }
        Ok(found)
    }

    pub(crate) async fn activate(&self, key: &UuidText, party: &str) -> Result<(), NotDone> {
        self.act(SET_STATUS, key, active(party)).await.map(|_| ())
    }

    /// Ends the relationship with a party. Again it changes nothing.
    pub(crate) async fn end_relationship(
        &self,
        key: [u8; 16],
        party: &str,
        reason: &str,
    ) -> Result<(), NotDone> {
        let body = json!({"partyId": party, "state": "PARTY_STATE_CLOSED", "reasonCode": reason});
        let done = self.act(SET_STATUS, &keyed(key)?, body).await;
        done.map(drop)
    }

    /// Ends all access of a person; with `until` the trusted phones may read up to then.
    pub(crate) async fn end_access(
        &self,
        key: [u8; 16],
        party: &str,
        reason: &str,
        until: Option<Instant>,
    ) -> Result<(), NotDone> {
        let mut body = json!({"partyId": party, "reasonCode": reason});
        if let (Some(until), Some(fields)) = (until, body.as_object_mut()) {
            fields.insert("readUntil".to_owned(), until.write());
        }
        let answer = self.act(BLOCK_ACCESS, &keyed(key)?, body).await?;
        answer.get("access").map(drop).ok_or_else(unread)
    }

    /// Reports to the module of the data that the relationship is over, so that deletion
    /// begins.
    pub(crate) async fn relationship_closed(
        &self,
        key: [u8; 16],
        party: &str,
    ) -> Result<(), NotDone> {
        let body = json!({"partyId": party});
        let done = self.act(CONFIRM_CLOSED, &keyed(key)?, body).await;
        done.map(drop)
    }

    /// Sets a level, such as `level1`.
    pub(crate) async fn set_level(
        &self,
        key: &UuidText,
        party: &str,
        level: &str,
    ) -> Result<(), NotDone> {
        let body = leveled(party, level);
        self.act(SET_LEVEL, key, body).await.map(|_| ())
    }

    /// Whether the lists have nothing about this party. Every other word is no answer.
    pub(crate) async fn screened(&self, key: &UuidText, party: &str) -> Result<bool, NotDone> {
        let answer = self.act(SCREEN, key, screening(party)).await?;
        match text(&answer, "result").as_deref() {
            Some("RISK_SCREENING_RESULT_CLEAR") => Ok(true),
            Some("RISK_SCREENING_RESULT_UNCLEAR") => Ok(false),
            _ => Err(unread()),
        }
    }

    /// Sends the one-time code of a registration to a number that belongs to nobody yet.
    pub(crate) async fn send_code(
        &self,
        key: &UuidText,
        number: &str,
        code: &str,
    ) -> Result<(), NotDone> {
        self.act(SEND, key, one_time(number, code))
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-004, ONB-010, ONB-017, ONB-032.
    #[test]
    fn the_owners_accept_every_request_of_a_registration() {
        let party = "pty_01jv000000e00800000000000a";
        let made = parties::CreateRequest::accept(prospect("Ana P", "1990-02-28")).unwrap();
        assert!(made.names.iter().all(|name| !name.verified));
        let firm = parties::CreateRequest::accept(organisation("Ana Trading")).unwrap();
        assert!(firm.organisation.is_some_and(|firm| !firm.verified));
        parties::FindByValueRequest::accept(identity("register_7", "12-3")).unwrap();
        parties::SetStatusRequest::accept(active(party)).unwrap();
        let level = parties::SetLevelRequest::accept(leveled(party, "level2")).unwrap();
        assert_eq!(level.level, parties::PartyLevel::Level2);
        let text = Version {
            text: kit_contract::Code::parse("general").unwrap(),
            version: kit_contract::Code::parse("2").unwrap(),
            from: kit_ids::CalendarDate::parse("2026-01-01").unwrap(),
            accept_by: None,
            languages: ["en".to_owned()].into(),
        };
        let application = "app_01jv000000e00800000000000a";
        for purpose in ["terms", "biometric_check"] {
            let given = accepted((party, purpose), (&text, "en"), application);
            consent::GiveRequest::accept(given).unwrap();
        }
        risk::ScreenRequest::accept(screening(party)).unwrap();
        ::messages::SendRequest::accept(one_time("+12025550199", "123456")).unwrap();
    }

    // Verifies: PTY-006.
    #[test]
    fn a_name_is_latin_only_if_every_letter_is() {
        for name in ["Ana Pérez", "Nguyễn Văn A.", "O'Neil-3"] {
            assert_eq!(script(name), "PARTY_NAME_SCRIPT_LATIN", "{name}");
        }
        for name in ["አበበ", "Ana አ", "山田"] {
            assert_eq!(script(name), "PARTY_NAME_SCRIPT_LOCAL", "{name}");
        }
    }
}

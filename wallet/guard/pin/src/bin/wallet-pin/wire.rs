// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The messages of `wallet/v1/pin.proto` in JSON. What a message does not define is refused.

use proofs::{ApprovalId, Instant, PartyId, Word};
use wallet_door::Fault;
use wallet_door::json::{self, Fields, Value, base64, to_base64, word};
use wallet_pin::{
    CallKey, CheckPin, Entry, GetNumber, GivenProof, List, ListChange, ListEntry, Maker, Personal,
    PhoneEvidence, PinError, PinState, SetPin, StaffEvidence,
};

use super::Service;

/// A value of an enum, `<PREFIX>_<NAME>`.
fn name(fields: &mut Fields, member: &str, prefix: &str) -> Result<String, Fault> {
    let text = fields.string(member)?;
    let name = text.strip_prefix(prefix).ok_or_else(Fault::invalid)?;
    Ok(name.to_ascii_lowercase())
}

fn kind<W: Word>(fields: &mut Fields, member: &str, prefix: &str) -> Result<W, Fault> {
    word(&name(fields, member, prefix)?)
}

fn upper(prefix: &str, word: &str) -> Value {
    Value::text(format!("{prefix}{}", word.to_ascii_uppercase()))
}

/// The message inside Base64.
fn inside(text: &str) -> Result<Fields, Fault> {
    let bytes = base64(text).ok_or_else(Fault::invalid)?;
    Fields::of(json::read(&bytes).ok_or_else(Fault::invalid)?)
}

fn utf8(bytes: Vec<u8>) -> Result<String, Fault> {
    String::from_utf8(bytes).map_err(|_| Fault::invalid())
}

fn staff(text: &str) -> Result<StaffEvidence, Fault> {
    inside(text)?.all(|one| {
        Ok(StaffEvidence {
            content: one.bytes("content")?,
            nonce: one.array("nonce")?,
            credential: one.word("credential")?,
            authenticator_data: one.bytes("authenticator_data")?,
            client_data_json: one.bytes("client_data_json")?,
            signature: one.bytes("signature")?,
        })
    })
}

fn phone(text: &str) -> Result<PhoneEvidence, Fault> {
    inside(text)?.all(|one| {
        Ok(PhoneEvidence {
            public: one.array("public")?,
            shown: one.bytes("shown")?,
            signature: one.array("signature")?,
        })
    })
}

/// A list of staff signatures: `{"signatures": [Base64 of each]}`.
fn signatures(text: &str) -> Result<Vec<StaffEvidence>, Fault> {
    inside(text)?.all(|one| {
        one.strings("signatures")?
            .iter()
            .map(|s| staff(s))
            .collect()
    })
}

fn proof(fields: &mut Fields) -> Result<GivenProof, Fault> {
    let kind = name(fields, "kind", "PIN_PROOF_KIND_")?;
    let text = fields.optional("proof")?;
    let given = || text.as_deref().ok_or_else(Fault::invalid);
    let bytes = || base64(given()?).ok_or_else(Fault::invalid);
    Ok(match kind.as_str() {
        "own_phone" => GivenProof::OwnPhone(phone(given()?)?),
        "old_phone" => GivenProof::OldPhone(phone(given()?)?),
        "guardian" => GivenProof::Guardian(phone(given()?)?),
        "branch" => GivenProof::Branch(signatures(given()?)?),
        "review" => GivenProof::Review(signatures(given()?)?),
        "agent" => GivenProof::Agent(bytes()?),
        "linked" => GivenProof::Linked(utf8(bytes()?)?),
        "face" => GivenProof::Face(utf8(bytes()?)?),
        "number" if text.is_none() => GivenProof::Number,
        "wait" if text.is_none() => GivenProof::Wait,
        _ => return Err(Fault::invalid()),
    })
}

fn maker(fields: Option<Fields>) -> Result<Maker, Fault> {
    fields.ok_or_else(Fault::invalid)?.all(|maker| {
        let phone = maker.optional_message("phone")?;
        let input = maker.optional_bytes("ussd_input")?;
        match (phone, input) {
            (Some(phone), None) => phone.all(|phone| {
                Ok(Maker::Phone {
                    device: phone.word("device_id")?,
                    phone_key: phone.word("phone_key")?,
                })
            }),
            (None, Some(input)) => Ok(Maker::Ussd {
                input: utf8(input)?,
            }),
            _ => Err(Fault::invalid()),
        }
    })
}

fn entry(envelope: Fields, made: Option<Fields>) -> Result<Entry, Fault> {
    let maker = maker(made)?;
    envelope.all(|envelope| {
        Ok(Entry {
            maker,
            envelope: envelope.bytes("envelope")?,
            content: envelope.bytes("content")?,
            shown: envelope.bytes("shown")?,
        })
    })
}

fn check(fields: &mut Fields) -> Result<CheckPin, Fault> {
    let made = fields.optional_message("maker")?;
    Ok(CheckPin {
        party: fields.word("party_id")?,
        purpose: kind(fields, "purpose", "PIN_PURPOSE_")?,
        entry: entry(fields.message("envelope")?, made)?,
        approval: fields.optional_word("approval_id")?,
        proofs: fields.messages("proofs", proof)?,
    })
}

fn set(fields: &mut Fields) -> Result<SetPin, Fault> {
    let party = fields.word("party_id")?;
    let approval = fields.optional_word("approval_id")?;
    let proofs = fields.messages("proofs", proof)?;
    let personal = Personal {
        birth_date: fields.optional_word("birth_date")?,
        phone: fields.optional_word("phone")?,
    };
    let (first, second, present) = fields.message("entries")?.all(|entries| {
        let made = entries.optional_message("first_maker")?;
        let first = entry(entries.message("first")?, made)?;
        let made = entries.optional_message("second_maker")?;
        let second = entry(entries.message("second")?, made)?;
        let made = entries.optional_message("present_maker")?;
        let present = match entries.optional_message("present")? {
            Some(present) => Some(entry(present, made)?),
            None if made.is_none() => None,
            None => return Err(Fault::invalid()),
        };
        Ok((first, second, present))
    })?;
    Ok(SetPin {
        party,
        first,
        second,
        present,
        approval,
        proofs,
        personal,
    })
}

fn listed(fields: &mut Fields) -> Result<ListEntry, Fault> {
    let list = match name(fields, "list", "PIN_LIST_KIND_")?.as_str() {
        "staff_key" => List::StaffKey,
        "confirmer" => List::Confirmer,
        "connector_key" => List::ConnectorKey,
        "stop" => List::Stop,
        "setting" => List::Setting,
        "staff_key_list" => List::StaffKeyList,
        _ => return Err(Fault::invalid()),
    };
    let change = match name(fields, "change", "PIN_LIST_CHANGE_")?.as_str() {
        "add" => ListChange::Add,
        "end" => ListChange::End,
        _ => return Err(Fault::invalid()),
    };
    let signatures = fields.strings("signatures")?;
    Ok(ListEntry {
        list,
        change,
        content: fields.bytes("content")?,
        signatures: signatures
            .iter()
            .map(|s| staff(s))
            .collect::<Result<_, _>>()?,
        co_signed: fields.optional_bytes("co_signed")?.unwrap_or_default(),
    })
}

/// How a refusal is answered: the code, and the numbers that the caller shows.
fn refused(error: PinError) -> Fault {
    let (code, reason) = error.code();
    let (status, kind) = match error {
        PinError::NotAvailable(_) => (503, "unavailable"),
        PinError::KeyReused => (409, "already_exists"),
        _ => (400, "failed_precondition"),
    };
    let mut fault = Fault::new(status, kind, format!("{code} {reason}"));
    match error {
        PinError::Wrong { attempts_left } => {
            let left = Value::Number(attempts_left.to_string());
            fault.extra.push(("attemptsLeft", left));
        }
        PinError::Wait { after } | PinError::RecoveryWaiting { after } => {
            let seconds = Value::Number(after.as_secs().to_string());
            fault.extra.push(("retryAfterSeconds", seconds));
        }
        _ => {}
    }
    fault
}

const fn state(state: PinState) -> &'static str {
    match state {
        PinState::NotSet => "PIN_STATE_NOT_SET",
        PinState::Active => "PIN_STATE_ACTIVE",
        PinState::Waiting => "PIN_STATE_WAITING",
        PinState::Locked => "PIN_STATE_LOCKED",
        PinState::Ended => "PIN_STATE_ENDED",
    }
}

fn instant(at: Option<Instant>) -> Value {
    at.map_or(Value::Null, |at| Value::text(at.write()))
}

fn statement(text: &str) -> Value {
    Value::text(to_base64(text.as_bytes()))
}

fn call_key(key: Option<&str>) -> Result<CallKey, Fault> {
    key.and_then(CallKey::read).ok_or_else(Fault::invalid)
}

/// One operation of the table.
pub(crate) async fn call(
    service: &Service,
    operation: &str,
    key: Option<&str>,
    request: Fields,
) -> Result<Value, Fault> {
    match operation {
        "CheckPin" => {
            let call = request.all(check)?;
            let proof = service.check_pin(&call_key(key)?, &call).await;
            let proof = proof.map_err(refused)?;
            Ok(Value::object([("pin_proof", statement(&proof))]))
        }
        "SetPin" => {
            let call = request.all(set)?;
            let done = service.set_pin(&call_key(key)?, &call).await;
            let done = done.map_err(refused)?;
            let proof = done.proof.as_deref().map_or(Value::Null, statement);
            Ok(Value::object([
                ("pin_set_at", Value::text(done.set_at.write())),
                ("pin_way", upper("PIN_WAY_", &done.way.write())),
                ("pin_proof", proof),
            ]))
        }
        "ApplyEntries" => {
            let entries = request.all(|fields| fields.messages("entries", listed))?;
            let applied = service.apply_entries(&entries).await.map_err(refused)?;
            let applied = Value::Number(applied.to_string());
            Ok(Value::object([("applied", applied)]))
        }
        "GetNumber" => {
            let call = request.all(|fields| {
                Ok(GetNumber {
                    party: fields.optional_word("party_id")?,
                    purpose: kind(fields, "purpose", "PIN_PURPOSE_")?,
                    signed_hash: fields.word("signed_hash")?,
                })
            })?;
            let number = service.get_number(&call).await.map_err(refused)?;
            let token = to_base64(&number.number)
                .replace('+', "-")
                .replace('/', "_");
            Ok(Value::object([
                ("number", Value::text(token.trim_end_matches('='))),
                ("expires_at", Value::text(number.expires_at.write())),
                ("public_key", Value::text(to_base64(&number.public_key))),
            ]))
        }
        _ => person(service, operation, request).await,
    }
}

/// The operations about a person or a recovery.
async fn person(service: &Service, operation: &str, request: Fields) -> Result<Value, Fault> {
    let party = |fields: &mut Fields| fields.word::<PartyId>("party_id");
    let approval = |fields: &mut Fields| fields.word::<ApprovalId>("approval_id");
    match operation {
        "GetState" => {
            let party = request.all(party)?;
            let found = service.get_state(&party).await.map_err(refused)?;
            let left = found.attempts_left.map(|n| Value::Number(n.to_string()));
            let way = found.set.map(|set| upper("PIN_WAY_", &set.1.write()));
            Ok(Value::object([
                ("state", Value::text(state(found.state))),
                ("attempts_left", left.unwrap_or(Value::Null)),
                ("wait_until", instant(found.wait_until)),
                ("pin_set_at", instant(found.set.map(|set| set.0))),
                ("pin_way", way.unwrap_or(Value::Null)),
            ]))
        }
        "EndPin" => {
            let party = request.all(party)?;
            let after = service.end_pin(&party).await.map_err(refused)?;
            Ok(Value::object([("state", Value::text(state(after)))]))
        }
        "EndPhone" => {
            let (party, key) = request.all(|f| Ok((party(f)?, f.word("phone_key")?)))?;
            let ended = service.end_phone(&party, key).await.map_err(refused)?;
            Ok(Value::object([("phone_key", Value::text(ended.write()))]))
        }
        "OpenRecovery" => {
            let (id, party) = request.all(|f| Ok((approval(f)?, party(f)?)))?;
            let until = service.open_recovery(&id, &party).await;
            let until = until.map_err(refused)?;
            Ok(Value::object([("wait_until", Value::text(until.write()))]))
        }
        "StopRecovery" => {
            let id = request.all(approval)?;
            service.stop_recovery(&id).await.map_err(refused)?;
            Ok(Value::object([("approval_id", Value::text(id.write()))]))
        }
        "ExpectPerson" => {
            let (party, guardian) =
                request.all(|f| Ok((party(f)?, f.optional_word::<PartyId>("guardian_id")?)))?;
            let done = service.expect_person(&party, guardian.as_ref()).await;
            done.map_err(refused)?;
            Ok(Value::object([("party_id", Value::text(party.write()))]))
        }
        _ => Err(Fault::unknown()),
    }
}

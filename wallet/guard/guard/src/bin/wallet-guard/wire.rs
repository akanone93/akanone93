// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The messages of `wallet/v1/guard.proto` in JSON, as far as the library can take them. What it
//! cannot take is not in the table and stays refused.

use proofs::{Amount, Currency, Word};
use wallet_door::Fault;
use wallet_door::json::{self, Fields, Value, base64, to_base64, word};
use wallet_guard::{
    Confirmation, ConfirmationMethod, EndedAttempt, Enrolment, EntryKind, Evidence, Guard,
    GuardError, Item, PermitRequest, ReleaseChange, Signed, StaffEntry, StaffSignature,
};

use super::{Machine, keys::Keys};

type Service = Guard<Keys, Machine>;

/// A value of an enum, `<PREFIX>_<NAME>`.
fn name(fields: &mut Fields, member: &str, prefix: &str) -> Result<String, Fault> {
    let text = fields.string(member)?;
    let name = text.strip_prefix(prefix).ok_or_else(Fault::invalid)?;
    Ok(name.to_ascii_lowercase())
}

fn utf8(bytes: Vec<u8>) -> Result<String, Fault> {
    String::from_utf8(bytes).map_err(|_| Fault::invalid())
}

/// A signed statement, which travels as Base64 of its bytes.
fn statement(fields: &mut Fields, member: &str) -> Result<String, Fault> {
    utf8(fields.bytes(member)?)
}

fn optional_statement(fields: &mut Fields, member: &str) -> Result<Option<String>, Fault> {
    fields.optional_bytes(member)?.map(utf8).transpose()
}

fn money(fields: Fields) -> Result<(Amount, Currency), Fault> {
    fields.all(|money| {
        let units = money.number("minor_units")?;
        let amount = Amount::new(units).map_err(|_| Fault::invalid())?;
        Ok((amount, money.word("currency_code")?))
    })
}

fn confirmation(fields: &mut Fields) -> Result<Confirmation, Fault> {
    let method = match name(fields, "method", "GUARD_CONFIRMATION_METHOD_")?.as_str() {
        "signature" => ConfirmationMethod::Signature,
        "pin" => ConfirmationMethod::Pin,
        _ => return Err(Fault::invalid()),
    };
    let signature = fields.optional_bytes("signature")?;
    let signature = signature.map(|s| s.try_into().map_err(|_| Fault::invalid()));
    Ok(Confirmation {
        method,
        content: fields.string("content")?,
        shown: statement(fields, "shown")?,
        challenge: {
            let bytes: [u8; 32] = fields.array("challenge")?;
            bytes.into()
        },
        signature: signature.transpose()?,
        key: fields.optional_word("key")?,
        device: fields.word("device")?,
        pin_proof: optional_statement(fields, "pin_proof")?,
        to_name: fields.optional_word("to_name")?,
    })
}

fn inner(fields: &mut Fields, member: &str) -> Result<Confirmation, Fault> {
    fields.message(member)?.all(confirmation)
}

fn staff(fields: &mut Fields) -> Result<StaffSignature, Fault> {
    Ok(StaffSignature {
        content: fields.string("content")?,
        nonce: fields.array("nonce")?,
        credential: fields.bytes("credential")?,
        authenticator_data: fields.bytes("authenticator_data")?,
        client_data_json: fields.bytes("client_data_json")?,
        signature: fields.bytes("signature")?,
    })
}

fn item(fields: &mut Fields) -> Result<Item, Fault> {
    let (amount, currency) = money(fields.message("amount")?)?;
    let path = fields.strings("path")?;
    Ok(Item {
        n: fields.number("n")?,
        amount,
        currency,
        to: fields.word("to")?,
        name: fields.word("name")?,
        salt: fields.array("salt")?,
        path: path
            .iter()
            .map(|hash| word(hash))
            .collect::<Result<_, _>>()?,
    })
}

fn optional_item(fields: &mut Fields) -> Result<Option<Item>, Fault> {
    let message = fields.optional_message("item")?;
    message.map(|message| message.all(item)).transpose()
}

/// Evidence that is one statement.
type Plain = fn(String) -> Evidence;

fn evidence(fields: &mut Fields) -> Result<Evidence, Fault> {
    if let Some(person) = fields.optional_message("person")? {
        return person.all(|p| Ok(Evidence::Person(p.messages("confirmations", confirmation)?)));
    }
    if let Some(company) = fields.optional_message("company")? {
        return company.all(|c| {
            Ok(Evidence::Company {
                confirmations: c.messages("confirmations", confirmation)?,
                software: optional_statement(c, "software_statement")?,
                item: optional_item(c)?,
            })
        });
    }
    if let Some(mandate) = fields.optional_message("mandate")? {
        return mandate.all(|m| {
            Ok(Evidence::Mandate {
                id: m.word("mandate_id")?,
                execution: m.number("execution")?,
            })
        });
    }
    if let Some(code) = fields.optional_message("code")? {
        return code.all(|c| {
            let hand_over = c.optional_message("hand_over")?;
            let hand_over = hand_over.map(|h| h.all(confirmation)).transpose()?;
            Ok(Evidence::Code {
                code: Box::new(inner(c, "code")?),
                hand_over: hand_over.map(Box::new),
            })
        });
    }
    if let Some(members) = fields.optional_message("staff")? {
        return members.all(|s| {
            Ok(Evidence::Staff {
                signatures: s.messages("signatures", staff)?,
                item: optional_item(s)?,
            })
        });
    }
    let plain: [(&str, Plain); 4] = [
        ("card", Evidence::Card),
        ("origin", Evidence::Origin),
        ("inbound", Evidence::Inbound),
        ("debit", Evidence::Debit),
    ];
    for (member, make) in plain {
        if let Some(text) = optional_statement(fields, member)? {
            return Ok(make(text));
        }
    }
    Err(Fault::invalid())
}

fn permit(fields: &mut Fields) -> Result<PermitRequest, Fault> {
    let ended = fields.optional_message("ended_attempt")?;
    let ended = ended.map(|ended| {
        ended.all(|one| {
            Ok(EndedAttempt {
                outcome_statement: statement(one, "outcome_statement")?,
                gate_statement: statement(one, "gate_statement")?,
            })
        })
    });
    Ok(PermitRequest {
        instruction: statement(fields, "instruction")?,
        evidence: fields.messages("evidence", evidence)?,
        payee_statement: optional_statement(fields, "payee_statement")?,
        hold_statement: optional_statement(fields, "hold_statement")?,
        ended_attempt: ended.transpose()?,
    })
}

fn enrolment(fields: &mut Fields) -> Result<Enrolment, Fault> {
    let keys = fields.messages("keys", |key| {
        let kind = name(key, "kind", "GUARD_KEY_KIND_")?;
        Ok((kind, key.bytes("public_key")?))
    })?;
    let (mut phone, mut approval) = (None, None);
    for (kind, public) in keys {
        let place = match kind.as_str() {
            "phone" => &mut phone,
            "approval" => &mut approval,
            _ => return Err(Fault::invalid()),
        };
        if place.replace(public).is_some() {
            return Err(Fault::invalid());
        }
    }
    Ok(Enrolment {
        party: fields.word("party_id")?,
        phone_key: phone.ok_or_else(Fault::invalid)?,
        approval_key: approval,
        confirmation: inner(fields, "enrolment")?,
    })
}

fn entry(fields: &mut Fields) -> Result<StaffEntry, Fault> {
    let kind = match name(fields, "kind", "GUARD_STAFF_KEY_ENTRY_KIND_")?.as_str() {
        "first_key" => EntryKind::FirstKey,
        "further_key" => EntryKind::FurtherKey,
        "assignment" => EntryKind::Assignment,
        "key_end" => EntryKind::KeyEnd,
        "assignment_end" => EntryKind::AssignmentEnd,
        "person_end" => EntryKind::PersonEnd,
        _ => return Err(Fault::invalid()),
    };
    Ok(StaffEntry {
        kind,
        staff: fields.word("staff_id")?,
        credential: fields.optional_bytes("credential")?,
        public_key: fields.optional_bytes("public_key")?,
        rights: fields.strings("rights")?,
        group: fields.optional("group")?,
        first_day: fields.optional_word("first_day")?,
        last_day: fields.optional_word("last_day")?,
        signatures: fields.messages("signatures", staff)?,
    })
}

fn release(fields: &mut Fields) -> Result<ReleaseChange, Fault> {
    let ended = match name(fields, "change", "GUARD_RELEASE_CHANGE_")?.as_str() {
        "approved" => false,
        "ended" => true,
        _ => return Err(Fault::invalid()),
    };
    // Neither is part of what staff sign here; they are read and count for nothing.
    fields.optional("plugin")?;
    fields.optional("text_pack_digest")?;
    let languages = fields.strings("languages")?;
    let languages = languages.iter().map(|one| word(one));
    Ok(ReleaseChange {
        digest: fields.word("digest")?,
        languages: languages.collect::<Result<_, _>>()?,
        ended,
        signatures: fields.messages("signatures", staff)?,
    })
}

/// How a refusal is answered: the code, and the time from which it may be tried again.
fn refused(error: GuardError) -> Fault {
    let (status, kind) = match error {
        GuardError::GuardUnavailable | GuardError::Unproven { .. } => (503, "unavailable"),
        _ => (400, "failed_precondition"),
    };
    let code = format!("{} {}", error.code(), error.reason());
    let mut fault = Fault::new(status, kind, code);
    if let Some(again) = error.again() {
        fault.extra.push(("again", Value::text(again.write())));
    }
    fault
}

fn granted(signed: &Signed) -> Value {
    Value::object([
        ("permit_id", Value::text(signed.id.as_str())),
        (
            "permit",
            Value::text(to_base64(signed.statement.as_bytes())),
        ),
    ])
}

fn done() -> Value {
    Value::object::<0>([])
}

/// One operation of the table.
pub(crate) async fn call(
    guard: &Service,
    operation: &str,
    caller: &str,
    request: Fields,
) -> Result<Value, Fault> {
    match operation {
        "RequestPermit" => {
            let asked = request.all(permit)?;
            let signed = guard.request_permit(caller, &asked).await;
            Ok(granted(&signed.map_err(refused)?))
        }
        "GetPermit" => {
            let instruction = request.all(|f| statement(f, "instruction"))?;
            let found = guard.get_permit(caller, &instruction).await;
            Ok(found.map_err(refused)?.as_ref().map_or_else(done, granted))
        }
        "RegisterKey" => {
            let enrolment = request.all(enrolment)?;
            let entered = guard.register_key(caller, &enrolment).await;
            entered.map_err(refused)?;
            Ok(done())
        }
        "ReportPinSet" => {
            let (party, set_at, way) = request.all(|f| {
                let party = f.word("party_id")?;
                Ok((party, f.word("set_at")?, f.word("pin_way")?))
            })?;
            let kept = guard.report_pin_set(caller, &party, set_at, way).await;
            kept.map_err(refused)?;
            Ok(done())
        }
        "ReportPhoneChange" => {
            // The report only makes the person quiet; its evidence is not judged here.
            let party = request.all(|f| {
                f.optional_message("evidence")?;
                f.word("party_id")
            })?;
            let now = wallet_guard::Clock::now(&Machine);
            let kept = guard.report_phone_change(caller, &party, now).await;
            kept.map_err(refused)?;
            Ok(done())
        }
        _ => register(guard, operation, caller, request).await,
    }
}

/// What ends something, and what the watch brings.
async fn register(
    guard: &Service,
    operation: &str,
    caller: &str,
    request: Fields,
) -> Result<Value, Fault> {
    let kept = match operation {
        "EndKey" => {
            let thumbprint = request.all(|f| {
                name(f, "reason", "GUARD_KEY_END_REASON_")?;
                f.word("thumbprint")
            })?;
            guard.end_key(caller, thumbprint).await
        }
        "EndMandate" => {
            let id = request.all(|f| f.word("mandate_id"))?;
            guard.end_mandate(caller, &id).await
        }
        "EndDestination" => {
            let id = request.all(|f| {
                f.string("reason_code")?;
                f.word("destination_id")
            })?;
            guard.end_destination(caller, &id).await
        }
        "PutCover" => {
            let cover = request.all(|f| statement(f, "statement"))?;
            guard.put_cover(caller, &cover).await
        }
        "PutStop" => {
            let (stop, signatures) = request.all(|f| {
                let stop = statement(f, "statement")?;
                Ok((stop, f.messages("signatures", staff)?))
            })?;
            if signatures.is_empty() {
                guard.put_stop(caller, &stop).await
            } else {
                guard.lift_stop(caller, &stop, &signatures).await
            }
        }
        _ => return signed(guard, operation, caller, request).await,
    };
    kept.map_err(refused)?;
    Ok(done())
}

/// What staff sign.
async fn signed(
    guard: &Service,
    operation: &str,
    caller: &str,
    request: Fields,
) -> Result<Value, Fault> {
    match operation {
        "ApplyStaffKeys" => {
            let (ceremony, entries) = request.all(|f| {
                let ceremony = f.strings("ceremony_statements")?;
                Ok((ceremony, f.messages("entries", entry)?))
            })?;
            let text = |one: &String| base64(one).ok_or_else(Fault::invalid).and_then(utf8);
            match ceremony.as_slice() {
                [] => {}
                [first, second] => {
                    let (first, second) = (text(first)?, text(second)?);
                    let taken = guard.apply_ceremony(caller, &first, &second).await;
                    taken.map_err(refused)?;
                }
                _ => return Err(Fault::invalid()),
            }
            if !entries.is_empty() {
                let taken = guard.apply_staff_keys(caller, &entries).await;
                taken.map_err(refused)?;
            }
            Ok(done())
        }
        "ApplyReleases" => {
            let releases = request.all(|f| f.messages("releases", release))?;
            let taken = guard.apply_releases(caller, &releases).await;
            taken.map_err(refused)?;
            Ok(done())
        }
        _ => policy(guard, operation, caller, request).await,
    }
}

/// The policy. Its content is taken as the exact text that staff sign, not as a message.
async fn policy(
    guard: &Service,
    operation: &str,
    caller: &str,
    request: Fields,
) -> Result<Value, Fault> {
    let signature = |f: &mut Fields| f.message("signature")?.all(staff);
    let versioned = |version: u32| {
        let version = Value::Number(version.to_string());
        Value::object([("version", version)])
    };
    match operation {
        "ProposePolicy" => {
            let (content, signature) = request.all(|f| {
                let content = f.string("content")?;
                Ok((content, signature(f)?))
            })?;
            let version = guard.propose_policy(caller, &content, &signature).await;
            Ok(versioned(version.map_err(refused)?))
        }
        "SignPolicy" => {
            let signature = request.all(signature)?;
            let version = guard.sign_policy(caller, &signature).await;
            Ok(versioned(version.map_err(refused)?))
        }
        "ObjectPolicy" => {
            let (version, reason, signature) = request.all(|f| {
                let target = f.message("target")?;
                let version = target.all(|t| t.number("policy_version"))?;
                let reason = json::word(&f.string("reason")?)?;
                Ok((version, reason, signature(f)?))
            })?;
            let kept = guard.object_policy(caller, version, &reason, &signature);
            kept.await.map_err(refused)?;
            Ok(done())
        }
        _ => Err(Fault::unknown()),
    }
}

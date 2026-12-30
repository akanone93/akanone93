// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What comes from outside or goes to a model of a supplier: external codes and their
//! translation (`CNX-060`, `CNX-061`), the record of an attempt with masked messages only
//! (`CNX-080`, `CNX-082`), and the check for personal data (`CNX-084`).

use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use serde_json::{Value, json};

use crate::decode::parsed;
use crate::fault::Fault;
use crate::module::ConnectorModule;
use crate::outside::Reply;
use crate::queries::{IsAssistant, Masked, RecordAttempt, Translated};
use crate::records::{row, uuid};
use crate::registry::read_json;
use crate::tell::tell;
use crate::{
    ConnectorAttemptKind, ConnectorCodeUnmapped, ConnectorEvent, ConnectorMaskedMessage,
    OpenMessageRequest,
};

/// Whether an external code has the form in which it is stored: nothing that reads as text.
pub(crate) fn plain_code(code: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-');
    (1..=35).contains(&code.len()) && code.chars().all(plain)
}

/// Whether six digits stand together, also when set apart as in a telephone number.
fn digits(text: &str) -> bool {
    let (mut run, mut apart) = (0_u32, false);
    for sign in text.chars() {
        if sign.is_numeric() {
            run = run.saturating_add(1);
            apart = false;
        } else if !apart && matches!(sign, ' ' | '-' | '.' | '(' | ')' | '/') && run > 0 {
            apart = true;
        } else {
            run = 0;
            apart = false;
        }
        if run >= 6 {
            return true;
        }
    }
    false
}

/// Whether content for a register of numbers reported as fraud holds nothing but the number, the
/// institution, the code of the reason and the ID of the record here (`CNX-113`). Other
/// operations are not judged.
pub(crate) fn only_reported<'a>(operation: &str, parts: impl Iterator<Item = &'a str>) -> bool {
    let members: &[&str] = match operation {
        "LookUpReported" => &["institution", "number"],
        "EnterReported" | "WithdrawReported" => &["institution", "number", "reason", "reference"],
        _ => return true,
    };
    let mut parts = parts;
    let (Some(one), None) = (parts.next(), parts.next()) else {
        return false;
    };
    let Ok(Value::Object(entry)) = serde_json::from_str::<Value>(one) else {
        return false;
    };
    let plain = |text: &str, most: usize| {
        (1..=most).contains(&text.len()) && text.bytes().all(|c| c.is_ascii_alphanumeric())
    };
    let word = |text: &str| {
        (1..=40).contains(&text.len()) && text.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
    };
    let record = |text: &str| {
        text.split_once('_').is_some_and(|(kind, id)| {
            kind.len() == 3 && word(kind) && id.len() == 26 && plain(id, 26)
        })
    };
    entry.len() == members.len()
        && members.iter().all(|name| {
            let text = entry.get(*name).and_then(Value::as_str).unwrap_or_default();
            match *name {
                "institution" => plain(text, 35),
                // An account number, or a telephone number with its sign. A word is no number.
                "number" => {
                    let number = text.strip_prefix('+').unwrap_or(text);
                    plain(number, 34) && number.bytes().filter(u8::is_ascii_digit).count() >= 6
                }
                "reason" => word(text),
                _ => record(text),
            }
        })
}

fn address(word: &str) -> bool {
    word.split_once('@')
        .is_some_and(|(name, host)| !name.is_empty() && host.trim_matches('.').contains('.'))
}

/// The ID of a movement, or a word of capitals and digits as references are written.
fn reference(word: &str) -> bool {
    word.to_ascii_lowercase().contains("mov_")
        || word.len() >= 8
            && word
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && word.chars().any(|c| c.is_ascii_uppercase())
            && word.chars().any(|c| c.is_ascii_digit())
}

fn found_in(text: &str) -> bool {
    let inside = |c: char| c.is_alphanumeric() || matches!(c, '@' | '.' | '_' | '+' | '-');
    digits(text)
        || text
            .split(|c| !inside(c))
            .any(|w| address(w) || reference(w))
}

/// Every text and number of a value, so that escapes hide nothing.
fn any_in(value: &Value) -> bool {
    match value {
        Value::String(text) => found_in(text),
        Value::Number(number) => found_in(&number.to_string()),
        Value::Array(list) => list.iter().any(any_in),
        Value::Object(map) => map.iter().any(|(k, v)| found_in(k) || any_in(v)),
        _ => false,
    }
}

/// Whether a content still holds an email address, a telephone number, a movement reference
/// or six digits in a row (`CNX-084`).
pub(crate) fn personal(content: &str) -> bool {
    found_in(content) || serde_json::from_str::<Value>(content).is_ok_and(|v| any_in(&v))
}

/// What is recorded of an answer. A message that still shows personal data is not kept.
fn record(reply: &Reply) -> String {
    let record = reply.record.as_deref();
    let masked: Vec<Value> = record
        .map_or(&[][..], |r| r.masked.as_slice())
        .iter()
        .take(2)
        .map(|m| {
            let clean = !m.body_parts.iter().any(|p| personal(p));
            let body = if clean {
                m.body_parts.clone()
            } else {
                vec!["....".to_owned()]
            };
            json!({"direction": if m.sent { "sent" } else { "received" }, "at": m.at,
                "sha256": m.sha256, "bodyParts": body})
        })
        .collect();
    json!({
        "external_code": reply.external_code.as_deref().filter(|c| plain_code(c)),
        "request_hash": record.map(|r| &r.request_hash),
        "answer_hash": record.map(|r| &r.answer_hash),
        "masked": masked,
    })
    .to_string()
}

impl ConnectorModule {
    /// Adds what the program says about its messages to the row of the attempt.
    pub(crate) async fn record_answer(
        tx: &mut Tx<'_>,
        (call, kind, number): (RowId, &str, i32),
        reply: Option<&Reply>,
    ) -> Result<(), Fault> {
        if let Some(reply) = reply {
            let row = (call, kind, number, &*record(reply));
            tx.run::<RecordAttempt>(row).await?;
        }
        Ok(())
    }

    /// The reason of an external code. One without a translation is told once a day and
    /// opens an item; the class stays.
    pub(crate) async fn reason_of(
        &self,
        tx: &mut Tx<'_>,
        (connector, operation): (&str, &str),
        code: &str,
    ) -> Result<String, Fault> {
        let day = self.0.clock.now().to_string();
        let day = day.get(..10).ok_or(Fault::Damaged)?;
        let found = tx.optional::<Translated>((connector, code, day)).await?;
        let Some((Some(reason), first)) = found else {
            return Err(Fault::Damaged);
        };
        if first == Some(true) {
            self.open_item(tx, connector, "code_unmapped", code).await?;
            let event = ConnectorEvent::CodeUnmapped(ConnectorCodeUnmapped {
                connector_id: parsed(connector)?,
                operation: parsed(operation)?,
                code: parsed(code)?,
            });
            tell(tx, uuid(self.new_row()), &event).await?;
        }
        Ok(reason)
    }

    /// Whether a connector is a language model, to which no personal data may go.
    pub(crate) async fn is_assistant(
        &self,
        ctx: &mut Context,
        connector: &str,
    ) -> Result<bool, Fault> {
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move {
                Ok::<_, Fault>(rx.optional::<IsAssistant>((connector,)).await?.is_some())
            })
        });
        found.await
    }

    /// The masked messages of one attempt. The original is not held here.
    pub(crate) async fn messages(
        tx: &mut Tx<'_>,
        request: &OpenMessageRequest,
    ) -> Result<Vec<ConnectorMaskedMessage>, Fault> {
        let call = row(request.call_id.as_str())?;
        let number = i32::try_from(request.number).map_err(|_| Fault::invalid("number"))?;
        let kind = ConnectorAttemptKind::code(request.kind);
        let found = tx.optional::<Masked>((call, kind, number)).await?;
        let text = found.and_then(|r| r.0).ok_or(GeneralError::NotFound)?;
        let list: Vec<Value> = serde_json::from_str(&text).map_err(|_| Fault::Damaged)?;
        list.iter().map(|m| read_json(&m.to_string())).collect()
    }
}

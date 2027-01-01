// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One request of an operation, from its fields to the answer in the form of the contract.

use kit_connector::{
    Class, Detail, Earlier, Envelope, Operation, Outcome, Program, Record, RequestFault,
};
use kit_ids::Instant;
use kit_wire::base64;
use serde_json::{Map, Value, json};

use crate::gate::Line;

/// One request, ready to run.
pub struct Run<'a> {
    pub(crate) program: &'a Program,
    pub(crate) envelope: &'a Envelope,
    /// The fields of the operation; of an enquiry those of the request, where they are known.
    pub(crate) fields: Option<&'a Map<String, Value>>,
    pub(crate) statements: Option<(&'a str, &'a str)>,
    /// The request that is asked about; nothing for a new one.
    pub(crate) earlier: Option<Earlier>,
    pub(crate) now_ms: u64,
    pub(crate) gate: Line<'a>,
}

const fn class(class: Class) -> &'static str {
    match class {
        Class::Done => "ANSWER_CLASS_DONE",
        Class::Refused => "ANSWER_CLASS_REFUSED",
        Class::Accepted => "ANSWER_CLASS_ACCEPTED",
        Class::Busy => "ANSWER_CLASS_BUSY",
        Class::NotSent => "ANSWER_CLASS_NOT_SENT",
        Class::Unknown => "ANSWER_CLASS_UNKNOWN",
    }
}

const fn detail(detail: Detail) -> &'static str {
    match detail {
        Detail::WrongConnector => "DETAIL_WRONG_CONNECTOR",
        Detail::ConfigUnknown => "DETAIL_CONFIG_UNKNOWN",
        Detail::PermitInvalid => "DETAIL_PERMIT_INVALID",
        Detail::RequestInvalid => "DETAIL_REQUEST_INVALID",
        Detail::Expired => "DETAIL_DEADLINE_TOO_SHORT",
        Detail::ConnectFailed => "DETAIL_CONNECT_FAILED",
        Detail::Timeout => "DETAIL_TIMEOUT",
        Detail::ConnectionLost => "DETAIL_CONNECTION_LOST",
        // The code itself stands beside it, and the item `code_unmapped` names it.
        Detail::AnswerUnreadable | Detail::CodeUnknown => "DETAIL_ANSWER_UNREADABLE",
        Detail::AnswerDiffers => "DETAIL_ANSWER_DIFFERS",
        Detail::GateUnavailable => "DETAIL_GATE_UNAVAILABLE",
        Detail::NotRegistered => "DETAIL_NOT_REGISTERED",
        Detail::RateReached => "DETAIL_RATE_REACHED",
        Detail::Stopped => "DETAIL_STOPPED",
        Detail::AuthenticationFailed => "DETAIL_AUTHENTICATION_FAILED",
        Detail::ExternalBusy => "DETAIL_EXTERNAL_BUSY",
        Detail::ServerError => "DETAIL_SERVER_ERROR",
        Detail::NotKnown => "DETAIL_NOT_KNOWN",
        Detail::NotKnownYet => "DETAIL_NOT_KNOWN_YET",
    }
}

/// Whether the same request could succeed later, where nothing was sent.
const fn useful(detail: Detail) -> bool {
    !matches!(
        detail,
        Detail::WrongConnector
            | Detail::PermitInvalid
            | Detail::RequestInvalid
            | Detail::NotRegistered
    )
}

fn messages(record: &Record, now_ms: u64) -> Value {
    let at = i64::try_from(now_ms).ok().map(Instant::from_unix_millis);
    let at = at.and_then(Result::ok).map(|at| at.to_string());
    let one = |direction: &str, hash: &[u8; 32], masked: &str| {
        json!({"direction": direction, "at": at, "sha256": base64::write(hash),
            "maskedBody": masked})
    };
    let mut all = vec![one(
        "MESSAGE_DIRECTION_SENT",
        &record.request_hash,
        &record.masked,
    )];
    if let Some(hash) = &record.answer_hash {
        all.push(one("MESSAGE_DIRECTION_RECEIVED", hash, ""));
    }
    all.into()
}

/// The envelope of an answer, and its content beside it.
pub(crate) fn told<A>(
    outcome: Outcome<A>,
    key: &str,
    now_ms: u64,
    show: impl FnOnce(A) -> Map<String, Value>,
) -> Value {
    let mut said = Map::new();
    let mut put = |name: &str, value: Option<Value>| {
        if let Some(value) = value {
            said.insert(name.to_owned(), value);
        }
    };
    put("class", Some(class(outcome.class).into()));
    put("detail", outcome.detail.map(|d| detail(d).into()));
    put("externalRef", outcome.external_ref.map(Value::from));
    put("externalCode", outcome.external_code.map(Value::from));
    put("statement", outcome.statement.map(Value::from));
    if outcome.class == Class::NotSent {
        put("repeatUseful", outcome.detail.map(|d| useful(d).into()));
    }
    let after = outcome.retry_after_ms.and_then(|ms| i64::try_from(ms).ok());
    let after = after.and_then(|ms| Instant::from_unix_millis(ms).ok());
    put("retryAfter", after.map(|at| at.to_string().into()));
    put("messages", outcome.record.map(|r| messages(&r, now_ms)));
    let mut answer = outcome.content.map_or_else(Map::new, show);
    answer.insert("outcome".to_owned(), Value::Object(said));
    answer.insert("request_key".to_owned(), key.into());
    Value::Object(answer)
}

/// An answer that never came to an attempt.
pub(crate) fn refused(why: Detail, key: &str) -> Value {
    let outcome = json!({"class": class(Class::NotSent), "detail": detail(why),
        "repeatUseful": useful(why)});
    json!({"outcome": outcome, "request_key": key})
}

impl Run<'_> {
    /// The present time, in milliseconds.
    #[must_use]
    pub const fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Runs the request, or asks about it: `read` takes it out of its fields, and `show` writes
    /// what was answered with the names of the contract.
    pub fn operation<O: Operation>(
        mut self,
        read: impl FnOnce(&Map<String, Value>) -> Option<O::Request>,
        show: impl FnOnce(O::Answer) -> Map<String, Value>,
    ) -> Value {
        let (envelope, now) = (self.envelope, self.now_ms);
        let key = &envelope.request_key;
        let request = self.fields.map(|fields| read(fields).ok_or(RequestFault));
        let outcome = match (self.earlier, request) {
            (Some(earlier), request) => {
                let request = request.and_then(Result::ok);
                let gate = &mut self.gate;
                let program = self.program;
                program.enquire::<O>(envelope, request.as_ref(), earlier, now, gate)
            }
            (None, Some(Ok(request))) => {
                let gate = &mut self.gate;
                let program = self.program;
                program.execute::<O>(envelope, &request, self.statements, now, gate)
            }
            (None, _) => return refused(Detail::RequestInvalid, key),
        };
        told(outcome, key, now, show)
    }
}

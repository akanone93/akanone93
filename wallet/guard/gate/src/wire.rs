// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes over the line: the registered form of a request, and what is kept of both ways.

use proofs::{Text, Word as _};

use crate::reading::{Record, Value};
use crate::register::{Kind, Operation};
use crate::{Message, Reply};

const HEADER_BYTES: usize = 256;

/// Method, path and headers as registered, and no longer than registered.
pub(crate) fn routed(operation: &Operation, message: &Message) -> bool {
    let mut names: Vec<&str> = message.headers.iter().map(|one| one.0.as_str()).collect();
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    let headers = message.headers.iter().all(|(name, value)| {
        operation.headers.contains(name)
            && value.len() <= HEADER_BYTES
            && value.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
    });
    message.method == operation.method
        && message.path == operation.path
        && message.body.len() <= operation.max_bytes
        && names.len() == all
        && headers
}

/// The payments of the body, with nothing at a place that is not registered.
pub(crate) fn records(operation: &Operation, body: &[u8]) -> Option<Vec<Record>> {
    let records = operation.format.read(body)?;
    let known = records
        .iter()
        .all(|one| one.keys().all(|place| operation.places.contains(place)));
    (!records.is_empty() && known).then_some(records)
}

pub(crate) fn recorded(message: &Message) -> Vec<u8> {
    let mut all = format!("{} {}\n", message.method, message.path).into_bytes();
    for (name, value) in &message.headers {
        all.extend_from_slice(format!("{name}: {value}\n").as_bytes());
    }
    all.push(b'\n');
    all.extend_from_slice(&message.body);
    all
}

pub(crate) fn answered(reply: &Reply) -> Vec<u8> {
    let mut all = format!("{}\n", reply.code).into_bytes();
    for (name, value) in &reply.headers {
        all.extend_from_slice(format!("{name}: {value}\n").as_bytes());
    }
    all.push(b'\n');
    all.extend_from_slice(&reply.body);
    all
}

/// The value of the registered status field; without one the outcome stays unknown.
pub(crate) fn status(operation: &Operation, reply: &Reply) -> Option<Text> {
    let place = match &operation.kind {
        Kind::Value(value) => &value.status,
        Kind::Text(cash) => &cash.status,
        Kind::Enquiry => return None,
    };
    if !(200..300).contains(&reply.code) && !(400..500).contains(&reply.code) {
        return None;
    }
    let form = operation.answer.as_ref().unwrap_or(&operation.format);
    let records = form.read(&reply.body)?;
    let [record] = records.as_slice() else {
        return None;
    };
    match record.get(place)? {
        Value::Text(text) | Value::Number(text) => Text::read(text).ok(),
        Value::Other => None,
    }
}

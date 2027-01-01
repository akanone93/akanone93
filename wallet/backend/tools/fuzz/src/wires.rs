// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What arrives over a line: calls, callbacks, events, records and sealed parts.

use api::sealed::{Inner, padded, split};
use kit_connector::{CallbackSecret, RawCallback, read_callback, safe_name, strict};
use kit_contract::{Value, Wire};
use kit_events::Envelope;
use kit_record::Entry;
use kit_request::read_body;
use migration::open_export;

use crate::Target;
use crate::targets::{same, told};

pub(crate) const TARGETS: &[Target] = &[
    Target {
        name: "request-body",
        good: bodies,
        read: body,
    },
    Target {
        name: "sealed-call",
        good: calls,
        read: call,
    },
    Target {
        name: "callback",
        good: bodies,
        read: callback,
    },
    Target {
        name: "event",
        good: events,
        read: event,
    },
    Target {
        name: "record-entry",
        good: entries,
        read: entry,
    },
    Target {
        name: "sealed-export",
        good: exports,
        read: export,
    },
];

/// Every request of the samples of two modules.
fn bodies() -> Vec<Vec<u8>> {
    let all = [cards::CASES, connectors::CASES].map(serde_json::from_str::<Value>);
    let lists = all.into_iter().flatten();
    let cases = lists.flat_map(|file| {
        let list = file.get("cases").unwrap_or(&file).as_array().cloned();
        list.unwrap_or_default()
    });
    cases
        .filter_map(|case| Some(case.get("request")?.to_string().into_bytes()))
        .collect()
}

fn message<T: Wire + PartialEq>(value: &Value) -> Result<bool, String> {
    let Ok(message) = T::accept(value.clone()) else {
        return Ok(false);
    };
    let again = T::accept(message.write());
    same(&message, again.ok().as_ref()).map(|()| true)
}

fn body(input: &[u8]) -> Result<String, String> {
    let Ok(body) = read_body(input, 1 << 16) else {
        return Ok(told(false, ""));
    };
    let Ok(value) = serde_json::from_slice::<Value>(input) else {
        return Err("a body that is no JSON was taken".to_owned());
    };
    drop(body);
    let taken = [
        message::<cards::HandleAuthorisationRequest>(&value)?,
        message::<cards::SetControlsRequest>(&value)?,
        message::<cards::SetLimitsRequest>(&value)?,
        message::<cards::RaiseDisputeRequest>(&value)?,
        message::<cards::HandleClearingRequest>(&value)?,
        message::<connectors::ReceiveCallbackRequest>(&value)?,
        message::<connectors::AddFileRequest>(&value)?,
        message::<connectors::StoreCallRequest>(&value)?,
    ];
    Ok(told(true, &format!("{taken:?}")))
}

fn calls() -> Vec<Vec<u8>> {
    let inner = Inner {
        pass: vec![1; 40],
        language: "en".to_owned(),
        plugin: "wallet".to_owned(),
        digest: "ab".repeat(32),
        app_version: "1.2.3".to_owned(),
        key: String::new(),
        approval: String::new(),
        content: b"{}".to_vec(),
    };
    let written = inner.write();
    let mut filled = written.clone();
    filled.resize(padded(written.len()), 0);
    let outer = [&[1][..], &[7; 200]].concat();
    vec![written, filled, outer]
}

fn call(input: &[u8]) -> Result<String, String> {
    let read = Inner::read(input);
    if let Some(inner) = &read {
        same(inner, Inner::read(&inner.write()).as_ref())?;
    }
    let filled = Inner::read_padded(input).is_some();
    let outer = split(input).is_some();
    let read = read.is_some();
    Ok(told(
        read || filled || outer,
        &format!("{read} {filled} {outer}"),
    ))
}

fn callback(input: &[u8]) -> Result<String, String> {
    let read = strict(input, 1 << 16);
    let name = core::str::from_utf8(input).is_ok_and(safe_name);
    let headers = ["x-time", "x-message-id", "x-signature", "x-algorithm"];
    let words = input.split(|byte| *byte == b',');
    let words = words.map(|word| String::from_utf8_lossy(word).into_owned());
    let raw = RawCallback {
        body: input.to_vec(),
        headers: headers.map(str::to_owned).into_iter().zip(words).collect(),
        received_at_ms: 1_800_000_000_000,
    };
    let answer = read_callback(&raw, &CallbackSecret(vec![7; 32]), |_| Some(Vec::new()));
    if answer.sender_proven {
        return Err("a sender without the key was taken".to_owned());
    }
    Ok(told(read.is_some(), &format!("{name} {:?}", answer.reason)))
}

fn events() -> Vec<Vec<u8>> {
    let sample = include_bytes!("../../../../registers/samples/ledger/holdExpired.json");
    vec![sample.to_vec()]
}

fn event(input: &[u8]) -> Result<String, String> {
    match Envelope::read(input) {
        Ok(envelope) => {
            let again = Envelope::read(envelope.to_json().as_bytes());
            same(&envelope, again.ok().as_ref())?;
            Ok(told(true, ""))
        }
        Err(refused) => Ok(told(false, refused.field)),
    }
}

fn entries() -> Vec<Vec<u8>> {
    let first = r#"{"body":"{\"a\":\"b\"}","prev":"ZERO","seq":"1"}"#;
    vec![first.replace("ZERO", &"A".repeat(43)).into_bytes()]
}

fn entry(input: &[u8]) -> Result<String, String> {
    let read = core::str::from_utf8(input).ok().map(Entry::read);
    let Some(Ok(entry)) = read else {
        return Ok(told(false, ""));
    };
    let written = entry
        .write()
        .map_err(|_| "an entry that cannot be written")?;
    same(&entry, Entry::read(&written).ok().as_ref())?;
    Ok(told(true, &entry.members().is_ok().to_string()))
}

fn exports() -> Vec<Vec<u8>> {
    vec![vec![9; 32], vec![9; 200]]
}

fn export(input: &[u8]) -> Result<String, String> {
    match open_export(&[7; 32], "export", "part", input) {
        Some(_) => Err("a part without a seal was opened".to_owned()),
        None => Ok(told(false, "")),
    }
}

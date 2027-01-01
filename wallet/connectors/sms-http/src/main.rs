// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `connector-sms-http`: the connector of a gateway for SMS. It takes requests of the
//! part `connector` and hands finished messages to its gate, and reaches nothing else.

use std::process::ExitCode;

use connector_sms_http::{Asked, GetStatus, MANIFEST, NOT_FOUND_AFTER_MS, Send, Sms};
use kit_ids::Instant;
use kit_partner::{Manifest, Partner, Run};
use serde_json::{Map, Value};

struct Gateway;

fn text(fields: &Map<String, Value>, name: &str) -> Option<String> {
    fields.get(name)?.as_str().map(str::to_owned)
}

fn millis(fields: &Map<String, Value>, name: &str) -> Option<u64> {
    let at = Instant::parse(fields.get(name)?.as_str()?).ok()?;
    u64::try_from(at.unix_millis()).ok()
}

fn sms(fields: &Map<String, Value>) -> Option<Sms> {
    // Another channel would be sent as an SMS to an address that is no number.
    (fields.get("channel")?.as_str()? == "sms").then_some(())?;
    Some(Sms {
        to: text(fields, "to")?,
        sender: text(fields, "sender"),
        text: text(fields, "text")?,
        valid_until_ms: millis(fields, "valid_until")?,
    })
}

fn asked(fields: &Map<String, Value>, now_ms: u64) -> Option<Asked> {
    let enquiry = fields.get("enquiry")?.as_object()?;
    let late = millis(enquiry, "last_sent_at")?.checked_add(NOT_FOUND_AFTER_MS)?;
    let accepted = enquiry.get("was_accepted")?.as_bool()?;
    Some(Asked {
        key: text(enquiry, "enquired_key")?,
        late: now_ms >= late && !accepted,
    })
}

impl Partner for Gateway {
    const MANIFEST: Manifest = MANIFEST;

    fn run(operation: &str, run: Run<'_>) -> Option<Value> {
        let now = run.now_ms();
        let said = |name: &str, value: Value| (name.to_owned(), value);
        match operation {
            "Send" => Some(run.operation::<Send>(sms, |taken| {
                let parts = taken.parts.map(|parts| said("parts", parts.into()));
                parts.into_iter().collect()
            })),
            "GetStatus" => Some(run.operation::<GetStatus>(
                |fields| asked(fields, now),
                |status| {
                    let reason = status.reason.map(|reason| said("reason", reason.into()));
                    let state = said("state", status.state.into());
                    std::iter::once(state).chain(reason).collect()
                },
            )),
            _ => None,
        }
    }
}

fn main() -> ExitCode {
    kit_partner::main::<Gateway>()
}

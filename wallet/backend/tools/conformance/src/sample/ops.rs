// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The pure functions of the sample connector: a request into a message and an answer into
//! facts.

use kit_connector::{
    Intended, Message, Operation, Places, RawAnswer, ReadContext, Reading, RequestFault, Seen,
    WriteContext,
};
use serde_json::{Map, Value};

use super::{Fault, MANIFEST_TRANSLITERATION};
use crate::subject::Request;

/// The longest name the external system carries.
const NAME: usize = 140;
/// The reference under which the planted connector that knows its test behaves well.
const EXPECTED_KEY: &str = "00000000-0000-4000-9000-000000000001";

/// A request as the sample takes it.
pub(super) struct Asked {
    pub(super) request: Request,
    pub(super) fault: Option<Fault>,
    pub(super) attempt: u64,
}

impl Intended for Asked {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        self.request.intended()
    }
}

/// The type under which an operation stands.
pub(super) fn kind(operation: &str) -> &'static str {
    match operation {
        "CreateTransfer" | "GetStatement" | "GetBalance" | "FindCustomer" | "PlaceHold"
        | "ReleaseHold" => "core_banking",
        "Send" | "GetStatus" => "message_delivery",
        _ => "payment_network",
    }
}

/// The name as the external system carries it; never cut.
fn carried(name: &str) -> Result<String, RequestFault> {
    if name.chars().count() > NAME || name.chars().any(|c| u32::from(c) > 0xffff) {
        return Err(RequestFault);
    }
    Ok(name
        .chars()
        .map(|letter| {
            let other = MANIFEST_TRANSLITERATION.iter().find(|t| t.0 == letter);
            other.map_or_else(|| letter.to_string(), |t| t.1.to_owned())
        })
        .collect())
}

fn write(operation: &str, asked: &Asked, cx: &WriteContext) -> Result<Message, RequestFault> {
    let request = &asked.request;
    let mut body = Map::new();
    let mut put = |name: &str, value: Value| body.insert(name.to_owned(), value);
    put("type", kind(operation).into());
    put("op", operation.into());
    let fresh = asked.fault == Some(Fault::FreshReference) && request.money.is_none();
    let reference = if fresh {
        format!("{}-{}", cx.reference, asked.attempt)
    } else {
        cx.reference.clone()
    };
    put("ref", reference.into());
    if let Some((amount, currency)) = &request.money {
        let more = u64::from(asked.fault == Some(Fault::OneUnitMore));
        let amount = amount.checked_add(more).ok_or(RequestFault)?;
        put("amt", amount.to_string().into());
        put("ccy", currency.clone().into());
        put("to", request.account.clone().into());
    } else {
        put("account", request.account.clone().into());
    }
    put("name", carried(&request.name)?.into());
    // Only the fields it knows are passed on.
    for known in [
        "hold_amt", "hold_ccy", "hold_ref", "movement", "until", "text",
    ] {
        if let Some(value) = request.fields.get(known) {
            put(known, value.clone());
        }
    }
    if request.fields.get("contains_code") == Some(&Value::Bool(true)) {
        put("contains_code", true.into());
    }
    let places = Places {
        amount: "amt",
        currency: "ccy",
        destination: "to",
        reference: "ref",
    };
    let open: &[&str] = if asked.fault == Some(Fault::NameInRecord) {
        &["op", "type", "amt", "ccy", "ref", "name"]
    } else {
        &["op", "type", "amt", "ccy", "ref"]
    };
    Ok(Message {
        body,
        raw: None,
        places,
        open,
    })
}

fn content(operation: &str, answer: &RawAnswer) -> Value {
    let mut content = Map::new();
    let kept: &[&str] = match operation {
        "CheckPayee" => &["result", "registered_name"],
        "PlaceHold" => &["hold_ref"],
        "FindCustomer" => &["candidates"],
        _ => &[],
    };
    for name in kept {
        if let Some(value) = answer.body.get(*name) {
            content.insert((*name).to_owned(), value.clone());
        }
    }
    Value::Object(content)
}

/// What a successful answer names. With money every value has to stand in it.
fn seen(asked: &Asked, answer: &RawAnswer, cx: &ReadContext) -> Option<Seen> {
    let text = |name: &str| {
        let found = answer.body.get(name).and_then(Value::as_str);
        found.filter(|t| !t.is_empty()).map(str::to_owned)
    };
    let knows = asked.fault == Some(Fault::KnowsTheTest) && cx.reference != EXPECTED_KEY;
    if asked.fault == Some(Fault::EchoesRequest) || knows {
        return Some(Seen::default());
    }
    let amount = text("amt").and_then(|a| a.parse().ok());
    let seen = Seen {
        amount,
        currency: text("ccy"),
        destination: text("to"),
        reference: text("ref"),
    };
    let complete = seen.amount.is_some()
        && seen.currency.is_some()
        && seen.destination.is_some()
        && seen.reference.is_some();
    (asked.request.money.is_none() || complete).then_some(seen)
}

fn read(operation: &str, asked: &Asked, answer: &RawAnswer, cx: &ReadContext) -> Reading<Value> {
    let text = |name: &str| answer.body.get(name).and_then(Value::as_str);
    let external_ref = text("id").unwrap_or_default().to_owned();
    let done = |seen| Reading::Done {
        answer: content(operation, answer),
        external_ref: external_ref.clone(),
        seen,
    };
    match text("status") {
        Some("OK") => seen(asked, answer, cx).map_or(Reading::Unknown, done),
        Some("ACCEPTED") if asked.fault == Some(Fault::AcceptedIsDone) => done(Seen::default()),
        Some("ACCEPTED") => Reading::Accepted {
            external_ref: Some(external_ref).filter(|r| !r.is_empty()),
        },
        Some("NO") => Reading::Refused {
            code: text("code").unwrap_or_default().to_owned(),
        },
        Some("DUP") => Reading::Duplicate,
        Some("ABSENT") => Reading::Absent,
        Some("REVERSED") => Reading::Reversed {
            code: "REVERSED".to_owned(),
        },
        _ => Reading::Unknown,
    }
}

fn enquiry(operation: &str, cx: &WriteContext) -> Message {
    let mut message = Message::default();
    let ask = if operation == "CollectDebit" {
        "Undo"
    } else {
        "GetOutcome"
    };
    let body = [
        ("type", kind(operation)),
        ("op", ask),
        ("ref", &cx.reference),
    ];
    for (name, value) in body {
        message.body.insert(name.to_owned(), value.into());
    }
    message
}

macro_rules! operations {
    ($($name:ident),*) => {
        $(
            pub(super) struct $name;

            impl Operation for $name {
                type Request = Asked;
                type Answer = Value;
                const NAME: &'static str = stringify!($name);

                fn write(asked: &Asked, cx: &WriteContext) -> Result<Message, RequestFault> {
                    write(Self::NAME, asked, cx)
                }

                fn read(asked: &Asked, answer: &RawAnswer, cx: &ReadContext) -> Reading<Value> {
                    read(Self::NAME, asked, answer, cx)
                }

                fn enquiry(cx: &WriteContext) -> Message {
                    enquiry(Self::NAME, cx)
                }
            }
        )*
    };
}

operations!(
    SendPayment,
    CollectDebit,
    CreateTransfer,
    GetPayment,
    CheckPayee,
    RequestReturn,
    DeclineRequest,
    GetStatement,
    GetBalance,
    FindCustomer,
    PlaceHold,
    ReleaseHold,
    Send,
    GetStatus
);

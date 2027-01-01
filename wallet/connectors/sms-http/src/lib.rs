// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector `sms-http`: a gateway for SMS that is called over HTTPS with JSON
//! (`message_delivery`). It is made of pure functions. It changes no text, shortens no link and
//! adds nothing (connector types §11).

use kit_connector::{
    Enquiry, Intended, Manifest, Message, Operation, OperationDecl, RawAnswer, ReadContext,
    Reading, RequestFault, Seen, WriteContext,
};
use serde_json::{Value, json};

/// After this time a message that the gateway does not know never reached it.
pub const NOT_FOUND_AFTER_MS: u64 = 60_000;
const NOT_KNOWN: &str = "not_known";

/// What this program says about itself (contract §7).
pub const MANIFEST: Manifest = Manifest {
    name: "sms-http",
    version: env!("CARGO_PKG_VERSION"),
    build_id: "00",
    contract_version: "1.0",
    types: &["message_delivery"],
    simulator: false,
    operations: &[
        OperationDecl {
            name: "Send",
            value: false,
            effect: true,
            timeout_ms: 5_000,
            not_found_after_ms: NOT_FOUND_AFTER_MS,
            kept_for_ms: 86_400_000,
            enquiry: Enquiry::Supported,
            per_minute: 6_000,
            minute_amounts: &[],
            largest_amounts: &[],
            places: None,
            fixed: &[],
            absent: &[],
        },
        OperationDecl {
            name: "GetStatus",
            value: false,
            effect: false,
            timeout_ms: 5_000,
            not_found_after_ms: NOT_FOUND_AFTER_MS,
            kept_for_ms: 86_400_000,
            enquiry: Enquiry::StatementOnly,
            per_minute: 6_000,
            minute_amounts: &[],
            largest_amounts: &[],
            places: None,
            fixed: &[],
            absent: &[],
        },
    ],
    refusals: &[
        (NOT_KNOWN, "NOT_KNOWN"),
        ("address_unknown", "ADDRESS_UNKNOWN"),
        ("address_blocked", "ADDRESS_BLOCKED"),
        ("rejected", "REJECTED"),
    ],
    busy: &["too_many"],
    server_error_means_not_executed: false,
    settings: &[],
    callbacks: &[],
    files: &[],
    features: &[],
    transliteration: &[],
};

const LONGEST_TEXT: usize = 2_000;

/// One SMS. It has no `Debug`, because it names a person and may hold a code.
#[derive(Clone)]
pub struct Sms {
    /// The telephone number with its country, such as `+12025550123`.
    pub to: String,
    /// The name or number that the phone shows.
    pub sender: Option<String>,
    /// The text.
    pub text: String,
    /// When it is no longer of use, in milliseconds; the gateway keeps it no longer.
    pub valid_until_ms: u64,
}

impl Intended for Sms {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        None
    }
}

/// What the gateway says of a message that it took over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    /// In how many parts it is sent.
    pub parts: Option<u32>,
}

/// The operation.
pub struct Send;

/// The question what became of a message.
#[derive(Clone, Debug)]
pub struct Asked {
    /// The key under which it was sent.
    pub key: String,
    /// Whether it was sent so long ago that it can no longer be on its way.
    pub late: bool,
}

impl Intended for Asked {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        None
    }
}

/// Where a message is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// `queued`, `sent`, `delivered`, `failed` or `expired`.
    pub state: &'static str,
    /// Why it was not delivered.
    pub reason: Option<&'static str>,
}

/// The question for the state.
pub struct GetStatus;

impl Operation for GetStatus {
    type Request = Asked;
    type Answer = Status;
    const NAME: &'static str = "GetStatus";

    fn write(request: &Asked, _: &WriteContext) -> Result<Message, RequestFault> {
        let length = request.key.len();
        if !(1..=64).contains(&length) {
            return Err(RequestFault);
        }
        Ok(asking(&request.key))
    }

    fn read(request: &Asked, answer: &RawAnswer, cx: &ReadContext) -> Reading<Status> {
        let text = |name: &str| answer.body.get(name).and_then(Value::as_str);
        // An answer about another message says nothing about this one.
        if text("id").is_some_and(|id| id != request.key) {
            return Reading::Unknown;
        }
        let state = match text("state") {
            Some("queued") => "queued",
            Some("sent") => "sent",
            Some("delivered") => "delivered",
            Some("failed") => "failed",
            Some("expired") => "expired",
            Some("unknown") if request.late => {
                return Reading::Refused {
                    code: NOT_KNOWN.to_owned(),
                };
            }
            _ => return Reading::Unknown,
        };
        let known = [
            "address_unknown",
            "address_blocked",
            "rejected",
            "phone_off",
        ];
        let reason = text("reason").map(|r| known.into_iter().find(|k| *k == r));
        Reading::Done {
            answer: Status {
                state,
                reason: reason.map(|known| known.unwrap_or("other")),
            },
            external_ref: text("message").unwrap_or(&cx.reference).to_owned(),
            seen: Seen::default(),
        }
    }

    /// There is nothing to ask about a question: it is asked anew.
    fn enquiry(_: &WriteContext) -> Message {
        Message::default()
    }
}

/// The question for the message with this key.
fn asking(key: &str) -> Message {
    let mut message = Message::default();
    message.body.insert("id".to_owned(), key.into());
    message.open = &["id"];
    message
}

fn is_phone(text: &str) -> bool {
    let digits = text.strip_prefix('+').unwrap_or("");
    (8..=15).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0')
}

impl Operation for Send {
    type Request = Sms;
    type Answer = Taken;
    const NAME: &'static str = "Send";

    fn write(request: &Sms, cx: &WriteContext) -> Result<Message, RequestFault> {
        let length = request.text.chars().count();
        let sender = request.sender.as_deref().unwrap_or_default();
        let fits = is_phone(&request.to)
            && (1..=LONGEST_TEXT).contains(&length)
            && sender.len() <= 15
            && sender
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b" +-".contains(&b));
        if !fits {
            return Err(RequestFault);
        }
        let body = json!({
            "id": cx.reference,
            "to": request.to,
            "from": sender,
            "text": request.text,
            "valid_until": request.valid_until_ms,
        });
        Ok(Message {
            body: body.as_object().ok_or(RequestFault)?.clone(),
            open: &["id", "valid_until"],
            ..Message::default()
        })
    }

    fn read(_: &Sms, answer: &RawAnswer, cx: &ReadContext) -> Reading<Taken> {
        Self::read_outcome(answer, cx)
    }

    fn read_outcome(answer: &RawAnswer, _: &ReadContext) -> Reading<Taken> {
        let text = |name: &str| answer.body.get(name).and_then(Value::as_str);
        let owned = |name: &str| text(name).map(str::to_owned);
        match text("state") {
            // An arrival is reported later; here it counts that the gateway has the message.
            Some("queued" | "sent" | "delivered") => Reading::Done {
                answer: Taken {
                    parts: answer
                        .body
                        .get("parts")
                        .and_then(Value::as_u64)
                        .and_then(|parts| u32::try_from(parts).ok()),
                },
                external_ref: owned("message").unwrap_or_default(),
                seen: Seen {
                    destination: None,
                    reference: owned("id"),
                    ..Seen::default()
                },
            },
            Some("failed" | "expired") => Reading::Refused {
                code: owned("reason").unwrap_or_else(|| "rejected".to_owned()),
            },
            Some("unknown") => Reading::Absent,
            _ => Reading::Unknown,
        }
    }

    fn enquiry(cx: &WriteContext) -> Message {
        asking(&cx.reference)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn sms(to: &str, text: &str) -> Sms {
        Sms {
            to: to.to_owned(),
            sender: Some("Wallet".to_owned()),
            text: text.to_owned(),
            valid_until_ms: 5,
        }
    }

    fn written(sms: &Sms) -> Option<Message> {
        let cx = WriteContext {
            reference: "K1".to_owned(),
            now_ms: 0,
        };
        Send::write(sms, &cx).ok()
    }

    // Verifies: CNX-012, CNX-059.
    #[test]
    fn the_text_leaves_unchanged_and_is_never_shown_in_a_record() {
        let good = written(&sms("+12025550123", "Code 123\n456 \u{1f511}")).unwrap();
        assert_eq!(good.body.get("text").unwrap(), "Code 123\n456 \u{1f511}");
        assert!(!good.open.contains(&"text") && !good.open.contains(&"to"));
        let mut long = sms("+12025550123", "x");
        long.sender = Some("Wallet\r\nX".to_owned());
        assert!(written(&long).is_none());
        for (to, text) in [
            ("12025550123", "x"),
            ("+02025550123", "x"),
            ("+1202555", "x"),
            ("+12025550123", ""),
        ] {
            assert!(written(&sms(to, text)).is_none(), "{to}");
        }
        assert!(written(&sms("+12025550123", &"x".repeat(2_001))).is_none());
    }

    // Verifies: CNX-013.
    #[test]
    fn a_word_that_nobody_knows_is_no_delivery() {
        let read = |body: Value| {
            let answer = RawAnswer {
                status: 200,
                raw: Vec::new(),
                body: body.as_object().unwrap().clone(),
            };
            let cx = ReadContext {
                reference: "K1".to_owned(),
            };
            Send::read(&sms("+12025550123", "x"), &answer, &cx)
        };
        let taken = read(json!({"state": "queued", "parts": 2, "message": "M1", "id": "K1"}));
        assert!(matches!(taken, Reading::Done { answer, .. } if answer.parts == Some(2)));
        let code = "address_unknown".to_owned();
        let refused = read(json!({"state": "failed", "reason": "address_unknown"}));
        assert_eq!(refused, Reading::Refused { code });
        assert_eq!(read(json!({"state": "unknown"})), Reading::Absent);
        for other in [json!({}), json!({"state": "SENT"}), json!({"state": true})] {
            assert_eq!(read(other), Reading::Unknown);
        }
    }
}

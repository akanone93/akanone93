// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector `webhook-generic`: a finished file is delivered to a server of a company or an
//! authority as a notice after the Standard Webhooks convention (`file_delivery`, connector
//! types §26). It is made of pure functions. Address, headers and signature are the work of the
//! gate, which alone holds the key of the target (`ARC-073`): here nothing can be signed.

use kit_connector::{
    Enquiry, Intended, Manifest, Message, Operation, OperationDecl, RawAnswer, ReadContext,
    Reading, RequestFault, Seen, WriteContext,
};
use serde_json::{Value, json};

/// What this program says about itself (contract §7).
pub const MANIFEST: Manifest = Manifest {
    name: "webhook-generic",
    version: env!("CARGO_PKG_VERSION"),
    build_id: "00",
    contract_version: "1.0",
    types: &["file_delivery"],
    simulator: false,
    operations: &[OperationDecl {
        name: "Deliver",
        value: false,
        effect: false,
        timeout_ms: 120_000,
        not_found_after_ms: 0,
        kept_for_ms: 604_800_000,
        enquiry: Enquiry::StatementOnly,
        per_minute: 600,
        minute_amounts: &[],
        largest_amounts: &[],
        places: None,
        fixed: &[("type", TYPE)],
        absent: &[],
    }],
    refusals: &[("redirect", "REJECTED"), ("refused", "REJECTED")],
    busy: &[],
    server_error_means_not_executed: false,
    settings: &[],
    callbacks: &[],
    files: &[],
    features: &[("ways", "webhook"), ("largest_file", "20971520")],
    transliteration: &[],
};

const TYPE: &str = "file.delivered";
/// The largest file, 20 MiB.
const LARGEST: usize = 20 << 20;
const LONGEST_NAME: usize = 255;
const LONGEST_RECEIPT: usize = 200;
/// More of an answer is not looked at: a receipt is short.
const LONGEST_ANSWER: usize = 4_096;
const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// What kind of file it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// A statement of an account.
    Statement,
    /// The results of a payment file.
    PaymentResult,
    /// The results of salaries.
    SalaryResult,
    /// A report.
    Report,
    /// Data for a warehouse.
    Extract,
    /// A document.
    Document,
}

impl FileKind {
    const fn name(self) -> &'static str {
        match self {
            Self::Statement => "statement",
            Self::PaymentResult => "payment_result",
            Self::SalaryResult => "salary_result",
            Self::Report => "report",
            Self::Extract => "extract",
            Self::Document => "document",
        }
    }
}

/// A file to deliver. It has no `Debug`, because its content is that of a company.
#[derive(Clone)]
pub struct Delivery {
    /// The reference of the file.
    pub file_ref: String,
    /// Its kind.
    pub kind: FileKind,
    /// The period that it covers.
    pub period: Option<String>,
    /// Its name.
    pub name: String,
    /// When it was finished, `YYYY-MM-DDThh:mm:ssZ`. Every attempt carries the same.
    pub finished_at: String,
    /// Its bytes.
    pub content: Vec<u8>,
    /// The SHA-256 hash of its bytes, 64 hexadecimal digits, as the owner of the file states it.
    pub sha256: String,
}

impl Intended for Delivery {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        None
    }
}

/// The file has arrived.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Delivered {
    /// What the receiver calls the delivery, if it says so.
    pub receipt: Option<String>,
}

/// The operation.
pub struct Deliver;

fn base64(bytes: &[u8]) -> String {
    let digit = |bits: u32| {
        let place = usize::try_from(bits & 63).ok();
        place.and_then(|place| DIGITS.get(place)).copied()
    };
    let mut out = String::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
    for three in bytes.chunks(3) {
        let mut all = [0; 4];
        for (to, from) in all.iter_mut().skip(1).zip(three) {
            *to = *from;
        }
        let bits = u32::from_be_bytes(all);
        let shown = three.len().saturating_add(1);
        for (at, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            let digit = digit(bits >> shift).filter(|_| at < shown);
            out.push(digit.map_or('=', char::from));
        }
    }
    out
}

/// A name that is the same on every system and leads to no other folder.
fn plain(name: &str) -> bool {
    let fits = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
    (1..=LONGEST_NAME).contains(&name.len()) && !name.starts_with('.') && name.bytes().all(fits)
}

/// Letters, digits and signs of the plain set, at most this many.
fn word(text: &str, longest: usize) -> bool {
    (1..=longest).contains(&text.len()) && text.bytes().all(|b| (b'!'..=b'~').contains(&b))
}

impl Operation for Deliver {
    type Request = Delivery;
    type Answer = Delivered;
    const NAME: &'static str = "Deliver";
    // The receiver may answer with nothing at all.
    const JSON: bool = false;

    fn write(request: &Delivery, _: &WriteContext) -> Result<Message, RequestFault> {
        let hash = &request.sha256;
        let digit = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        let fits = plain(&request.name)
            && word(&request.file_ref, 128)
            && word(&request.finished_at, 30)
            && request.period.as_ref().is_none_or(|p| word(p, 20))
            && hash.len() == 64
            && hash.bytes().all(digit)
            && (1..=LARGEST).contains(&request.content.len());
        if !fits {
            return Err(RequestFault);
        }
        let mut data = json!({
            "file_ref": request.file_ref,
            "file_kind": request.kind.name(),
            "name": request.name,
            "size": request.content.len(),
            "sha256": hash,
            "content": base64(&request.content),
        });
        if let (Some(period), Some(data)) = (&request.period, data.as_object_mut()) {
            data.insert("period".to_owned(), period.clone().into());
        }
        let mut body = json!({"type": TYPE, "timestamp": request.finished_at, "data": data});
        Ok(Message {
            body: std::mem::take(body.as_object_mut().ok_or(RequestFault)?),
            open: &["type", "timestamp"],
            ..Message::default()
        })
    }

    /// A status of 200 to 299 is the receipt; the text of the receiver is only kept with it. A
    /// redirect is not followed and counts as refused, like every other status.
    fn read(_: &Delivery, answer: &RawAnswer, cx: &ReadContext) -> Reading<Delivered> {
        let code = match answer.status {
            200..=299 => None,
            300..=399 => Some("redirect"),
            _ => Some("refused"),
        };
        if let Some(code) = code {
            return Reading::Refused {
                code: code.to_owned(),
            };
        }
        let short = Some(&answer.raw).filter(|raw| raw.len() <= LONGEST_ANSWER);
        let value: Option<Value> = short.and_then(|raw| serde_json::from_slice(raw).ok());
        let receipt = value.as_ref().and_then(|v| v.get("receipt")?.as_str());
        let receipt = receipt.filter(|receipt| word(receipt, LONGEST_RECEIPT));
        Reading::Done {
            // Without a receipt the delivery has the name that it was given: an empty one would
            // count as an answer that nobody can read.
            external_ref: receipt.unwrap_or(&cx.reference).chars().take(64).collect(),
            answer: Delivered {
                receipt: receipt.map(str::to_owned),
            },
            seen: Seen {
                reference: Some(cx.reference.clone()),
                ..Seen::default()
            },
        }
    }

    /// A receiver of notices cannot be asked; the file is delivered again under the same key.
    fn enquiry(_: &WriteContext) -> Message {
        Message::default()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn delivery() -> Delivery {
        Delivery {
            file_ref: "fil-1".to_owned(),
            kind: FileKind::PaymentResult,
            period: Some("2027-01-01".to_owned()),
            name: "result-7.csv".to_owned(),
            finished_at: "2027-01-02T03:04:05Z".to_owned(),
            content: b"a;b\n".to_vec(),
            sha256: "ab".repeat(32),
        }
    }

    fn at(now_ms: u64) -> WriteContext {
        WriteContext {
            reference: "K1".to_owned(),
            now_ms,
        }
    }

    #[test]
    fn base64_is_that_of_the_standard() {
        for (from, to) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(from.as_bytes()), to);
        }
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn every_attempt_has_the_same_bytes_and_shows_nothing_of_the_file() {
        let first = Deliver::write(&delivery(), &at(1)).unwrap();
        let second = Deliver::write(&delivery(), &at(99_000)).unwrap();
        assert_eq!(first.bytes(), second.bytes());
        assert_eq!(first.open, ["type", "timestamp"]);
        let data = first.body.get("data").unwrap();
        assert_eq!(data.get("content").unwrap(), "YTtiCg==");
        assert_eq!(data.get("size").unwrap(), 4);
        assert_eq!(data.get("file_kind").unwrap(), "payment_result");
        assert_eq!(data.get("period").unwrap(), "2027-01-01");
    }

    #[test]
    fn a_file_that_does_not_fit_is_not_sent() {
        type Change = fn(&mut Delivery);
        let changes: [(&str, Change); 9] = [
            ("empty", |d| d.content.clear()),
            ("too large", |d| d.content = vec![0; LARGEST + 1]),
            ("folder", |d| d.name = "../x".to_owned()),
            ("hidden", |d| d.name = ".x".to_owned()),
            ("long name", |d| d.name = "x".repeat(256)),
            ("hash", |d| d.sha256 = "AB".repeat(32)),
            ("short hash", |d| d.sha256 = "ab".to_owned()),
            ("reference", |d| d.file_ref = "a b".to_owned()),
            ("period", |d| d.period = Some(String::new())),
        ];
        for (why, change) in changes {
            let mut wrong = delivery();
            change(&mut wrong);
            assert!(Deliver::write(&wrong, &at(1)).is_err(), "{why}");
        }
    }

    #[test]
    fn a_receipt_is_kept_only_if_it_is_short_and_plain() {
        let read = |raw: &[u8]| {
            let answer = RawAnswer {
                status: 202,
                raw: raw.to_vec(),
                body: serde_json::Map::new(),
            };
            let cx = ReadContext {
                reference: "K1".to_owned(),
            };
            match Deliver::read(&delivery(), &answer, &cx) {
                Reading::Done { answer, .. } => answer.receipt,
                other => unreachable!("{other:?}"),
            }
        };
        assert_eq!(read(br#"{"receipt":"R-1"}"#).as_deref(), Some("R-1"));
        let long = format!(r#"{{"receipt":"{}"}}"#, "x".repeat(201));
        let wide = format!(r#"{{"receipt":"R-1","x":"{}"}}"#, "x".repeat(5_000));
        for none in [
            "",
            "ok",
            "[]",
            r#"{"receipt":1}"#,
            r#"{"receipt":"a\nb"}"#,
            &long,
            &wide,
        ] {
            assert_eq!(read(none.as_bytes()), None, "{none}");
        }
    }

    #[test]
    fn only_a_good_status_is_a_receipt() {
        for (status, code) in [(302, "redirect"), (404, "refused"), (410, "refused")] {
            let answer = RawAnswer {
                status,
                raw: br#"{"receipt":"R-1"}"#.to_vec(),
                body: serde_json::Map::new(),
            };
            let cx = ReadContext {
                reference: "K1".to_owned(),
            };
            let code = code.to_owned();
            let read = Deliver::read(&delivery(), &answer, &cx);
            assert_eq!(read, Reading::Refused { code: code.clone() });
            let known = MANIFEST.refusals.iter().any(|(known, _)| *known == code);
            assert!(known, "{code}");
        }
    }
}

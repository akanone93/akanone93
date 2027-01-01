// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sample connector of a payment network, written with the public API of the SDK alone
//! (`QLT-054`), and the attacks on the program that runs it.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    clippy::disallowed_types,
    reason = "a test may stop at a broken answer"
)]

use std::process::Command;
use std::time::Duration;

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use kit_connector::{
    ANSWER_BYTES, Call, Class, Detail, Earlier, Enquiry, Envelope, Gate, Intended, IsolateFault,
    Manifest, Message, Operation, OperationDecl, Places, Program, RawAnswer, ReadContext, Reading,
    RequestFault, Seen, Sent, Trust, WriteContext, isolated,
};
use proofs::{
    Algorithm, Amount, Common, Draft, Env, Exit, Hash, Instruction, Key, Keys, Kind, Permit,
    ProofClass, Word,
};
use serde_json::{Value, json};

const NOW: u64 = 1_796_000_000_000;
const CELL: &str = "cel_01jv0000000000000000000000";

struct Payment {
    amount: u64,
    account: String,
}

impl Intended for Payment {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        Some((self.amount, "XAF", &self.account))
    }
}

struct SendPayment;

impl Operation for SendPayment {
    type Request = Payment;
    type Answer = String;
    const NAME: &'static str = "SendPayment";

    fn write(request: &Payment, cx: &WriteContext) -> Result<Message, RequestFault> {
        let body = json!({"amt": request.amount.to_string(), "ccy": "XAF",
            "to": request.account, "ref": cx.reference, "name": "Jane Example"});
        Ok(Message {
            body: body.as_object().ok_or(RequestFault)?.clone(),
            raw: None,
            places: Places {
                amount: "amt",
                currency: "ccy",
                destination: "to",
                reference: "ref",
            },
            open: &["amt", "ccy", "ref"],
        })
    }

    fn read(_: &Payment, answer: &RawAnswer, _: &ReadContext) -> Reading<String> {
        let text = |name: &str| answer.body.get(name).and_then(Value::as_str);
        let owned = |name: &str| text(name).map(str::to_owned);
        match text("status") {
            Some("OK") => Reading::Done {
                answer: "settled".to_owned(),
                external_ref: owned("id").unwrap_or_default(),
                seen: Seen {
                    amount: text("amt").and_then(|a| a.parse().ok()),
                    currency: owned("ccy"),
                    destination: owned("to"),
                    reference: owned("ref"),
                },
            },
            Some("NO") => Reading::Refused {
                code: owned("code").unwrap_or_default(),
            },
            Some("ABSENT") => Reading::Absent,
            _ => Reading::Unknown,
        }
    }

    fn enquiry(cx: &WriteContext) -> Message {
        let mut message = Message::default();
        message
            .body
            .insert("ref".to_owned(), cx.reference.clone().into());
        message
    }
}

const MANIFEST: Manifest = Manifest {
    name: "sample-network",
    version: "1.0.0",
    build_id: "00",
    contract_version: "1.0",
    types: &["payment_network"],
    simulator: true,
    operations: &[OperationDecl {
        name: "SendPayment",
        value: true,
        effect: true,
        timeout_ms: 20_000,
        not_found_after_ms: 120_000,
        kept_for_ms: 86_400_000,
        enquiry: Enquiry::Supported,
        per_minute: 600,
        minute_amounts: &[],
        largest_amounts: &[],
        places: None,
        fixed: &[],
        absent: &[],
    }],
    refusals: &[("AC04", "ACCOUNT_CLOSED")],
    busy: &["BUSY"],
    server_error_means_not_executed: false,
    settings: &[],
    callbacks: &[],
    files: &[],
    features: &[],
    transliteration: &[],
};

/// The external system: what it answers, and everything that reached it.
#[derive(Default)]
struct Far {
    answer: Option<Vec<u8>>,
    drop_answer: bool,
    received: Vec<(String, Vec<u8>)>,
}

impl Gate for Far {
    fn exchange(&mut self, call: &Call<'_>, message: &Message) -> Sent {
        let operation = call.operation;
        let body = Value::Object(message.body.clone());
        let bytes = body.to_string().into_bytes();
        self.received.push((operation.to_owned(), bytes));
        if self.drop_answer {
            return Sent::Lost;
        }
        let good = json!({"status": "OK", "id": "EXT-1", "amt": body["amt"],
            "ccy": "XAF", "to": body["to"], "ref": body["ref"]});
        let answer = self.answer.clone();
        let body = answer.unwrap_or_else(|| good.to_string().into_bytes());
        Sent::Answered { status: 200, body }
    }
}

fn word<W: Word>(text: &str) -> W {
    W::read(text).unwrap_or_else(|_| panic!("a wrong sample: {text}"))
}

fn identity(part: &str) -> String {
    format!("spiffe://{CELL}.test/{part}")
}

fn pair(seed: u8) -> Ed25519KeyPair {
    Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap()
}

fn key<T: Kind>(seed: u8, part: &str) -> Key {
    let public = pair(seed).public_key().as_ref().to_vec();
    let (kid, owner) = (word(part), word(&identity(part)));
    Key::new::<T>(kid, Algorithm::EdDsa, owner, word(CELL), Env::Test, &public).unwrap()
}

fn program() -> Program {
    let trust = Trust {
        cell: word(CELL),
        env: Env::Test,
        engine: identity("engine"),
        guard: identity("guard"),
        program: identity("program"),
        keys: Keys::new(vec![
            key::<Instruction>(1, "engine"),
            key::<Permit>(2, "guard"),
        ])
        .unwrap(),
    };
    let program = Program::new(MANIFEST, "net-a", trust);
    program.configure("v1", &serde_json::Map::new());
    program
}

fn signed<T: Kind>(seed: u8, part: &str, jti: &str, body: &T) -> String {
    let millis = |at| proofs::Instant::from_millis(at).unwrap();
    let common = Common {
        iss: word(&identity(part)),
        aud: vec![word(&identity("program"))],
        cell: word(CELL),
        env: Env::Test,
        iat: millis(NOW - 1_000),
        exp: millis(NOW + 3_600_000),
        jti: word(jti),
    };
    let draft = Draft::new(Algorithm::EdDsa, &word(part), &common, body).unwrap();
    let signature = pair(seed).sign(draft.bytes());
    draft.sign(signature.as_ref()).unwrap().as_str().to_owned()
}

fn key_of(n: u8) -> String {
    format!("00000000-0000-4000-9000-0000000000{n:02}")
}

/// Instruction and permit of payment `n` of 100 000 to the sample account.
fn statements(n: u8, guard_seed: u8) -> (String, String) {
    let instruction = Instruction {
        movement: word(&format!("mov_01m8qedc00e0080000000000{n:02}")),
        act: word("send"),
        exit: Exit::Network,
        connector: Some(word("net-a")),
        op: Some(word("SendPayment")),
        request_key: word(&key_of(n)),
        amount: Amount::new(100_000).unwrap(),
        currency: word("XAF"),
        from: word("lac_01jv0000000000000000000000"),
        to: word("phone:+251911223344"),
        payer: word("pty_01jv0000000000000000000000"),
        class: ProofClass::Person,
        not_after: proofs::Instant::from_millis(NOW + 3_600_000).unwrap(),
    };
    let jti = format!("itr_01m8qedc00e0080000000000{n:02}");
    let first = signed(1, "engine", &jti, &instruction);
    let permit = Permit {
        instruction: Hash::of(first.as_bytes()),
        request_key: instruction.request_key.clone(),
        connector: instruction.connector.clone(),
        op: instruction.op.clone(),
        amount: instruction.amount,
        currency: instruction.currency.clone(),
        to_hash: Hash::of(instruction.to.as_str().as_bytes()),
    };
    let jti = format!("prm_01m8qedc00e0080000000000{n:02}");
    let second = signed(guard_seed, "guard", &jti, &permit);
    (first, second)
}

fn envelope(n: u8) -> Envelope {
    Envelope {
        cell: CELL.to_owned(),
        env: Env::Test,
        connector_id: "net-a".to_owned(),
        config_version: "v1".to_owned(),
        request_key: key_of(n),
        request_number: i64::from(n),
        deadline_ms: NOW + 20_000,
    }
}

fn payment() -> Payment {
    Payment {
        amount: 100_000,
        account: "phone:+251911223344".to_owned(),
    }
}

fn pay(program: &Program, far: &mut Far, envelope: &Envelope) -> (Class, Option<Detail>) {
    let n: u8 = envelope.request_key.get(34..).unwrap().parse().unwrap();
    let (instruction, permit) = statements(n, 2);
    let both = Some((instruction.as_str(), permit.as_str()));
    let out = program.execute::<SendPayment>(envelope, &payment(), both, NOW, far);
    (out.class, out.detail)
}

// Verifies: CNX-092, CNX-022, CNX-030.
#[test]
fn nothing_leaves_for_another_place_time_or_without_its_permit() {
    let (program, mut far) = (program(), Far::default());
    let not_sent = |detail| (Class::NotSent, Some(detail));
    let changed = |change: fn(&mut Envelope)| {
        let mut envelope = envelope(1);
        change(&mut envelope);
        envelope
    };
    for (envelope, detail) in [
        (changed(|e| e.env = Env::Live), Detail::WrongConnector),
        (
            changed(|e| "net-b".clone_into(&mut e.connector_id)),
            Detail::WrongConnector,
        ),
        (changed(|e| e.cell.push('x')), Detail::WrongConnector),
        (
            changed(|e| "v9".clone_into(&mut e.config_version)),
            Detail::ConfigUnknown,
        ),
        (changed(|e| e.deadline_ms = NOW), Detail::Expired),
    ] {
        assert_eq!(pay(&program, &mut far, &envelope), not_sent(detail));
    }
    let good = statements(1, 2);
    let other = statements(2, 2);
    let forged = statements(1, 7);
    let attempts = [
        (None, payment()),
        (Some(&other), payment()),
        (Some(&forged), payment()),
        (
            Some(&good),
            Payment {
                amount: 100_001,
                ..payment()
            },
        ),
        (
            Some(&good),
            Payment {
                account: "phone:+251911000000".to_owned(),
                ..payment()
            },
        ),
    ];
    for (statements, request) in attempts {
        let both = statements.map(|s| (s.0.as_str(), s.1.as_str()));
        let out = program.execute::<SendPayment>(&envelope(1), &request, both, NOW, &mut far);
        assert_eq!((out.class, out.detail), not_sent(Detail::PermitInvalid));
    }
    assert!(far.received.is_empty(), "nothing arrived");
}

// Verifies: CNX-010, CNX-013.
#[test]
fn a_repeat_pays_once_and_a_lost_answer_is_unknown() {
    let (program, mut far) = (program(), Far::default());
    assert_eq!(pay(&program, &mut far, &envelope(1)), (Class::Done, None));
    let again = pay(&program, &mut far, &envelope(1));
    assert_eq!(again, (Class::NotSent, Some(Detail::PermitInvalid)));
    far.drop_answer = true;
    let lost = pay(&program, &mut far, &envelope(2));
    assert_eq!(lost, (Class::Unknown, Some(Detail::ConnectionLost)));
    let again = pay(&program, &mut far, &envelope(2));
    assert_eq!(again.0, Class::NotSent);
    assert_eq!(far.received.len(), 2);
}

// Verifies: CNX-013, CNX-014, CNX-058.
#[test]
fn only_a_certain_answer_about_this_request_ends_it() {
    let good = |field: &str, value: &str| {
        let mut answer = json!({"status": "OK", "id": "EXT-1", "amt": "100000",
            "ccy": "XAF", "to": "phone:+251911223344", "ref": key_of(1)});
        answer[field] = value.into();
        answer.to_string().into_bytes()
    };
    let differs = (Class::Unknown, Some(Detail::AnswerDiffers));
    let unreadable = (Class::Unknown, Some(Detail::AnswerUnreadable));
    let deep = format!("{{\"a\":{}1{}}}", "[".repeat(40), "]".repeat(40));
    for (answer, expected) in [
        (good("amt", "100001"), differs),
        (good("ref", &key_of(2)), differs),
        (good("to", "phone:+251911000000"), differs),
        (good("ccy", "USD"), differs),
        (good("id", ""), unreadable),
        (vec![b' '; 100 * ANSWER_BYTES], unreadable),
        (b"{\"status\":\"OK\"".to_vec(), unreadable),
        (deep.into_bytes(), unreadable),
        (
            br#"{"status":"NO","code":"ZZ99"}"#.to_vec(),
            (Class::Unknown, Some(Detail::CodeUnknown)),
        ),
        (
            br#"{"status":"NO","code":"too_late"}"#.to_vec(),
            (Class::Unknown, Some(Detail::CodeUnknown)),
        ),
        (br#"{"status":"NO","code":"too late"}"#.to_vec(), unreadable),
        (
            br#"{"status":"NO","code":"AC04"}"#.to_vec(),
            (Class::Refused, None),
        ),
        (
            br#"{"status":"NO","code":"BUSY"}"#.to_vec(),
            (Class::Busy, Some(Detail::ExternalBusy)),
        ),
        (br#"{"status":"ABSENT"}"#.to_vec(), unreadable),
    ] {
        let mut far = Far {
            answer: Some(answer),
            ..Far::default()
        };
        assert_eq!(pay(&program(), &mut far, &envelope(1)), expected);
    }
}

// Verifies: CNX-023, CNX-025.
#[test]
fn not_known_is_a_proof_only_late_enough_and_while_results_are_kept() {
    let mut far = Far {
        answer: Some(br#"{"status":"ABSENT"}"#.to_vec()),
        ..Far::default()
    };
    let sent = NOW - 1_000_000;
    let earlier = Earlier {
        first_sent_ms: sent,
        last_sent_ms: sent,
        not_after_ms: None,
        was_accepted: false,
    };
    let mut ask = |earlier| {
        let out = program().enquire::<SendPayment>(
            &envelope(1),
            Some(&payment()),
            earlier,
            NOW,
            &mut far,
        );
        out.class
    };
    assert_eq!(ask(earlier), Class::NotSent);
    let open = [
        Earlier {
            last_sent_ms: NOW - 119_999,
            ..earlier
        },
        Earlier {
            not_after_ms: Some(NOW + 1),
            ..earlier
        },
        Earlier {
            first_sent_ms: NOW - 86_400_001,
            ..earlier
        },
        Earlier {
            was_accepted: true,
            ..earlier
        },
    ];
    for earlier in open {
        assert_eq!(ask(earlier), Class::Unknown);
    }
    assert!(far.received.iter().all(|(op, _)| op == "GetOutcome"));
}

// Verifies: CNX-082.
#[test]
fn the_record_masks_every_field_that_is_not_open() {
    let (instruction, permit) = statements(1, 2);
    let both = Some((instruction.as_str(), permit.as_str()));
    let mut far = Far::default();
    let out = program().execute::<SendPayment>(&envelope(1), &payment(), both, NOW, &mut far);
    let record = out.record.unwrap();
    assert!(record.masked.contains("100000"));
    assert!(!record.masked.contains("Jane") && !record.masked.contains("251911"));
}

// Verifies: CNX-057, CNX-058.
#[test]
fn a_reader_process_is_bounded_in_output_and_time() {
    let second = Duration::from_secs(5);
    let echo = isolated(Command::new("/bin/cat"), b"abc".to_vec(), 3, second);
    assert_eq!(echo, Ok(b"abc".to_vec()));
    let large = isolated(Command::new("/bin/cat"), vec![0; 1 << 20], 10, second);
    assert_eq!(large, Err(IsolateFault::TooLarge));
    let mut sleeper = Command::new("/bin/sleep");
    sleeper.arg("30");
    let slow = isolated(sleeper, Vec::new(), 10, Duration::from_millis(100));
    assert_eq!(slow, Err(IsolateFault::TooSlow));
    let environment = isolated(Command::new("/usr/bin/env"), Vec::new(), 100, second);
    assert_eq!(environment, Ok(Vec::new()));
}

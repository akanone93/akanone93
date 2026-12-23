// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The suite finds every kind of broken implementation, and the script of a fake keeps to the
//! rules for repeats.

#![allow(clippy::unwrap_used)]

use core::future::{Future, ready};

use kit_contract::suite::{Bench, run};
use kit_contract::{
    Access, Approval, Assurance, Call, Caller, Door, Operation, Principal, Refused, UuidText, Value,
};
use kit_errors::codes::ledger::Ledger;
use kit_errors::{Code, GeneralError};
use kit_ids::{Instant, PartyId, WalletId};
use serde_json::json;

const NOTHING: &[Approval] = &[Approval::None];
const SYSTEM: Access = Access {
    caller: Caller::System,
    only: &["movement"],
    needs: NOTHING,
};
const READ: Operation = Operation {
    name: "Read",
    full_name: "note.Read",
    access: &[SYSTEM],
    permission: "",
    right: "",
    feature: "",
    assurance: Assurance::Al0,
    steps: &[],
};
const OPERATIONS: &[Operation] = &[
    READ,
    Operation {
        name: "Write",
        full_name: "note.Write",
        steps: &["write"],
        ..READ
    },
];

kit_contract::message! {
    /// A request.
    pub struct Note {
        /// The wallet.
        wallet_id: WalletId,
    }

    /// An answer.
    pub struct Count {
        /// A number.
        number: u32,
    }
}

kit_contract::module_errors! {
    /// The errors.
    pub enum NoteError(Ledger) {
        /// Not found.
        NotFound = ACCOUNT_NOT_FOUND, NotFound, No;
        /// Closed.
        Closed { wallet_id: WalletId } = ACCOUNT_CLOSED, FailedPrecondition, NewIntention, "note.Open";
    }
}

kit_contract::interface! {
    /// Two operations.
    pub trait NoteApi, NoteDoor, NoteError, OPERATIONS {
        /// Reads.
        "Read" fn read(Note) -> Count;
        /// Writes.
        "Write" fn write(Note) -> Count;
    }
}

const CASES: &str = r#"[
  { "name": "read", "operation": "Read",
    "request": { "walletId": "wal_01jv000000e00800000000000a" }, "answer": { "number": 1 } },
  { "name": "write", "operation": "Write",
    "request": { "walletId": "wal_01jv000000e00800000000000a" }, "answer": { "number": 1 } },
  { "name": "closed", "operation": "Write",
    "request": { "walletId": "wal_01jv000000e00800000000000b" },
    "refusal": { "code": "WLT-1004", "values": { "walletId": "wal_01jv000000e00800000000000b" } } },
  { "name": "unknown", "operation": "Read",
    "request": { "walletId": "wal_01jv000000e00800000000000b" },
    "refusal": { "code": "WLT-1001" } }
]"#;

kit_contract::fake! {
    /// The fake.
    pub struct NoteFake for crate: NoteApi(NoteError);
    "Read" fn read(Note) -> Count;
    "Write" fn write(Note) -> Count;
}

type Fake = NoteDoor<NoteFake>;

/// How an implementation is broken.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    IgnoresUnknownFields,
    LetsEverybodyIn,
    NeedsNoKey,
    CountsRepeats,
    ForgetsContent,
    AnswersOtherwise,
    RefusesOtherwise,
}

struct Broken {
    fault: Fault,
    fake: Fake,
    calls: std::sync::atomic::AtomicU32,
}

fn key(last: u32) -> UuidText {
    UuidText::parse(&format!("00000000-0000-4000-8000-{last:012}")).unwrap()
}

impl Door for Broken {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, mut request: Value) -> Result<Value, Refused> {
        let turn = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut call = call.clone();
        match self.fault {
            Fault::IgnoresUnknownFields => {
                request.as_object_mut().unwrap().remove("notAField");
            }
            Fault::LetsEverybodyIn => {
                let system = Call::new(Principal::module("movement"), call.deadline());
                call = call
                    .key()
                    .cloned()
                    .map_or(system.clone(), |k| system.with_key(k));
            }
            Fault::NeedsNoKey if call.key().is_none() => call = call.with_key(key(9)),
            Fault::ForgetsContent => call = call.with_key(key(turn)),
            _ => {}
        }
        let outcome = self.fake.call(&call, name, request).await;
        match (self.fault, outcome) {
            (Fault::CountsRepeats, Ok(_)) => Ok(json!({ "number": turn })),
            (Fault::AnswersOtherwise, Ok(_)) => Ok(json!({ "number": 7 })),
            (Fault::RefusesOtherwise, Err(refused)) if refused.failure.code().number() > 1000 => {
                Err(GeneralError::NotFound.into())
            }
            (_, outcome) => outcome,
        }
    }
}

struct Stage(Fault);

impl Bench for Stage {
    type Door = Broken;

    fn stage(&self, given: &str) -> impl Future<Output = Broken> + Send {
        let fake = NoteDoor(NoteFake::samples(given).unwrap());
        let calls = std::sync::atomic::AtomicU32::new(0);
        ready(Broken {
            fault: self.0,
            fake,
            calls,
        })
    }
}

async fn findings(fault: Fault, cases: &str, elsewhere: &[Code]) -> Vec<String> {
    run::<_, NoteError>(&Stage(fault), OPERATIONS, cases, elsewhere).await
}

// Verifies: DLV-006.
#[tokio::test]
async fn a_sound_implementation_passes_and_every_broken_one_is_found() {
    assert_eq!(
        findings(Fault::None, CASES, &[]).await,
        Vec::<String>::new()
    );
    for (fault, wanted) in [
        (Fault::IgnoresUnknownFields, "an unknown field"),
        (Fault::LetsEverybodyIn, "a module that is not named"),
        (Fault::LetsEverybodyIn, "the caller staff"),
        (Fault::NeedsNoKey, "a change without a key"),
        (
            Fault::CountsRepeats,
            "a repeat does not get the first answer",
        ),
        (Fault::ForgetsContent, "the key with other content"),
        (Fault::AnswersOtherwise, "differs from the sample at number"),
        (
            Fault::RefusesOtherwise,
            "refused with WLT-0004 instead of WLT-1004",
        ),
    ] {
        let found = findings(fault, CASES, &[]).await;
        assert!(
            found.iter().any(|f| f.contains(wanted)),
            "{fault:?}: {found:?}"
        );
    }
}

// Verifies: DLV-006.
#[tokio::test]
async fn samples_must_cover_every_operation_and_code() {
    let one = r#"[{ "name": "a", "operation": "Read", "answer": { "number": 1 } }]"#;
    let found = findings(Fault::None, one, &[Ledger::ACCOUNT_CLOSED.code()]).await;
    let has = |text: &str| found.iter().any(|f| f.contains(text));
    assert!(has("note.Write: no sample with an answer"), "{found:?}");
    assert!(
        has("WLT-1001: no sample") && !has("WLT-1004: no sample"),
        "{found:?}"
    );
    let found = findings(Fault::None, CASES, &[Ledger::ACCOUNT_CLOSED.code()]).await;
    assert_eq!(found, ["WLT-1004: has a sample and stands elsewhere"]);
    for unusable in ["", "[{}]", r#"[{ "name": "a", "operation": "Read" }]"#] {
        assert_eq!(findings(Fault::None, unusable, &[]).await.len(), 1);
    }
}

fn call_as(principal: Principal) -> Call {
    Call::new(principal, Instant::from_unix_millis(0).unwrap()).with_key(key(1))
}

fn note(last: char) -> Note {
    let wallet_id = WalletId::parse(&format!("wal_01jv000000e0080000000000{last:0>2}")).unwrap();
    Note { wallet_id }
}

// Verifies: ARC-055, DLV-006.
#[tokio::test]
async fn a_script_answers_in_turn_and_keeps_answers_by_key() {
    let script = r#"[
      { "name": "lost", "operation": "Write", "refusal": { "code": "WLT-0011" } },
      { "name": "done", "operation": "Write", "answer": { "number": 1 } },
      { "name": "later", "operation": "Write", "answer": { "number": 2 } }
    ]"#;
    let fake = NoteFake::new(script).unwrap();
    let call = call_as(Principal::module("movement"));
    let code = |refusal| Refused::from(refusal).failure.code().to_string();
    // The answer is lost, then known, then kept.
    assert_eq!(
        code(fake.write(&call, note('a')).await.unwrap_err()),
        "WLT-0011"
    );
    assert_eq!(fake.write(&call, note('a')).await.unwrap().number, 1);
    assert_eq!(fake.write(&call, note('a')).await.unwrap().number, 1);
    assert_eq!(
        code(fake.write(&call, note('b')).await.unwrap_err()),
        "WLT-0007"
    );
    let next = call.clone().with_key(key(2));
    assert_eq!(fake.write(&next, note('a')).await.unwrap().number, 2);
    assert_eq!(fake.carried_out(), ["Write", "Write", "Write"]);
    // What the script does not foresee is a fault, never an invented answer.
    assert_eq!(
        code(fake.read(&call, note('a')).await.unwrap_err()),
        "WLT-0001"
    );
}

// Verifies: ARC-055, ARC-036.
#[tokio::test]
async fn a_fake_refuses_what_the_declaration_refuses() {
    let fake = NoteFake::samples("").unwrap();
    let person = PartyId::parse(kit_contract::suite::PERSON).unwrap();
    let code = |refusal| Refused::from(refusal).failure.code().to_string();
    for principal in [
        Principal::person(Caller::Customer, person).unwrap(),
        Principal::module("savings"),
    ] {
        let refusal = fake
            .write(&call_as(principal), note('a'))
            .await
            .unwrap_err();
        assert_eq!(code(refusal), "WLT-0005");
    }
    assert!(Principal::person(Caller::System, person).is_none());
    assert!(NoteFake::new(r#"[{ "name": "a", "operation": "Erase", "answer": {} }]"#).is_err());
    let unknown = r#"[{ "name": "a", "operation": "Read", "refusal": { "code": "WLT-9999" } }]"#;
    assert!(NoteFake::new(unknown).is_err());
}

// Verifies: ARC-060.
#[test]
fn an_error_carries_its_values_and_shows_none() {
    let wallet_id = note('a').wallet_id;
    let error = NoteError::Closed { wallet_id };
    assert_eq!(
        format!("{error} {error:?}"),
        "WLT-1004 ACCOUNT_CLOSED WLT-1004 ACCOUNT_CLOSED"
    );
    let refused = Refused::from(kit_contract::Refusal::from(error));
    assert_eq!(
        Value::Object(refused.details),
        json!({ "walletId": wallet_id.to_string() })
    );
}

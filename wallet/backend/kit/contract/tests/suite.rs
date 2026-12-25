// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The suite finds every kind of broken implementation.

#![allow(clippy::unwrap_used)]

mod note;

use core::future::{Future, ready};
use core::sync::atomic::{AtomicUsize, Ordering};
use core::task::Poll;
use std::collections::BTreeMap;
use std::sync::Mutex;

use kit_contract::suite::{Bench, run};
use kit_contract::testing::Ask;
use kit_contract::{
    Admitted, Approval, Body, Call, Caller, Declared, Door, Halted, Operation, UuidText,
};
use kit_errors::GeneralError;
use kit_errors::codes::ledger::Ledger;
use note::{CASES, NoteDoor, NoteError, NoteFake, OPERATIONS, elsewhere, op};
use serde_json::json;

type Fake = NoteDoor<NoteFake>;

/// How an implementation is broken.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    IgnoresUnknownFields,
    LetsEverybodyIn,
    ForgetsAModule,
    AsksNoApproval,
    NeedsNoKey,
    CountsRepeats,
    CarriesOutAgain,
    ForgetsContent,
    KnowsTheKeyAlone,
    MixesOperations,
    DoesNotWait,
    AnswersOtherwise,
    RefusesOtherwise,
    HidesTheUnknown,
    ReportsNoEffect,
}

struct Broken {
    fault: Fault,
    fake: Fake,
    calls: AtomicUsize,
    second_effects: AtomicUsize,
    kept: Mutex<BTreeMap<String, Body>>,
    waiting: AtomicUsize,
}

fn key(last: usize) -> UuidText {
    UuidText::parse(&format!("00000000-0000-4000-8000-{last:012}")).unwrap()
}

/// The same call of a caller that everything admits.
fn let_in(call: &Call, name: &str) -> Call {
    let operation = Operation::find(OPERATIONS, name).unwrap();
    let first = operation.access.first().unwrap();
    let ask = Ask::by(operation, first).call().unwrap();
    call.key().cloned().map_or(ask.clone(), |k| ask.with_key(k))
}

impl Broken {
    fn change(&self, name: &str, call: Call, turn: usize, request: &mut Body) -> Call {
        match self.fault {
            Fault::IgnoresUnknownFields => {
                let mut value = request.clone().into_value();
                value.as_object_mut().unwrap().remove("notAField");
                *request = Body::new(value);
                call
            }
            Fault::LetsEverybodyIn => let_in(&call, name),
            Fault::NeedsNoKey if call.key().is_none() => call.with_key(key(9)),
            Fault::AsksNoApproval if name == "Send" && call.principal().party().is_some() => {
                let ask = Ask::new(op::Send::OPERATION, Caller::Customer).unwrap();
                ask.showing(&[Approval::Approve]).call().unwrap()
            }
            Fault::ForgetsContent => call.with_key(key(turn)),
            _ => call,
        }
    }

    /// The place in which this implementation keeps an answer, if it is broken there.
    fn place(&self, name: &str, call: &Call) -> Option<String> {
        let caller = call.principal().name();
        let key = call.key()?;
        match self.fault {
            Fault::KnowsTheKeyAlone => Some(format!("{name} {key}")),
            Fault::MixesOperations => Some(format!("{caller} {key}")),
            _ => None,
        }
    }
}

impl Door for Broken {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, name: &str, mut request: Body) -> Result<Body, Halted> {
        let turn = self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fault == Fault::ForgetsAModule && call.principal().name() == "savings" {
            return Err(GeneralError::NotAllowed.into());
        }
        let call = self.change(name, call.clone(), turn, &mut request);
        let place = self.place(name, &call);
        if let Some(answer) = place
            .as_ref()
            .and_then(|p| self.kept.lock().unwrap().get(p).cloned())
        {
            return Ok(answer);
        }
        if self.fault == Fault::DoesNotWait {
            // Both look before one of them has stored its answer.
            self.waiting.fetch_add(1, Ordering::SeqCst);
            let mut polled = false;
            core::future::poll_fn(|context| {
                context.waker().wake_by_ref();
                if core::mem::replace(&mut polled, true) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
            if self.waiting.fetch_sub(1, Ordering::SeqCst) > 1 {
                self.second_effects.fetch_add(1, Ordering::SeqCst);
            }
        }
        let outcome = self.fake.call(&call, name, request).await;
        if let (Some(place), Ok(answer)) = (place, &outcome) {
            self.kept.lock().unwrap().insert(place, answer.clone());
        }
        match (self.fault, outcome) {
            (Fault::CountsRepeats, Ok(_)) => Ok(Body::new(json!({ "number": turn }))),
            (Fault::AnswersOtherwise, Ok(_)) => Ok(Body::new(json!({ "number": 7 }))),
            (Fault::CarriesOutAgain, Ok(answer)) => {
                self.second_effects.fetch_add(1, Ordering::SeqCst);
                Ok(answer)
            }
            (Fault::RefusesOtherwise, Err(Halted::Refused(refused)))
                if refused.failure.code().number() > 1000 =>
            {
                Err(GeneralError::NotFound.into())
            }
            (Fault::HidesTheUnknown, Err(Halted::Unknown(_))) => {
                Err(GeneralError::DeadlineExceeded.into())
            }
            (_, outcome) => outcome,
        }
    }
}

struct Stage(Fault);

impl Bench for Stage {
    type Door = Broken;

    fn stage(&self, given: &str) -> impl Future<Output = Broken> + Send {
        ready(Broken {
            fault: self.0,
            fake: NoteDoor(NoteFake::samples(given).unwrap()),
            calls: AtomicUsize::new(0),
            second_effects: AtomicUsize::new(0),
            kept: Mutex::default(),
            waiting: AtomicUsize::new(0),
        })
    }

    fn effects(&self, door: &Broken) -> impl Future<Output = usize> + Send {
        let more = door.second_effects.load(Ordering::SeqCst);
        ready(match self.0 {
            Fault::ReportsNoEffect => 0,
            _ => door.fake.0.effects().saturating_add(more),
        })
    }
}

async fn findings(fault: Fault, cases: &str) -> Vec<String> {
    let documented = |found: &String| !found.contains("has no variant");
    let found = run::<_, NoteError>(&Stage(fault), OPERATIONS, cases, &elsewhere()).await;
    found.into_iter().filter(documented).collect()
}

// Verifies: DLV-006, ARC-055.
#[tokio::test]
async fn a_sound_implementation_passes_and_every_broken_one_is_found() {
    assert_eq!(findings(Fault::None, CASES).await, Vec::<String>::new());
    for (fault, wanted) in [
        (Fault::IgnoresUnknownFields, "note.Read: an unknown field"),
        (
            Fault::LetsEverybodyIn,
            "the module ledger, who is not named",
        ),
        (
            Fault::LetsEverybodyIn,
            "the caller partner, who is not named",
        ),
        (
            Fault::ForgetsAModule,
            "the module savings: is declared and refused with WLT-0005",
        ),
        (
            Fault::AsksNoApproval,
            "light: an answer instead of WLT-0012",
        ),
        (
            Fault::NeedsNoKey,
            "without a key: an answer instead of WLT-0002",
        ),
        (
            Fault::CountsRepeats,
            "a repeat does not get the first answer",
        ),
        (Fault::CarriesOutAgain, "a repeat is carried out again"),
        (Fault::ForgetsContent, "a repeat is carried out again"),
        (
            Fault::KnowsTheKeyAlone,
            "the key of another caller gets the stored answer",
        ),
        (
            Fault::MixesOperations,
            "the key of another operation gets the stored answer",
        ),
        (
            Fault::DoesNotWait,
            "two at the same time are both carried out",
        ),
        (Fault::AnswersOtherwise, "differs from the sample at number"),
        (
            Fault::RefusesOtherwise,
            "refused with WLT-0004 instead of WLT-1004",
        ),
        (
            Fault::HidesTheUnknown,
            "lost: WLT-0011 instead of unknown, WLT-1604",
        ),
        (Fault::ReportsNoEffect, "the bench reports no effect"),
    ] {
        let found = findings(fault, CASES).await;
        assert!(
            found.iter().any(|f| f.contains(wanted)),
            "{fault:?}: {found:?}"
        );
    }
}

// Verifies: DLV-006.
#[tokio::test]
async fn the_samples_must_show_everything_that_the_declaration_promises() {
    for (from, to, wanted) in [
        (
            r#""foreign": true, "#,
            "",
            "note.Read: needs a sample of a person with the object of",
        ),
        (
            r#""foreign": true, "request": { "$": "other" },
      "refusal": { "code": "WLT-0004" }"#,
            r#""foreign": true, "request": { "$": "other" },
      "refusal": { "code": "WLT-0005" }"#,
            "must not say that it exists",
        ),
        (
            r#""approval": "session""#,
            r#""approval": "approve+""#,
            "note.Send: needs one request of the caller customer that is refused with WLT-0012",
        ),
        (
            r#""operation": "Upload""#,
            r#""operation": "Erase""#,
            "note.Upload: no sample with an answer",
        ),
        (
            r#""operation": "Upload""#,
            r#""operation": "Erase""#,
            "part: no operation Erase",
        ),
        (
            "WLT-1001",
            "WLT-0004",
            "WLT-1001: no sample with this refusal",
        ),
        (
            "WLT-1001",
            "WLT-1002",
            "WLT-1002: has a sample and stands elsewhere",
        ),
    ] {
        assert!(CASES.contains(from), "{from}");
        // The fake would not even start with a wrong script, so the fault is only in the samples.
        let found = findings(Fault::None, &CASES.replace(from, to)).await;
        assert!(found.iter().any(|f| f.contains(wanted)), "{to}: {found:?}");
    }
}

// Verifies: DLV-004.
#[tokio::test]
async fn a_code_of_the_document_without_a_variant_is_found() {
    let found = run::<_, NoteError>(&Stage(Fault::None), OPERATIONS, CASES, &elsewhere()).await;
    let wanted = format!(
        "{}: stands in the document and has no variant",
        Ledger::DAY_CLOSED.code()
    );
    assert!(found.contains(&wanted), "{found:?}");
    assert!(!found.iter().any(|f| f.contains("WLT-1004")), "{found:?}");
}

// Verifies: DLV-006.
#[tokio::test]
async fn unusable_samples_are_refused_with_their_fault() {
    for (cases, wanted) in [
        ("", "EOF"),
        ("[{}]", "missing field"),
        (
            r#"[{ "name": "a", "operation": "Read" }]"#,
            "needs an answer",
        ),
        (
            r#"[{ "name": "a", "operation": "Read", "answer": {}, "refusal": { "code": "WLT-0004" } }]"#,
            "needs an answer",
        ),
        (
            r#"[{ "name": "a", "operation": "Read", "approval": "maybe", "answer": {} }]"#,
            "unknown word",
        ),
        (
            r#"[{ "name": "a", "operation": "Read", "foreign": true, "answer": {} }]"#,
            "must be refused",
        ),
        (
            r#"[{ "name": "a", "operation": "Read", "answer": { "$": "b" } }]"#,
            "no object",
        ),
        (
            r#"{ "objects": { "a": { "$": "a" } }, "cases": [{ "$": "a" }] }"#,
            "refers to itself",
        ),
        (r#"{ "cases": [], "other": 1 }"#, "unknown field"),
    ] {
        let found = findings(Fault::None, cases).await;
        assert!(
            matches!(found.as_slice(), [one] if one.contains(wanted)),
            "{cases}: {found:?}"
        );
    }
}

// Verifies: ARC-091.
#[test]
fn the_door_and_the_types_name_the_same_operations() {
    let names: Vec<&str> = OPERATIONS.iter().map(|o| o.name).collect();
    assert_eq!(names, ["Read", "Write", "Send", "Upload"]);
    let call = Ask::new(op::Write::OPERATION, Caller::System)
        .unwrap()
        .call();
    let admitted = Admitted::<op::Write>::check(&call.unwrap()).unwrap();
    assert_eq!(format!("{admitted:?}"), "Admitted(note.Write, System)");
}

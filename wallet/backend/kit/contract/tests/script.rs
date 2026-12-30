// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The script of a fake keeps to the rules for repeats, and one fake serves every caller.

#![allow(clippy::unwrap_used)]

mod note;

use kit_contract::testing::{Ask, admitted};
use kit_contract::{
    Admitted, Caller, DbStore, Declared, Door, FilePart, Halt, Halted, Module, Refusal, Value,
    Wire, settle,
};
use kit_errors::{Failure, GeneralError, Outcome, RecordId, ToRead, UnknownCode, Unresolved};
use kit_ids::{MovementId, WalletId};
use note::{CASES, Note, NoteApi, NoteDoor, NoteError, NoteFake, Upload, op};
use serde_json::json;

fn note(last: char) -> Note {
    let wallet_id = WalletId::parse(&format!("wal_01jv000000e0080000000000{last:0>2}")).unwrap();
    Note { wallet_id }
}

fn code(refusal: Refusal<NoteError>) -> String {
    refusal.pass().failure.code().to_string()
}

fn asked<O: Declared>(ask: impl Fn(Ask) -> Ask) -> Admitted<O> {
    let base = Ask::new(O::OPERATION, Caller::System).unwrap();
    Admitted::check(&ask(base).call().unwrap()).unwrap()
}

// Verifies: ARC-055, DLV-006.
#[tokio::test]
async fn a_script_answers_in_turn_and_keeps_answers_by_key() {
    let script = r#"[
      { "name": "down", "operation": "Write", "refusal": { "code": "WLT-0009" } },
      { "name": "done", "operation": "Write", "answer": { "number": 1 } },
      { "name": "later", "operation": "Write", "answer": { "number": 2 } }
    ]"#;
    let fake = NoteFake::new(script).unwrap();
    let first = admitted::<op::Write>(Caller::System).unwrap();
    let write = async |call: &Admitted<op::Write>, last| {
        fake.write(&mut (), call, note(last))
            .await
            .map(|count| count.number)
    };
    assert_eq!(code(write(&first, 'a').await.unwrap_err()), "WLT-0009");
    assert_eq!(write(&first, 'a').await.unwrap(), 1);
    assert_eq!(write(&first, 'a').await.unwrap(), 1);
    assert_eq!(code(write(&first, 'b').await.unwrap_err()), "WLT-0007");
    // Another module with the same key has an intention of its own.
    let other = asked::<op::Write>(|ask| ask.from_module(Module::Savings));
    assert_eq!(write(&other, 'a').await.unwrap(), 2);
    assert_eq!((fake.carried_out().len(), fake.effects()), (3, 2));
    // What the script does not foresee is a fault, never an invented answer.
    let read = admitted::<op::Read>(Caller::System).unwrap();
    let refusal = fake.read(&mut (), &read, note('a')).await.unwrap_err();
    assert_eq!(code(refusal), "WLT-0001");
}

// Verifies: ARC-055, DLV-006.
#[tokio::test]
async fn an_unknown_result_stays_unknown_and_can_be_asked_again() {
    let script = r#"[
      { "name": "lost", "operation": "Send",
        "unknown": { "code": "WLT-0011", "movementId": "mov_01jv000000e00800000000000m" } },
      { "name": "known", "operation": "Send", "answer": { "number": 1 } }
    ]"#;
    let fake = NoteFake::new(script).unwrap();
    let call = admitted::<op::Send>(Caller::System).unwrap();
    let end = fake.send(&mut (), &call, note('a')).await.unwrap_err();
    let Halt::Unknown(unresolved) = end else {
        unreachable!("an unknown result is no refusal");
    };
    assert_eq!(unresolved.code().to_string(), "WLT-0011");
    let answer = fake.send(&mut (), &call, note('a')).await.unwrap();
    assert_eq!(answer.number, 1);
}

// Verifies: ARC-055, DLV-006.
#[tokio::test]
async fn an_unknown_result_can_name_a_record_instead_of_a_movement() {
    let script = r#"[
      { "name": "lost", "operation": "Send",
        "unknown": { "code": "WLT-0011", "recordId": "crd_01jv000000e00800000000000m" } }
    ]"#;
    let fake = NoteFake::new(script).unwrap();
    let call = admitted::<op::Send>(Caller::System).unwrap();
    let end = fake.send(&mut (), &call, note('a')).await.unwrap_err();
    let Halt::Unknown(unresolved) = end else {
        unreachable!("an unknown result is no refusal");
    };
    let record = RecordId::parse("crd_01jv000000e00800000000000m").unwrap();
    assert_eq!(unresolved.to_read(), ToRead::Record(record));
}

// Verifies: DLV-006.
#[test]
fn a_script_that_cannot_happen_is_refused() {
    for (end, wanted) in [
        (
            r#""operation": "Erase", "answer": {}"#,
            "no operation Erase",
        ),
        (
            r#""operation": "Read", "refusal": { "code": "WLT-9999" }"#,
            "no code WLT-9999",
        ),
        (
            r#""operation": "Write", "unknown": { "code": "WLT-0011", "movementId": "" }"#,
            "acts",
        ),
        (
            r#""operation": "Send", "unknown": { "code": "WLT-0004", "movementId": "" }"#,
            "WLT-0004",
        ),
        (
            r#""operation": "Send", "unknown": { "code": "WLT-0011" }"#,
            "one movement or one record",
        ),
        (
            r#""operation": "Send", "unknown": { "code": "WLT-0011",
                "movementId": "mov_01jv000000e00800000000000m",
                "recordId": "crd_01jv000000e00800000000000m" }"#,
            "one movement or one record",
        ),
    ] {
        let fault = NoteFake::new(&format!(r#"[{{ "name": "a", {end} }}]"#))
            .err()
            .unwrap();
        assert!(fault.to_string().contains(wanted), "{fault}");
    }
}

// Verifies: ARC-055.
#[tokio::test]
async fn each_part_of_a_file_has_its_own_first_answer() {
    let fake = NoteFake::samples("").unwrap();
    let call = admitted::<op::Upload>(Caller::Customer).unwrap();
    let part = |value: Value| Upload {
        part: FilePart::read(value).unwrap(),
    };
    let send = async |value| {
        let answer = fake.upload(&mut (), &call, part(value)).await;
        answer.map_or_else(code, |count| count.number.to_string())
    };
    let digest = "0".repeat(64);
    let head =
        json!({ "kind": "letter", "mediaType": "image/jpeg", "sizeBytes": "4", "sha256": digest });
    let first = json!({ "content": "YWI=", "head": head });
    assert_eq!(send(json!({ "position": 1, "content": "YWI=" })).await, "1");
    assert_eq!(send(first.clone()).await, "2");
    assert_eq!(send(first).await, "2");
    assert_eq!(
        send(json!({ "position": 1, "content": "YWE=" })).await,
        "WLT-0007"
    );
    assert_eq!(fake.effects(), 2);
}

/// A caller that is written for real transactions of `kit-db`. It is given the fake as it would
/// be given the module; this compiles, and a test with a database runs it.
#[expect(dead_code, reason = "that it compiles is the proof")]
async fn in_a_transaction<N: NoteApi<Store = DbStore>>(
    ctx: &mut kit_db::Context,
    cause: kit_db::Cause,
    notes: &N,
) -> Result<u32, Refusal<NoteError>> {
    struct Fault(Refusal<NoteError>);
    impl From<kit_db::DbError> for Fault {
        fn from(error: kit_db::DbError) -> Self {
            Self(Failure::internal(error).into())
        }
    }
    ctx.transaction_boxed(cause, |tx| {
        Box::pin(async move {
            let call = admitted::<op::Write>(Caller::System).ok_or(GeneralError::NotAllowed);
            let call = call.map_err(|error| Fault(error.into()))?;
            let count = notes.write(tx, &call, note('a')).await.map_err(Fault)?;
            Ok::<u32, Fault>(count.number)
        })
    })
    .await
    .map_err(|Fault(refusal)| refusal)
}

/// The same fake, once asked alone and once for callers with a database.
// Verifies: DLV-006, ARC-050.
#[test]
fn one_fake_serves_callers_with_and_without_a_database() {
    fn takes<N: NoteApi<Store = DbStore>>(_: &N) {}
    fn is_door<D: Door>(_: &D) {}
    let fake = NoteFake::samples("").unwrap();
    is_door(&NoteDoor(NoteFake::new(CASES).unwrap()));
    takes(&fake.with_store::<DbStore>());
}

// Verifies: ARC-060.
#[test]
fn a_question_mark_keeps_refused_and_unknown_apart() {
    fn above(below: Result<(), Halt<NoteError>>) -> Result<(), Halt<NoteError>> {
        below.map_err(Halt::pass)?;
        Ok(())
    }
    let movement = MovementId::parse("mov_01jv000000e00800000000000m").unwrap();
    let lost = || Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, movement);
    assert!(matches!(above(Err(lost().into())), Err(Halt::Unknown(_))));
    let closed = NoteError::Closed {
        wallet_id: note('a').wallet_id,
    };
    let Err(Halt::Passed(refused)) = above(Err(closed.into())) else {
        unreachable!("a refusal is passed on");
    };
    assert_eq!(refused.details.len(), 1);
    assert!(matches!(settle(Outcome::Done(1)), Ok(1)));
    assert!(matches!(
        settle::<()>(Outcome::Unknown(lost())),
        Err(Halted::Unknown(_))
    ));
    let refusal: Refusal<NoteError> = GeneralError::NotFound.into();
    assert!(matches!(Halted::from(refusal), Halted::Refused(_)));
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small interface with one operation of each effect, and its fake.

#![allow(missing_docs, reason = "for tests only")]
#![allow(dead_code, reason = "not every test uses all of it")]

use kit_contract::{
    Access, Approval, Assurance, Caller, Effect, FilePart, Heavier, Module, Operation,
};
use kit_errors::codes::ledger::Ledger;
use kit_ids::WalletId;

const READ: Operation = Operation {
    name: "Read",
    full_name: "note.Read",
    effect: Effect::Reads,
    access: &[
        Access::new(Caller::Customer, &[Approval::Session]),
        Access::new(Caller::Staff, &[Approval::Permission]),
        Access::modules(&[Module::Movement], &[Approval::None]),
    ],
    permissions: &["wallet.note.view"],
    feature: "",
    assurance: Assurance::Al1,
    steps: &[],
    acts: &[],
    confirmation: "",
    part: "",
    takes_id: true,
};
const WRITE: Operation = Operation {
    name: "Write",
    full_name: "note.Write",
    effect: Effect::Writes,
    access: &[Access::modules(
        &[Module::Movement, Module::Savings],
        &[Approval::None],
    )],
    steps: &["write"],
    ..READ
};
const SEND: Operation = Operation {
    name: "Send",
    full_name: "note.Send",
    effect: Effect::Acts,
    access: &[
        Access::new(Caller::Customer, &[Approval::Session]).heavier(&[Heavier {
            needs: &[Approval::Approve],
            when: "above the limit",
        }]),
        Access::modules(&[Module::Movement], &[Approval::None]),
    ],
    steps: &["send"],
    acts: &["payment"],
    ..READ
};
const UPLOAD: Operation = Operation {
    name: "Upload",
    full_name: "note.Upload",
    effect: Effect::Writes,
    part: "part",
    takes_id: false,
    access: &[Access::new(Caller::Customer, &[Approval::Session])],
    steps: &["upload"],
    ..READ
};

kit_contract::message! {
    /// A request.
    pub struct Note {
        /// The wallet.
        wallet_id: WalletId,
    }

    /// A request with a part of a file.
    pub struct Upload {
        /// The part.
        part: FilePart,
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
        Closed { wallet_id: WalletId } = ACCOUNT_CLOSED, FailedPrecondition, NewIntention;
    }
}

kit_contract::interface! {
    /// One operation of each effect.
    pub trait NoteApi, NoteDoor, NoteError {
        /// Reads.
        reads Read(READ) fn read(Note) -> Count;
        /// Writes.
        writes Write(WRITE) fn write(Note) -> Count;
        /// Sends.
        acts Send(SEND) fn send(Note) -> Count;
        /// Takes a file.
        writes Upload(UPLOAD) fn upload(Upload) -> Count;
    }
}

/// The codes that no sample needs here: the enumeration is much smaller than the document.
pub(crate) fn elsewhere() -> Vec<kit_errors::Code> {
    let own = [
        Ledger::ACCOUNT_NOT_FOUND.code(),
        Ledger::ACCOUNT_CLOSED.code(),
    ];
    Ledger::ALL
        .iter()
        .filter(|c| !own.contains(c))
        .copied()
        .collect()
}

pub(crate) const CASES: &str = r#"{
  "objects": {
    "own": { "walletId": "wal_01jv000000e00800000000000a" },
    "other": { "$": "own", "walletId": "wal_01jv000000e00800000000000b" },
    "large": { "walletId": "wal_01jv000000e00800000000000c" },
    "lost": { "walletId": "wal_01jv000000e00800000000000d" },
    "part": { "position": 1, "content": "YWI=" }
  },
  "cases": [
    { "name": "read", "operation": "Read", "request": { "$": "own" }, "answer": { "number": 1 } },
    { "name": "foreign", "operation": "Read", "foreign": true, "request": { "$": "other" },
      "refusal": { "code": "WLT-0004" } },
    { "name": "unknown", "operation": "Read", "caller": "system", "request": { "$": "other" },
      "refusal": { "code": "WLT-1001" } },
    { "name": "write", "operation": "Write", "request": { "$": "own" }, "answer": { "number": 1 } },
    { "name": "closed", "operation": "Write", "request": { "$": "other" },
      "refusal": { "code": "WLT-1004", "values": { "$": "other" } } },
    { "name": "send", "operation": "Send", "request": { "$": "own" }, "answer": { "number": 1 } },
    { "name": "send foreign", "operation": "Send", "foreign": true, "request": { "$": "other" },
      "refusal": { "code": "WLT-0004" } },
    { "name": "light", "operation": "Send", "caller": "customer", "approval": "session",
      "request": { "$": "large" }, "refusal": { "code": "WLT-0012" } },
    { "name": "heavy", "operation": "Send", "caller": "customer", "approval": "approve",
      "request": { "$": "large" }, "answer": { "number": 2 } },
    { "name": "lost", "operation": "Send", "caller": "system", "request": { "$": "lost" },
      "unknown": { "code": "WLT-1604", "movementId": "mov_01jv000000e00800000000000m" } },
    { "name": "part", "operation": "Upload", "request": { "part": { "$": "part" } },
      "answer": { "number": 1 } },
    { "name": "first part", "operation": "Upload", "request": { "part": { "$": "part", "position": 0,
      "head": { "kind": "letter", "mediaType": "image/jpeg", "sizeBytes": "4",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000" } } },
      "answer": { "number": 2 } },
    { "name": "other bytes", "operation": "Upload", "request": { "part": { "$": "part", "content": "YWE=" } },
      "answer": { "number": 3 } }
  ]
}"#;

kit_contract::fake! {
    /// The fake.
    pub struct NoteFake for crate::note: NoteApi(NoteError);
    reads Read fn read(Note) -> Count;
    writes Write fn write(Note) -> Count;
    acts Send fn send(Note) -> Count;
    writes Upload fn upload(Upload) -> Count;
}

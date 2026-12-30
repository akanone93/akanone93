// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A request leaves only with an instruction and a permit that fit it and each other.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Amount, Common, Env, Exit, Expected, Hash, Instruction, Permit, Permitted, Refusal, Word as _,
};
use support::permitted::{Transfer, checked, permit_for, request_for};
use support::samples::INSTRUCTION_ID;
use support::{CELL, ENDS, MADE, OTHER_CELL, PERMIT_ID, common, expected, instruction, w};

/// Everything that belongs to one payment; a test changes one part.
#[derive(Clone)]
struct Papers {
    instruction: Instruction,
    instruction_common: Common,
    permit: Permit,
    permit_common: Common,
    request: Transfer,
    now: &'static str,
}

impl Papers {
    fn new(instruction: Instruction) -> Self {
        let instruction_common = common(INSTRUCTION_ID);
        let statement = checked(&instruction_common, &instruction);
        Self {
            permit: permit_for(&instruction, statement.hash()),
            permit_common: common(PERMIT_ID),
            request: request_for(&instruction),
            instruction,
            instruction_common,
            now: MADE,
        }
    }

    fn check(&self) -> Option<Refusal> {
        let instruction = checked(&self.instruction_common, &self.instruction);
        let permit = checked(&self.permit_common, &self.permit);
        Permitted::check(self.request.clone(), instruction, permit, w(self.now)).err()
    }
}

// Verifies: PRF-009.
#[test]
fn a_request_with_both_statements_is_permitted() {
    let cash = Instruction {
        exit: Exit::Cash,
        connector: None,
        op: None,
        ..instruction()
    };
    for instruction in [instruction(), cash] {
        let papers = Papers::new(instruction);
        assert_eq!(papers.check(), None);
        let permitted = Permitted::check(
            papers.request.clone(),
            checked(&papers.instruction_common, &papers.instruction),
            checked(&papers.permit_common, &papers.permit),
            w(MADE),
        )
        .unwrap();
        assert!(*permitted.request() == papers.request);
        assert!(*permitted.instruction().body() == papers.instruction);
        assert!(*permitted.permit().body() == papers.permit);
        assert_eq!(format!("{permitted:?}"), "Permitted(..)");
    }
}

// Verifies: PRF-009.
// Example: PRF-009/a.
#[test]
fn a_request_that_asks_for_something_else_is_refused() {
    let right = Papers::new(instruction());
    let changes: [fn(&mut Transfer); 7] = [
        |request| request.amount = Amount::new(500_000).unwrap(),
        |request| request.currency = w("USD"),
        |request| request.to = w("phone:+251911223345"),
        |request| request.request_key = w("key-2"),
        |request| request.op = Some(w("refund")),
        |request| request.connector = Some(w("switch-2")),
        |request| request.connector = None,
    ];
    for change in changes {
        let mut papers = right.clone();
        change(&mut papers.request);
        assert_eq!(papers.check(), Some(Refusal::Permit));
    }
}

// Verifies: PRF-009.
#[test]
fn a_permit_for_something_else_is_refused() {
    let right = Papers::new(instruction());
    let changes: [fn(&mut Permit); 7] = [
        |permit| permit.instruction = Hash::of(b"other"),
        |permit| permit.amount = Amount::new(500_000).unwrap(),
        |permit| permit.currency = w("USD"),
        |permit| permit.to_hash = Hash::of(b"phone:+251911223345"),
        |permit| permit.request_key = w("key-2"),
        |permit| permit.op = Some(w("refund")),
        |permit| permit.connector = Some(w("switch-2")),
    ];
    for change in changes {
        let mut papers = right.clone();
        change(&mut papers.permit);
        assert_eq!(papers.check(), Some(Refusal::Permit));
    }
    let mut longer = right;
    longer.permit_common.exp = w("2026-12-23T09:15:04.121Z");
    assert_eq!(longer.check(), Some(Refusal::Permit));
}

// Verifies: PRF-009. An instruction that differs from the permitted one in any member has another
// hash, also where the permit copies nothing of the member.
#[test]
fn a_changed_instruction_has_no_permit() {
    let right = Papers::new(instruction());
    let changes: [fn(&mut Instruction); 5] = [
        |order| order.movement = w("mov_01jv0000000000000000000001"),
        |order| order.from = w("lac_01jv0000000000000000000001"),
        |order| order.payer = w("pty_01jv0000000000000000000001"),
        |order| order.exit = Exit::Bank,
        |order| order.to = w("phone:+251911223345"),
    ];
    for change in changes {
        let mut papers = right.clone();
        change(&mut papers.instruction);
        papers.request = request_for(&papers.instruction);
        assert_eq!(papers.check(), Some(Refusal::Permit));
    }
}

// Verifies: PRF-009.
#[test]
fn nothing_leaves_from_not_after_on() {
    let mut papers = Papers::new(instruction());
    papers.now = "2026-12-23T09:15:04.119Z";
    assert_eq!(papers.check(), None);
    papers.now = ENDS;
    assert_eq!(papers.check(), Some(Refusal::Time));
}

// Verifies: PRF-009. Statements of two cells or environments never belong together.
#[test]
fn a_permit_of_another_cell_or_environment_is_refused() {
    let papers = Papers::new(instruction());
    let foreign_cell = Common {
        iss: w(&format!("spiffe://{OTHER_CELL}.live/guard")),
        cell: w(OTHER_CELL),
        ..common(PERMIT_ID)
    };
    let test = Common {
        iss: w(&format!("spiffe://{CELL}.test/guard")),
        env: Env::Test,
        ..common(PERMIT_ID)
    };
    for common in [foreign_cell, test] {
        let cell = common.cell.clone();
        let expected = Expected {
            issuer: common.iss.as_str(),
            env: common.env,
            ..expected(&cell)
        };
        let permit = support::permitted::checked_by(&expected, &common, &papers.permit);
        let instruction = checked(&papers.instruction_common, &papers.instruction);
        let result = Permitted::check(papers.request.clone(), instruction, permit, w(MADE));
        assert_eq!(result.err(), Some(Refusal::Permit));
    }
    assert_eq!(Refusal::Permit.write(), "permit");
}

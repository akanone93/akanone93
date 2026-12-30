// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Instruction and permit: every one that does not fit is refused.

use connectors::{Order, Wanted};

use crate::signer::{Payment, STRANGER};
use crate::world::{START, identity, trust};

fn order_at(wanted: Wanted<'_>, both: &(String, String), at: i64) -> Option<Order> {
    let now = kit_ids::Instant::from_unix_millis(at).unwrap();
    trust().order(wanted, &both.0, &both.1, now)
}

const KEY: &str = "00000000-0000-4000-9000-000000000001";

fn payment() -> Payment<'static> {
    Payment {
        n: 1,
        request_key: KEY,
        connector: "net-a",
        amount: 100_000,
        not_after: START + 60_000,
    }
}

// Verifies: CNX-022.
#[test]
fn a_permit_that_is_missing_old_forged_or_for_something_else_is_refused() {
    let program = identity("program");
    let wanted = Wanted {
        program: &program,
        connector: "net-a",
        operation: "SendPayment",
        request_key: KEY,
    };
    let payment = payment();
    let both = payment.statements();
    let order = order_at(wanted, &both, START).unwrap();
    assert_eq!((order.amount, order.currency.as_str()), (100_000, "XAF"));
    assert_eq!(order.movement, payment.movement());

    let refused = |both: &(String, String), why: &str| {
        assert!(order_at(wanted, both, START).is_none(), "{why}");
    };
    let (instruction, permit) = both.clone();
    refused(&(instruction.clone(), String::new()), "no permit");
    refused(&(String::new(), permit.clone()), "no instruction");
    refused(&(permit.clone(), instruction.clone()), "exchanged");
    let forged = payment.signed_permit(STRANGER, &instruction);
    refused(&(instruction.clone(), forged), "a permit of a stranger");
    let own = payment.signed_instruction(STRANGER);
    refused(&(own, permit.clone()), "an instruction of a stranger");
    // Another amount under the same ID, with the permit of the first.
    let changed = Payment {
        amount: 1_000_000,
        ..payment
    };
    let larger = changed.statements();
    refused(
        &(larger.0.clone(), permit.clone()),
        "permit for another instruction",
    );
    refused(
        &(instruction.clone(), larger.1),
        "instruction for another permit",
    );
    assert!(
        order_at(wanted, &both, START + 60_000).is_none(),
        "from not_after on"
    );

    for other in [
        Wanted {
            connector: "net-b",
            ..wanted
        },
        Wanted {
            operation: "RefundPayment",
            ..wanted
        },
        Wanted {
            request_key: "00000000-0000-4000-9000-000000000002",
            ..wanted
        },
        Wanted {
            program: "spiffe://cel_01jv0000000000000000000000.test/other",
            ..wanted
        },
    ] {
        assert!(order_at(other, &both, START).is_none(), "{other:?}");
    }
}

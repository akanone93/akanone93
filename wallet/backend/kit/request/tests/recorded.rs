// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A used and a refused pass and purpose stand in the chain, each with one line of a module.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "a test stops at what fails and takes its values from the machine"
)]

mod support;

use kit_db::{Cause, DbError, IdempotencyKey, Migration};
use kit_record::{Journal, RECORD_MIGRATION};
use kit_request::{PASS_MIGRATION, PassFault, Refused, UseFault, record_refusal, use_pass};
use kit_testdb::TestDb;
use support::{Make, NOW, SUBMIT, World};

kit_db::module!(Vouchers = "vouchers");

const MIGRATIONS: &[Migration] = &[
    PASS_MIGRATION,
    RECORD_MIGRATION,
    Migration::new(
        10,
        "0010_things",
        "SELECT kit.add_module('vouchers');
         SELECT kit.add_part('maker', '{vouchers}', '{}');
         SELECT kit.set_record_limit('vouchers', 1000000, 2000000);",
    ),
];

// Verifies: PRF-016, SCR-120.
#[tokio::test(flavor = "multi_thread")]
async fn a_used_and_a_refused_pass_are_told() {
    let db = TestDb::new(MIGRATIONS).await;
    let world = World::new();
    let journal = Journal::new("engine", [1; 16], kit_db::Digest::new([9; 32])).unwrap();
    let mut make = Make::of("movement.Submit", &world.phone);
    make.nonce = 1;
    let passed = world
        .check("engine", &world.pass(&make), &SUBMIT, NOW)
        .unwrap();
    let key = IdempotencyKey::parse("018f2c6e-0000-7000-8000-000000000001").unwrap();
    let mut ctx = db.context("maker", "vouchers");
    let mut results = Vec::new();
    for _ in 0..2 {
        let used: Result<(), UseFault> = ctx
            .transaction_boxed(Cause::operation("movement.Submit"), |tx| {
                Box::pin(use_pass(tx, Vouchers, &journal, &passed, &SUBMIT, key))
            })
            .await;
        results.push(used);
    }
    assert_eq!(results, [Ok(()), Err(UseFault::Used)]);
    for refused in [Refused::Used(&passed), Refused::Pass(PassFault::Signature)] {
        let told = record_refusal(&mut ctx, Vouchers, &journal, &SUBMIT, refused).await;
        assert_eq!(told, Ok::<_, DbError>(()));
    }
    let kinds = db.ask(
        "SELECT string_agg(concat_ws(' ', kind, b ->> 'op', b ->> 'result'), ', ' ORDER BY seq)
         FROM (SELECT kind, seq, (entry::jsonb ->> 'body')::jsonb AS b FROM vouchers.kit_records) r",
    );
    assert_eq!(
        kinds,
        "start program.start, change movement.Submit, \
         denied movement.Submit WLT-0003, signal call_replayed WLT-0003, \
         denied movement.Submit WLT-0003, signal call_refused WLT-0003"
    );
    let named = db.ask(
        "SELECT count(*) FROM vouchers.kit_records
         WHERE (entry::jsonb ->> 'body')::jsonb ->> 'principal' LIKE 'pty\\_%'
           AND (entry::jsonb ->> 'body')::jsonb ->> 'subjects' LIKE '%ses\\_%'
           AND (entry::jsonb ->> 'body')::jsonb ->> 'trace' IS NOT NULL",
    );
    assert_eq!(named, "3");
}

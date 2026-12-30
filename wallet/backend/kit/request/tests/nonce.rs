// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The nonce of a pass counts once, in the database, also between two programs.
#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "a test stops at what fails and takes its values from the machine"
)]

mod support;

use kit_contract::Operation;
use kit_db::{Cause, Context, DbError, IdempotencyKey, Migration, Owner as _, check_queries};
use kit_request::{PASS_MIGRATION, Passed, UseFault, forget_passes, pass_checks, record};
use kit_testdb::TestDb;
use support::{BALANCE_READ, Make, NOW, POST, SUBMIT, World, at};

kit_db::module!(Vouchers = "vouchers");

const MIGRATIONS: &[Migration] = &[
    PASS_MIGRATION,
    Migration::new(
        10,
        "0010_things",
        "SELECT kit.add_module('vouchers');
         SELECT kit.add_part('maker', '{vouchers}', '{}');",
    ),
];

fn key(last: u8) -> IdempotencyKey {
    IdempotencyKey::parse(&format!("018f2c6e-0000-7000-8000-0000000000{last:02}")).unwrap()
}

async fn use_it(
    mut ctx: Context,
    passed: &Passed,
    operation: &'static Operation,
    key: IdempotencyKey,
) -> Result<(), UseFault> {
    let cause = Cause::operation("vouchers.Use");
    ctx.transaction_boxed(cause, |tx| {
        Box::pin(record(tx, Vouchers, passed, operation, key))
    })
    .await
}

// Verifies: PRF-016, SCR-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_nonce_counts_once() {
    let db = TestDb::new(MIGRATIONS).await;
    let world = World::new();
    let context = || db.context("maker", "vouchers");
    let found = check_queries(&mut context(), &pass_checks::<Vouchers>()).await;
    assert_eq!(found, Ok(vec![]));
    let pass = |nonce| {
        let mut make = Make::of("movement.Submit", &world.phone);
        make.nonce = nonce;
        world.pass(&make)
    };
    let check = |bytes: &[u8], operation| world.check("engine", bytes, operation, NOW).unwrap();

    // Twice at the same moment in two programs: one wins.
    let bytes = pass(1);
    let (one, two) = (check(&bytes, &SUBMIT), check(&bytes, &SUBMIT));
    let (first, second) = tokio::join!(
        use_it(context(), &one, &SUBMIT, key(1)),
        use_it(context(), &two, &SUBMIT, key(1)),
    );
    let mut results = [first, second];
    results.sort_by_key(Result::is_err);
    assert_eq!(results, [Ok(()), Err(UseFault::Used)]);

    // A step below may be repeated with its key, and with no other.
    let mut payout = Make::of("settlement.PayOutNow", &world.phone);
    payout.nonce = 3;
    let below = check(&world.pass(&payout), &POST);
    assert_eq!(use_it(context(), &below, &POST, key(2)).await, Ok(()));
    assert_eq!(use_it(context(), &below, &POST, key(2)).await, Ok(()));
    let other = use_it(context(), &below, &POST, key(3)).await;
    assert_eq!(other, Err(UseFault::Used));

    // What only reads notes nothing.
    let read = check(&pass(2), &BALANCE_READ);
    assert_eq!(
        use_it(context(), &read, &BALANCE_READ, key(4)).await,
        Ok(())
    );
    assert_eq!(db.ask("SELECT count(*) FROM vouchers.kit_passes"), "2");

    // The database keeps a used pass, whoever asks.
    for statement in [
        "DELETE FROM vouchers.kit_passes",
        "UPDATE vouchers.kit_passes SET nonce = gen_random_uuid()",
        "TRUNCATE vouchers.kit_passes",
    ] {
        let refused = db.psql("maker", &["SET ROLE things_write", statement]);
        assert!(refused.is_err(), "{statement}");
    }
    let short = db.psql(
        "maker",
        &[
            "SET ROLE things_write",
            "INSERT INTO vouchers.kit_passes VALUES (gen_random_uuid(), gen_random_uuid(), \
             'movement.Submit', gen_random_uuid(), transaction_timestamp(), gen_random_uuid())",
        ],
    );
    assert!(short.is_err());
    let mut ctx = context();
    let removed = ctx
        .transaction_boxed(Cause::operation("vouchers.Forget"), |tx| {
            Box::pin(async move { forget_passes(tx, Vouchers, at(NOW)).await })
        })
        .await;
    assert_eq!(removed, Ok::<_, DbError>(0));
    assert_eq!(Vouchers::MODULE.name(), "vouchers");
}

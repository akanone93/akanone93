// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sealed proof goes into the transaction of its cause, from the part that writes movements,
//! and nobody of the cell reads, changes or removes it.

use kit_db::{Cause, DbError, KIT_MIGRATIONS, Migration};

use crate::harness::{SAMPLE, context, empty, id};

const MOVERS: Migration = Migration::new(
    11,
    "0011_movers",
    "SELECT kit.add_module('movement'); SELECT kit.add_part('part_mover', '{movement}', '{}');",
);

// Verifies: SAF-019, PRF-011.
#[tokio::test]
async fn only_the_part_of_movements_hands_over_a_proof_with_its_cause() {
    let (database, lock) = empty().await;
    let steps = [KIT_MIGRATIONS, &[SAMPLE, MOVERS]].concat();
    let migrated = database.context("wallet_owner").migrate(&steps).await;
    assert_eq!(migrated, Ok(steps.len()));
    drop(lock);

    let cause = || Cause::operation("sample.Seal");
    let mover = database.open("part_mover");
    let proof = [7_u8; 64];
    let seal = async |movement: u8, sealed: &[u8]| {
        let mut ctx = context(&mover);
        ctx.transaction(cause(), async |tx| {
            tx.seal_proof(id(movement), sealed).await
        })
        .await
    };
    assert_eq!(seal(1, &proof).await, Ok::<_, DbError>(()));
    assert!(seal(1, &proof).await.is_err(), "a second proof");
    assert!(seal(2, &proof[..28]).await.is_err(), "too short");
    assert!(seal(3, &vec![0; 32_769]).await.is_err(), "too long");

    let mut stranger = database.context("part_one");
    let refused: Result<(), DbError> = stranger
        .transaction(cause(), async |tx| tx.seal_proof(id(4), &proof).await)
        .await;
    assert!(refused.is_err(), "a part without movements");

    let without = ["SELECT kit.seal_proof(uuidv7(), decode(repeat('aa', 40), 'hex'))"];
    let answer = database.psql("part_mover", &without);
    assert!(answer.unwrap_err().contains("WC001"), "without a cause");
    for statement in [
        "SELECT sealed FROM kit.sealed_proofs",
        "INSERT INTO kit.sealed_proofs (movement_id, sealed) VALUES (uuidv7(), 'x')",
        "DELETE FROM kit.sealed_proofs",
    ] {
        let as_module = ["SET ROLE movement_write", statement];
        for answer in [
            database.psql("part_mover", &[statement]),
            database.psql("part_mover", &as_module),
        ] {
            assert!(answer.unwrap_err().contains("42501"), "{statement}");
        }
    }
    let changed = database.psql(
        "postgres",
        &["UPDATE kit.sealed_proofs SET sealed = sealed"],
    );
    assert!(changed.unwrap_err().contains("WC003"), "never changed");
    assert_eq!(
        database.ask(
            "SELECT count(*), bool_and(c.part = 'part_mover') FROM kit.sealed_proofs s \
             JOIN kit.causes c ON c.id = s.cause_id"
        ),
        "1|t"
    );
}

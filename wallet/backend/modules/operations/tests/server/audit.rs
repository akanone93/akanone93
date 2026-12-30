// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The audit log: written with the action, chained, never changed, and read with care.

use kit_contract::shared::queue::QueuePriority;
use kit_contract::{Module, Refusal};
use kit_ids::Instant;
use operations::{
    ListAuditRequest, ListAuditResponse, OpsApi, OpsError, Root, VerifyAuditRequest,
    VerifyAuditResponse, op,
};

use crate::queue::{claim, put, write_as_the_module};
use crate::world::{ME, OTHER, World, staff};

const VIEW: &str = "wallet.ops.audit.view";

pub(crate) async fn list(world: &World, rights: &[&str]) -> ListAuditResponse {
    let request = ListAuditRequest {
        subject_id: None,
        actor_id: None,
        cursor: None,
        from: None,
        until: None,
        role: None,
        action: None,
        party_id: None,
        result: None,
        reason_code: None,
    };
    let admitted = staff::<op::ListAudit>(ME, rights);
    let mut context = world.context();
    world
        .module
        .list_audit(&mut context, &admitted, request)
        .await
        .unwrap()
}

async fn verify(world: &World, to: u64) -> Result<VerifyAuditResponse, Refusal<OpsError>> {
    let admitted = staff::<op::VerifyAudit>(ME, &[VIEW]);
    let request = VerifyAuditRequest {
        from_seq: 1,
        to_seq: to,
    };
    let mut context = world.context();
    world
        .module
        .verify_audit(&mut context, &admitted, request)
        .await
}

fn root(world: &World, seq: u64) -> Root {
    let ask = format!("SELECT encode(hash, 'hex') FROM operations.audit WHERE seq = {seq}");
    let text = world.db.ask(&ask);
    let mut hash = [0_u8; 32];
    for (at, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[at * 2..at * 2 + 2], 16).unwrap();
    }
    let minute = Instant::from_unix_millis(1_800_000_000_000).unwrap();
    Root { seq, minute, hash }
}

/// Three entries: two items put, one claimed.
async fn three(world: &World) {
    assert!(put(world, Module::Risk, "a", QueuePriority::Normal, false).await);
    assert!(put(world, Module::Risk, "b", QueuePriority::Normal, false).await);
    claim(world, ME, "a").await.unwrap();
}

/// What someone with all rights of the database could do.
fn tamper(world: &World, statement: &str) {
    let off = "ALTER TABLE operations.audit DISABLE TRIGGER USER";
    let on = "ALTER TABLE operations.audit ENABLE TRIGGER USER";
    world
        .db
        .psql("postgres", &["BEGIN", off, statement, on, "COMMIT"])
        .unwrap();
}

// Verifies: OPS-070, OPS-073.
#[tokio::test]
async fn an_entry_is_chained_by_the_database_and_never_changed() {
    let world = World::new().await;
    three(&world).await;
    for statement in [
        "UPDATE operations.audit SET actor_id = 'x'",
        "DELETE FROM operations.audit",
        "TRUNCATE operations.audit",
    ] {
        assert!(
            write_as_the_module(&world, statement).is_err(),
            "{statement}"
        );
    }
    // Numbers and hashes that a writer chooses are replaced.
    let forged = "INSERT INTO operations.audit (seq, id, at, actor_kind, actor_id, channel, \
        action, subject_ids, party_id, result, restriction, previous_hash, hash) VALUES (1, \
        'aud_01m8qedc00e008000000000009', now() - interval '1 year', 'staff', 'x', 'x', 'x', \
        '{}', '', 'ok', '', '\\x00', '\\x00')";
    write_as_the_module(&world, forged).unwrap();
    let kept = "SELECT count(*) || ' ' || max(seq) || ' ' || count(*) FILTER (WHERE at < \
                now() - interval '1 day') FROM operations.audit";
    assert_eq!(world.db.ask(kept), "4 4 0");
    let read = "SELECT * FROM operations.audit";
    let other = world.db.psql(
        "postgres",
        &["BEGIN", "SET LOCAL ROLE wallet_part", read, "COMMIT"],
    );
    assert!(other.is_err());
}

// Verifies: OPS-070.
#[tokio::test]
async fn an_action_whose_entry_cannot_be_written_does_not_happen() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    let broken = "CREATE FUNCTION operations.no_entry() RETURNS trigger LANGUAGE plpgsql \
                  AS $$ BEGIN RAISE EXCEPTION 'full'; END $$";
    let trigger = "CREATE TRIGGER a_no_entry BEFORE INSERT ON operations.audit \
                   FOR EACH ROW EXECUTE FUNCTION operations.no_entry()";
    world.db.psql("postgres", &[broken, trigger]).unwrap();
    assert!(claim(&world, ME, "a").await.is_err());
    assert!(!put(&world, Module::Risk, "b", QueuePriority::Normal, false).await);
    let state = "SELECT string_agg(state, ',') FROM operations.item";
    assert_eq!(world.db.ask(state), "new");
}

// Verifies: OPS-072.
// Example: OPS-072/a.
#[tokio::test]
async fn a_changed_removed_or_added_entry_is_found() {
    for statement in [
        "UPDATE operations.audit SET actor_id = 'x' WHERE seq = 2",
        "DELETE FROM operations.audit WHERE seq = 2",
        "UPDATE operations.audit SET seq = 9 WHERE seq = 2",
        "DELETE FROM operations.audit WHERE seq = 3",
    ] {
        let world = World::new().await;
        three(&world).await;
        *world.others.roots.lock().unwrap() = Some(vec![root(&world, 3)]);
        assert!(verify(&world, 3).await.unwrap().intact);
        tamper(&world, statement);
        assert!(!verify(&world, 3).await.unwrap().intact, "{statement}");
    }
}

// Verifies: OPS-071, OPS-072.
#[tokio::test]
async fn a_chain_computed_again_differs_from_the_witnessed_root() {
    let world = World::new().await;
    three(&world).await;
    // Without a root, and without an answer of the watch, nothing is called intact.
    *world.others.roots.lock().unwrap() = Some(Vec::new());
    assert!(verify(&world, 3).await.is_err());
    *world.others.roots.lock().unwrap() = None;
    assert!(verify(&world, 3).await.is_err());
    *world.others.roots.lock().unwrap() = Some(vec![root(&world, 3)]);
    tamper(
        &world,
        "DO $$ DECLARE r operations.audit; h bytea := decode('', 'hex'); BEGIN \
         UPDATE operations.audit SET actor_id = 'x' WHERE seq = 2; \
         FOR r IN SELECT * FROM operations.audit ORDER BY seq LOOP \
         r.previous_hash := h; h := operations.audit_digest(r); \
         UPDATE operations.audit SET previous_hash = r.previous_hash, hash = h \
         WHERE seq = r.seq; END LOOP; END $$",
    );
    let found = verify(&world, 3).await.unwrap();
    assert!(!found.intact);
    assert!(found.first_minute.is_some());
}

// Verifies: OPS-075, OPS-077, OPS-078.
#[tokio::test]
async fn entries_of_a_restricted_case_or_a_customer_do_not_show() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    assert!(put(&world, Module::Risk, "own", QueuePriority::Normal, true).await);
    let ids = "SELECT count(*) FROM operations.audit";
    write_as_the_module(
        &world,
        "INSERT INTO operations.audit (seq, id, at, actor_kind, actor_id, channel, action, \
         subject_ids, party_id, result, restriction, previous_hash, hash) VALUES (1, \
         'aud_01m8qedc00e008000000000009', now(), 'staff', 'x', 'x', 'x', '{}', '', 'ok', \
         'aml', '\\x00', '\\x00')",
    )
    .unwrap();
    assert_eq!(world.db.ask(ids), "3");
    // One entry is restricted and one concerns a customer: neither shows, nor a number.
    let plain = list(&world, &[VIEW]).await;
    assert_eq!(plain.entries.len(), 1);
    assert!(plain.entries.iter().all(|e| e.seq == 0));
    assert!(plain.next_cursor.is_none());
    let holder = list(&world, &[VIEW, "wallet.risk.aml"]).await;
    // The listing before this one is itself an entry.
    assert_eq!(holder.entries.len(), 3);
    assert!(claim(&world, OTHER, "a").await.is_ok());
}

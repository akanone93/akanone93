// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The findings in the registers and on a real database.

use std::time::Duration;

use proofs::{Owner, Restriction, Scope, Text, Word as _};

use crate::refusal::GuardError::{
    self, CapReached, EvidenceInvalid, GuardUnavailable, NotCovered, Stopped,
};
use crate::request::PermitRequest;
use crate::service::{Guard, Signer};
use crate::staff::{RIGHTS, StaffList, When};
use crate::tests::bench::{Cell, Peer, etb, id, noon, party, policy_content, text};
use crate::tests::database::pool;
use crate::tests::staff::{assigned, credential};
use crate::tests::stored::World;
use crate::time::{HOUR, MINUTE, after, before};

// Verifies: GRD-014, GRD-016.
#[test]
fn a_right_that_has_ended_does_not_come_back_from_the_ceremony() {
    let cell = Cell::new();
    let mut list = StaffList {
        credentials: (1..=3).map(credential).collect(),
        assigned: (1..=3).map(|n| assigned(n, RIGHTS)).collect(),
        ..StaffList::default()
    };
    list.credentials[0].by_ceremony = true;
    let when = When {
        now: noon(),
        day_begins: 0,
        origins: &cell.home.origins,
    };
    list.assigned[0].ended = true;
    assert!(!list.has("stf-1", RIGHTS, when));
    // One signature ends the right of another person as well.
    list.assigned[1].ended = true;
    assert!(
        !list.has("stf-1", RIGHTS, when),
        "the ended right acts again"
    );
}

/// A key service that is away.
struct Away(Text);

impl Signer for Away {
    fn key_id(&self) -> &Text {
        &self.0
    }

    fn sign(&self, _: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        core::future::ready(None)
    }

    fn keyed(&self, value: &[u8]) -> impl Future<Output = Option<proofs::Hash>> + Send {
        core::future::ready(Some(crate::tests::stored::keyed(value)))
    }

    fn seal(&self, clear: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        core::future::ready(Some(crate::tests::stored::seal(clear)))
    }

    fn open(&self, sealed: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        core::future::ready(crate::tests::stored::open(sealed))
    }
}

// Verifies: GRD-001, GRD-015.
#[tokio::test]
async fn a_stopped_key_is_not_forgotten_when_the_engine_repeats_without_evidence() {
    let mut world = World::new(1_000_000).await;
    let watch = Peer::second_key("watch", 10);
    let keys = [
        world.cell.watch.key::<proofs::Cover>(),
        watch.key::<proofs::Stop>(),
    ];
    world.cell.home.watch.keys = proofs::Keys::new(keys.into()).unwrap();
    let request = world.request(1, 1);
    // Decided and stored, but the key service is away: nothing is signed yet.
    let away = Away(text("guard-1"));
    let database = pool(world.db.port, &world.db.name);
    let guard = Guard::new(database, world.home(), away, world.at.clone());
    let answer = guard.request_permit(&world.engine(), &request).await;
    assert_eq!(answer.unwrap_err(), GuardUnavailable);
    let order = proofs::Stop {
        n: 1,
        action: proofs::StopAction::Restrict(proofs::Restrict {
            restriction: Restriction::Stop,
            scope: Scope::Key(text(&world.phone.approval.thumbprint().write())),
            level: None,
        }),
        reason: text("signal"),
        until: None,
    };
    let named: proofs::StopId = id("stp", 1);
    let common = watch.common(&named.write(), noon(), after(noon(), MINUTE));
    let statement = watch.sign(&common, &order);
    let guard = world.guard();
    guard.put_stop(&world.watch(), &statement).await.unwrap();
    assert_eq!(world.ask(&request).await, Err(Stopped));
    let bare = PermitRequest {
        evidence: Vec::new(),
        ..request
    };
    assert!(world.ask(&bare).await.is_err(), "a permit was signed");
}

// Verifies: GRD-018, GRD-019, GRD-030, GRD-031.
#[tokio::test]
async fn the_role_of_the_program_changes_no_register_without_the_signatures() {
    let world = World::new(1_000_000).await;
    let role = world.db.as_module().await;
    let mut content = policy_content();
    content.loosen_wait *= 2;
    for cap in &mut content.caps {
        cap.reduced = cap.value.clone();
    }
    let written = content.complete().unwrap();
    let statements = [
        // Every reduced value is lifted, at once and with no signature beside it.
        format!(
            "INSERT INTO guard.policy (version, content, digest, effective_at, loosens) \
             VALUES (2, '{written}', sha256(convert_to('{written}', 'UTF8')), 0, false)"
        ),
        "INSERT INTO guard.stop (n, statement, scope, restriction) \
         VALUES (1, 'x', 'cell', 'lift')"
            .to_owned(),
        "INSERT INTO guard.release (digest, languages) VALUES ('release-two', '{en}')".to_owned(),
        // A watch that was heard in the far future is never silent.
        "UPDATE guard.watch SET at = at + 86400000, received = received + 86400000".to_owned(),
    ];
    let mut accepted = Vec::new();
    for (place, statement) in statements.iter().enumerate() {
        if role.batch_execute(statement).await.is_ok() {
            accepted.push(place);
        }
    }
    assert!(accepted.is_empty(), "accepted: {accepted:?}");
}

/// A copy of the first permit for another movement, with these changes as members of JSON.
fn copy(changes: &str) -> String {
    format!(
        "INSERT INTO guard.permit SELECT (jsonb_populate_record(NULL::guard.permit, \
         to_jsonb(p) || '{{\"id\": \"prm_x\", \"instruction_hash\": \"\\\\x{}\", \
         \"instruction_id\": \"other\", \"request_key\": \"other\", \"statement\": null, \
         \"permit_hash\": null, \"part\": \"other\"{changes}}}')).* FROM guard.permit p \
         WHERE p.n = 1",
        "11".repeat(32)
    )
}

// Verifies: GRD-005, GRD-022.
#[tokio::test]
async fn the_database_takes_no_permit_without_its_consent_and_its_counters() {
    let world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let role = world.db.as_module().await;
    assert!(role.batch_execute(&copy("")).await.is_err());
}

// Verifies: GRD-001.
#[tokio::test]
async fn the_chain_covers_everything_that_a_record_says() {
    let world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let mut role = world.db.as_module().await;
    let mut hashes = Vec::new();
    for changes in [
        "",
        ", \"connector\": \"network-two\", \"op\": \"cancel\", \"evidence\": null",
    ] {
        let attempt = role.transaction().await.unwrap();
        attempt.batch_execute(&copy(changes)).await.unwrap();
        let query = "SELECT hash FROM guard.permit WHERE part = 'other'";
        let hash: Vec<u8> = attempt.query_one(query, &[]).await.unwrap().get(0);
        hashes.push(hash);
        attempt.rollback().await.unwrap();
    }
    assert_ne!(hashes[0], hashes[1], "two records with one hash");
}

// Verifies: GRD-020, GRD-021.
#[tokio::test]
async fn a_cover_cannot_contain_permits_that_were_never_given() {
    let world = World::new(60_000).await;
    let body = proofs::Cover {
        n: 2,
        permits: 1000,
        accounts: vec![proofs::Covered {
            account: id("lac", 1),
            owner: Owner::Party(party(1)),
            currency: etb(),
            available: proofs::Balance::new(60_000).unwrap(),
            last_line: 2,
        }],
    };
    let watch = &world.cell.watch;
    let common = watch.common("cover-2", noon(), after(noon(), MINUTE));
    let statement = watch.sign(&common, &body);
    // Refused or taken: what is proven is 600.00.
    let _ = world.guard().put_cover(&world.watch(), &statement).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let second = world.ask(&world.request(2, 2)).await;
    assert_eq!(second.err(), Some(NotCovered), "1,010.00 left");
}

// Verifies: GRD-001.
// Example: GRD-001/a
#[tokio::test]
async fn a_database_that_does_not_answer_in_time_is_a_refusal() {
    let world = World::new(1_000_000).await;
    let slow = world.db.as_owner_again().await;
    let hold = "BEGIN; SELECT * FROM guard.head FOR UPDATE";
    slow.batch_execute(hold).await.unwrap();
    let request = world.request(1, 1);
    let answer = tokio::time::timeout(Duration::from_secs(8), world.ask(&request)).await;
    assert_eq!(answer, Ok(Err(GuardUnavailable)), "it waits without an end");
}

// Verifies: GRD-011, GRD-025.
#[tokio::test]
async fn a_quiet_period_that_ends_before_the_instruction_is_counted_too() {
    let world = World::new(10_000_000).await;
    let since = before(after(noon(), 5 * MINUTE), 72 * HOUR).as_millis();
    let (person, hour) = (party(1).write(), noon().as_millis());
    world
        .db
        .run(&format!(
            "INSERT INTO guard.quiet VALUES ('{person}', 'pin', {since}, {since}); \
             SELECT guard.note('quiet', '{person}', \
             decode('00000008', 'hex') || int8send({since})); \
             INSERT INTO guard.counter VALUES \
             ('quiet:{person}', 'hour', 'ETB', {hour}, 990000, 1, NULL, NULL, 0)"
        ))
        .await;
    let answer: Result<String, GuardError> = world.ask(&world.request(1, 1)).await;
    assert!(matches!(answer, Err(CapReached { .. })), "{answer:?}");
}

// Verifies: GRD-011.
#[tokio::test]
async fn a_change_of_the_number_is_reported_by_identity_only() {
    let world = World::new(1_000_000).await;
    let parties = world.cell.home.parties_part.clone();
    let guard = world.guard();
    let answer = guard.report_phone_change(&parties, &party(1), noon()).await;
    assert_eq!(answer, Err(EvidenceInvalid));
}

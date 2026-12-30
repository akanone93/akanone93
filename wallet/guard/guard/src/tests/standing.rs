// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Attacks on mandates and registered destinations.

use proofs::{
    Binding, Destination, Effect, Exit, Label, Mandate, MandateId, Payee, ProofClass, Reference,
    Rhythm, Schedule, StaffKind, Word as _,
};

use super::bench::{Phone, TO, asks, id, money, name, noon, party, text};
use super::staff::{CONSOLE, signed};
use super::staff_register::content;
use super::stored::World;
use crate::refusal::GuardError::{self, EvidenceInvalid, Unproven};
use crate::request::{Evidence, PermitRequest};
use crate::service::{DestinationGrant, MandateGrant};
use crate::time::{DAY, HOUR, after};

fn grant(phone: &Phone, n: u64) -> MandateGrant {
    let mandate: MandateId = id("mnd", n);
    let to = Destination::read(TO).unwrap();
    let schedule = Schedule::new(Rhythm::Monthly, None, None).unwrap();
    let facts = Mandate {
        payee: Payee::new(to.clone(), None).unwrap(),
        name: name("Abebe Bikila"),
        most: money(100_000),
        schedule,
    };
    let binding = Binding {
        reference: Reference::Mandate(mandate.clone()),
        until: after(noon(), HOUR),
    };
    MandateGrant {
        id: mandate,
        party: party(1),
        to,
        label: None::<Label>,
        name: facts.name.clone(),
        most: facts.most.clone(),
        schedule,
        confirmation: phone.confirm(&facts, &binding),
    }
}

/// Execution `number` of mandate 1 with the instruction `n`.
fn execution(world: &World, n: u64, number: u32) -> PermitRequest {
    let instruction = world
        .cell
        .instruction_no(n, |body| body.class = ProofClass::Mandate);
    let evidence = Evidence::Mandate {
        id: id("mnd", 1),
        execution: number,
    };
    let mut request = asks(instruction, vec![evidence]);
    request.payee_statement = world.request(n, n).payee_statement;
    request
}

async fn register(world: &World, one: &MandateGrant) -> Result<(), GuardError> {
    let engine = world.engine();
    world.guard().register_mandate(&engine, one).await
}

// Verifies: GRD-012, GRD-005.
#[tokio::test]
async fn a_mandate_pays_once_in_its_period_and_not_after_its_end() {
    let world = World::new(1_000_000).await;
    let one = grant(&world.phone, 1);
    register(&world, &one).await.unwrap();
    register(&world, &one).await.unwrap();
    world.ask(&execution(&world, 1, 1)).await.unwrap();
    let again = world.ask(&execution(&world, 2, 1)).await;
    assert!(again.is_err(), "the same number again");
    let other_number = world.ask(&execution(&world, 3, 2)).await;
    assert!(other_number.is_err(), "the same month again");
    assert_eq!(world.granted().await, 1);
}

// Verifies: GRD-014.
#[tokio::test]
async fn an_ended_mandate_pays_nothing_even_if_the_end_came_first() {
    let world = World::new(1_000_000).await;
    let engine = world.engine();
    let guard = world.guard();
    guard.end_mandate(&engine, &id("mnd", 1)).await.unwrap();
    register(&world, &grant(&world.phone, 1)).await.unwrap();
    let answer = world.ask(&execution(&world, 1, 1)).await;
    assert_eq!(answer.err(), Some(EvidenceInvalid));
}

// Verifies: GRD-012.
#[tokio::test]
async fn a_mandate_without_the_confirmation_of_its_payer_is_refused() {
    let world = World::new(1_000_000).await;
    let good = grant(&world.phone, 1);
    let mut more = good.clone();
    more.most = money(900_000);
    let mut elsewhere = good.clone();
    elsewhere.to = Destination::read("phone:+251911223345").unwrap();
    let mut renamed = good.clone();
    renamed.id = id("mnd", 2);
    let mut company = good.clone();
    company.party = party(50);
    let stranger = grant(&Phone::new(7), 1);
    for one in [more, elsewhere, renamed, company, stranger] {
        assert!(register(&world, &one).await.is_err());
    }
    let answer = world.guard().register_mandate(&world.watch(), &good).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    let none = world.ask(&execution(&world, 1, 1)).await;
    assert_eq!(none.err(), Some(EvidenceInvalid));
}

// Verifies: GRD-012.
#[tokio::test]
async fn a_mandate_that_is_forged_or_altered_in_the_chain_is_never_used() {
    let world = World::new(1_000_000).await;
    let module = world.db.as_module().await;
    let forged = "SELECT guard.note('mandate', 'mnd_x pty_x', convert_to('0000sealed1:', 'UTF8'))";
    module.batch_execute(forged).await.unwrap();
    let answer = world.ask(&world.request(1, 1)).await;
    assert!(matches!(answer, Err(Unproven { .. })), "{answer:?}");

    let world = World::new(1_000_000).await;
    register(&world, &grant(&world.phone, 1)).await.unwrap();
    world
        .db
        .run(
            "SET session_replication_role = replica; \
             UPDATE guard.journal SET proof = proof || decode('00', 'hex') \
             WHERE register = 'mandate'",
        )
        .await;
    let answer = world.ask(&execution(&world, 1, 1)).await;
    assert!(matches!(answer, Err(Unproven { .. })), "{answer:?}");
}

/// An account of the institution, signed by these two.
pub(super) fn account(world: &World, signers: [u8; 2]) -> DestinationGrant {
    let mut grant = DestinationGrant {
        id: text("destination-1"),
        owner: world.cell.home.institution.clone(),
        to: Destination::read(TO).unwrap(),
        exit: Exit::Network,
        cap_day: money(1_000_000),
        signatures: Vec::new(),
    };
    let complete = grant.complete().unwrap();
    let what = (StaffKind::Config, "destination-1");
    let op = "guard.RegisterDestination";
    let signed_content = content(world.now(), what, op, &complete, Effect::Loosens);
    let by = |n| signed(n, &signed_content, CONSOLE);
    grant.signatures = signers.into_iter().map(by).collect();
    grant
}

// Verifies: GRD-012, GRD-013, GRD-014.
// Example: GRD-013/a
#[tokio::test]
async fn a_destination_needs_two_staff_waits_and_ends_at_once() {
    let mut world = World::new(1_000_000).await;
    world.founded().await;
    for n in [3, 4] {
        world.person(n).await;
        world.assign(n, &["wallet.guard.destination"], None).await;
    }
    world.advance(DAY + HOUR);
    let (guard, engine) = (world.guard(), world.engine());
    let staff = world.staff_part();
    let good = account(&world, [3, 4]);
    let mut changed = good.clone();
    changed.to = Destination::read("phone:+251911223345").unwrap();
    for one in [account(&world, [3, 3]), account(&world, [3, 5]), changed] {
        let answer = guard.register_destination(&engine, &one).await;
        assert_eq!(answer, Err(EvidenceInvalid));
    }
    assert!(guard.destination_at(TO, Exit::Network).await.is_none());
    guard.register_destination(&staff, &good).await.unwrap();
    let held = guard.destination_at(TO, Exit::Network).await.unwrap();
    assert_eq!(held.usable_from, after(world.now(), DAY));
    assert!(guard.destination_at(TO, Exit::Bank).await.is_none());
    // The same ID never names another account.
    let mut other = good.clone();
    other.to = Destination::read("phone:+251911223345").unwrap();
    let answer = guard.register_destination(&engine, &other).await;
    assert_eq!(answer, Err(EvidenceInvalid));
    guard.end_destination(&engine, &good.id).await.unwrap();
    assert!(guard.destination_at(TO, Exit::Network).await.is_none());
    guard.register_destination(&staff, &good).await.unwrap();
    assert!(guard.destination_at(TO, Exit::Network).await.is_none());
}

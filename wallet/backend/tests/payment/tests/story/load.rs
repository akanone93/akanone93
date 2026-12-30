// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! 200 payments side by side among 10 customers.

use std::future::poll_fn;
use std::pin::Pin;
use std::task::Poll;

use movement::{Movement, MovementState};

use crate::customer::{Customer, Ready, code_of};
use crate::faults::FUNDS;
use crate::world::World;

const PEOPLE: usize = 10;
const EACH: usize = 20;
/// The first customer sends larger amounts and reaches this daily limit on the way.
const DAILY: i64 = 30_000;
const LARGE: i64 = 2_000;

/// Runs all of these side by side in this task and gives their answers in their order.
pub(crate) async fn all<F: Future>(futures: Vec<F>) -> Vec<F::Output> {
    let mut pending: Vec<Option<Pin<Box<F>>>> =
        futures.into_iter().map(|one| Some(Box::pin(one))).collect();
    let mut answers: Vec<Option<F::Output>> = pending.iter().map(|_| None).collect();
    poll_fn(|context| {
        for (future, answer) in pending.iter_mut().zip(&mut answers) {
            if let Some(running) = future
                && let Poll::Ready(found) = running.as_mut().poll(context)
            {
                *answer = Some(found);
                *future = None;
            }
        }
        if pending.iter().all(Option::is_none) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    answers.into_iter().flatten().collect()
}

/// The quotes and approvals of one payer, one after the other as one person makes them.
async fn lane(world: &World, people: &[Customer], from: usize) -> Vec<(usize, Ready)> {
    let mut made = Vec::new();
    for turn in 0..EACH {
        let to = (from + 1 + turn % (PEOPLE - 1)) % PEOPLE;
        let units = if from == 0 {
            LARGE
        } else {
            100 + i64::try_from(turn * 37 % 400).unwrap()
        };
        let payer = &people[from];
        let quote = payer.quote(world, &people[to].number, units).await.unwrap();
        made.push((from, payer.approve(world, &quote, payer.pin).await.unwrap()));
    }
    made
}

// Verifies: MOV-011, MOV-013, MOV-015, LED-001 (F).
#[tokio::test(flavor = "multi_thread")]
async fn two_hundred_payments_side_by_side_make_and_lose_nothing() {
    let world = World::new(DAILY).await;
    let joining = [
        ("Alpha", "739214"),
        ("Beta", "582937"),
        ("Gamma", "418265"),
        ("Delta", "905173"),
        ("Epsilon", "264809"),
        ("Zeta", "731562"),
        ("Eta", "148096"),
        ("Theta", "623485"),
        ("Iota", "857210"),
        ("Kappa", "392764"),
    ];
    let mut people = Vec::new();
    for (given, pin) in joining {
        let customer = Customer::join(&world, given, pin).await;
        customer.fund(&world, FUNDS).await;
        people.push(customer);
    }
    let funding = world.count("ledger.journal");
    let lanes = (0..PEOPLE).map(|from| lane(&world, &people, from));
    let prepared: Vec<(usize, Ready)> = all(lanes.collect()).await.concat();
    assert_eq!(prepared.len(), PEOPLE * EACH);
    let asked = prepared
        .iter()
        .map(|(from, ready)| people[*from].submit(&world, ready));
    let answers = all(asked.collect()).await;
    // What could not be told is asked again, as the app does, with the same key.
    let mut settled: Vec<Movement> = Vec::new();
    let mut again = 0;
    for ((from, ready), answer) in prepared.iter().zip(answers) {
        let movement = match answer {
            Ok(movement) if movement.state != MovementState::Received => movement,
            _ => {
                again += 1;
                let answer = people[*from].submit(&world, ready).await;
                answer.map_err(code_of).unwrap()
            }
        };
        settled.push(movement);
    }
    println!("{again} of 200 were asked again");
    let count = |state| settled.iter().filter(|one| one.state == state).count();
    let fit = usize::try_from(DAILY / LARGE).unwrap();
    assert_eq!(count(MovementState::Refused), EACH - fit);
    assert_eq!(
        count(MovementState::Completed),
        PEOPLE * EACH - (EACH - fit)
    );
    let booked = i64::try_from(count(MovementState::Completed)).unwrap();
    assert_eq!(world.count("ledger.journal"), funding + booked);
    assert_eq!(world.count("movement.movement"), 200);
    let customers: Vec<_> = people.iter().map(|one| (one, FUNDS)).collect();
    world.assert_consistent(&customers).await;
    // Sent all again: the same movements, and nothing moves.
    let repeated = prepared
        .iter()
        .map(|(from, ready)| people[*from].submit(&world, ready));
    for (first, second) in settled.iter().zip(all(repeated.collect()).await) {
        let second = second.map_err(code_of).unwrap();
        assert_eq!(second.movement_id, first.movement_id);
    }
    assert_eq!(world.count("ledger.journal"), funding + booked);
    world.assert_consistent(&customers).await;
}

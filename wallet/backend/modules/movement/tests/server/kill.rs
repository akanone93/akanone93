// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program is killed at moments nobody has chosen, while payments run side by side. The
//! program is this test binary, started again as a child that pays with the real engine.
#![expect(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::print_stdout,
    reason = "the test starts and kills its own program and says what it did"
)]

use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;

use kit_ids::{DeviceId, Instant, LedgerAccountId, PartyId, SessionId, WalletId};

use crate::store::{Store, docker};
use crate::world::{Person, World, key};

const PEOPLE: usize = 4;
const FUNDS: i64 = 60_000;
/// Low enough that the limit refuses payments while others run beside them.
const DAILY: i64 = 30_000;
const ROUNDS: u32 = 12;
const LARGE: i64 = 7_000;
const ORDERS: &str = "MOVEMENT_KILL_CHILD";

/// The number that the world gave the wallet of the `n`th person.
fn nth_of(n: usize) -> u32 {
    u32::try_from(n).unwrap() + 1
}

/// One payer and receiver after another, amounts that differ, until the process is killed.
async fn lane(world: &World, people: &[Person], lane: usize) {
    for turn in 0..usize::MAX {
        let from = (lane + turn) % PEOPLE;
        let to = (from + 1 + turn % (PEOPLE - 1)) % PEOPLE;
        // The first payer soon reaches the limit, with several lanes asking at once.
        let units = if from == 0 {
            LARGE
        } else {
            100 + i64::try_from(turn * 37 % 400).unwrap()
        };
        // Refusals for limits and funds are part of the load.
        let Ok(quote) = world.quote(&people[from], people[to].wallet, units).await else {
            continue;
        };
        let _ = world
            .submit(&people[from], &quote, key(world.next()), true)
            .await;
    }
}

/// The child: does nothing unless the parent gave it orders.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "started by the test that kills it"]
async fn child() {
    let Ok(orders) = std::env::var(ORDERS) else {
        return;
    };
    let words: Vec<&str> = orders.split(' ').collect();
    let store = Store::Shared {
        container: words[0].to_owned(),
        name: words[1].to_owned(),
        port: words[2].parse().unwrap(),
    };
    let round: u32 = words[3].parse().unwrap();
    let (mut world, _) = World::over(store, u64::from(1_000 + round));
    let account = |word: &str| LedgerAccountId::parse(word).unwrap();
    world.ruled(DAILY, [account(words[4]), account(words[5])]);
    world.keys.store(round * 100_000, Ordering::SeqCst);
    let start = Instant::parse("2026-03-10T09:00:00.000Z").unwrap();
    let later = start.unix_millis() + i64::from(round) * 60_000;
    world.clock.set(Instant::from_unix_millis(later).unwrap());
    let people: Vec<Person> = words[6..]
        .iter()
        .enumerate()
        .map(|(n, word)| {
            let (party, wallet) = word.split_once(',').unwrap();
            let person = Person {
                party: PartyId::parse(party).unwrap(),
                session: SessionId::new(&*world.clock, &*world.random),
                device: DeviceId::new(&*world.clock, &*world.random),
                wallet: WalletId::parse(wallet).unwrap(),
            };
            world.record(person.party, person.wallet, nth_of(n));
            person
        })
        .collect();
    tokio::join!(
        lane(&world, &people, 0),
        lane(&world, &people, 1),
        lane(&world, &people, 2),
        lane(&world, &people, 3),
    );
}

fn number(world: &World, question: &str) -> i64 {
    world.db.ask(question).trim().parse().unwrap()
}

/// What the movements say each wallet must hold, and what each payer may have sent.
fn balances_and_limits(world: &World, people: &[Person]) -> Vec<(i64, i64)> {
    people
        .iter()
        .map(|person| {
            let sum = |column: &str, side: &str| {
                let question = format!(
                    "SELECT coalesce(sum({column}), 0) FROM movement.movement \
                     WHERE state = 'completed' AND {side} = '{}'",
                    person.party
                );
                number(world, &question)
            };
            assert!(
                sum("amount", "party") <= DAILY,
                "above the limit of the day"
            );
            let left = FUNDS - sum("total", "party") + sum("received", "destination_party");
            (left, sum("amount", "party"))
        })
        .collect()
}

/// Kills the child once it has stored `more` movements.
fn killed_after(world: &World, orders: &str, more: i64) {
    let stored = "SELECT count(*) FROM movement.movement";
    let wanted = number(world, stored) + more;
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "kill::child", "--ignored", "--nocapture"])
        .env(ORDERS, orders)
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    while number(world, stored) < wanted {
        assert!(child.try_wait().unwrap().is_none(), "the child ended");
    }
    child.kill().unwrap();
    child.wait().unwrap();
    // A transaction that the child had sent may still be running.
    let busy = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                AND pid <> pg_backend_pid() AND state <> 'idle'";
    while number(world, busy) != 0 {}
}

// Verifies: MOV-012, MOV-015, MOV-060, MOV-061, MOV-062. Example: MOV-015/a.
#[tokio::test(flavor = "multi_thread")]
async fn killed_under_load_every_movement_happens_once_or_not_at_all() {
    let mut world = World::new().await;
    world.ruled(DAILY, world.accounts);
    let mut people = Vec::new();
    for n in 0..PEOPLE {
        let party = PartyId::new(&*world.clock, &*world.random);
        world.keys.store(nth_of(n), Ordering::SeqCst);
        let wallet = world.wallet(party, wallets::WalletPurpose::Main).await;
        people.push(Person {
            party,
            session: SessionId::new(&*world.clock, &*world.random),
            device: DeviceId::new(&*world.clock, &*world.random),
            wallet,
        });
    }
    world.keys.store(100, Ordering::SeqCst);
    for person in &people {
        world.fund(person.wallet, FUNDS).await;
    }
    let base = std::env::var("WALLET_DB_CONTAINER").unwrap_or_else(|_| "wallet-testdb".to_owned());
    let container = format!("{base}-{}", std::process::id());
    let published = docker(&["port", &container, "5432/tcp"]);
    let port = published
        .lines()
        .next()
        .unwrap()
        .rsplit(':')
        .next()
        .unwrap();
    let name = world.db.ask("SELECT current_database()");
    let wallets: Vec<String> = people
        .iter()
        .map(|p| format!("{},{}", p.party, p.wallet))
        .collect();
    let mut recovered = 0;
    for round in 1..=ROUNDS {
        let orders = format!(
            "{container} {} {port} {round} {} {} {}",
            name.trim(),
            world.accounts[0],
            world.accounts[1],
            wallets.join(" ")
        );
        killed_after(&world, &orders, i64::from(1 + round * 7 % 11));
        let context = &mut world.context();
        recovered += world.engine.resume(context, i64::MAX / 2, 2).await.unwrap();
        let open = "SELECT count(*) FROM movement.movement WHERE state NOT IN \
                    ('completed', 'refused')";
        assert_eq!(number(&world, open), 0, "round {round}");
        world.consistent();
        for (person, (left, _)) in people.iter().zip(balances_and_limits(&world, &people)) {
            assert_eq!(world.available(person.wallet).await, left, "round {round}");
        }
    }
    let first = balances_and_limits(&world, &people)[0].1;
    assert_eq!(first, DAILY / LARGE * LARGE, "the limit was not reached");
    println!("{recovered} movements were taken up after a kill");
}

// Verifies: MOV-060, MOV-061.
#[tokio::test(flavor = "multi_thread")]
async fn the_job_goes_on_with_what_a_stopped_request_left() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_000).await, world.person(0).await);
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    world.engine.stop_at(1);
    let stopped = world.submit(&alice, &quote, key(1), true).await;
    world.engine.stop_at(0);
    assert!(matches!(stopped, Err(movement::Fault::Stopped)));
    assert_eq!(world.available(bob.wallet).await, 0);
    // Old enough for the job.
    let later = Instant::parse("2026-03-10T09:00:06.000Z").unwrap();
    world.clock.set(later);
    let mut tasks = kit_jobs::Tasks::new();
    let database = world.database.clone();
    tasks.start(world.engine.clone().recover(
        tasks.stopping(),
        move || kit_testdb::context(&database, "movement"),
        |fault| panic!("{fault}"),
    ));
    let open = "SELECT count(*) FROM movement.movement WHERE state <> 'completed'";
    while number(&world, open) != 0 {}
    tasks.end(core::time::Duration::from_secs(5)).await;
    assert_eq!(world.available(bob.wallet).await, 1_000);
    world.consistent();
}

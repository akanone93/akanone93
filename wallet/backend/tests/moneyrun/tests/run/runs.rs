// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The runs: a seed makes the steps; a failed run prints its seed and shortens itself.

use std::sync::Arc;
use std::time::Instant as Timer;

use moneymodel::{Model, Op, Record, Setup, find_order};

use crate::check::{self, Double};
use crate::exec::{Exec, drive};
use crate::generate::{PERSONS, SECOND, Step, steps};
use crate::world::{OFFSET_MS, START, World};

const FUNDS: i64 = 100_000;
const DAILY: i64 = 200_000;

#[derive(Clone, Copy)]
pub(crate) struct Config {
    pub(crate) seed: u64,
    pub(crate) steps: usize,
    pub(crate) actors: usize,
    /// Every payment leaves the first wallet.
    pub(crate) one: bool,
}

pub(crate) struct Ran {
    pub(crate) exec: Arc<Exec>,
    pub(crate) model: Option<Model>,
    pub(crate) faults: Vec<String>,
    pub(crate) records: Vec<Record>,
}

fn setup(world: &World) -> Model {
    let mut model = Model::new(Setup {
        owners: world.purse.iter().map(|(_, owner)| *owner).collect(),
        persons: world.persons.len(),
        start_ms: kit_ids::Instant::parse(START).unwrap().unix_millis(),
        offset_ms: OFFSET_MS,
        quote_ms: 120_000,
        window_ms: 600_000,
        fee: 500,
        daily: DAILY,
    });
    for wallet in 0..world.purse.len() {
        let op = Op::Fund {
            wallet,
            units: FUNDS,
        };
        model.take(&op, &moneymodel::Answer::Done).unwrap();
    }
    model
}

pub(crate) async fn run_steps(seed: u64, list: &[Step], actors: usize) -> Ran {
    let world = World::new(seed, PERSONS, SECOND, DAILY).await;
    for wallet in 0..world.purse.len() {
        world.fund(wallet, FUNDS).await.unwrap();
    }
    for owner in 0..PERSONS {
        let guardian = world.persons[(owner + 1) % PERSONS].party;
        let owner = world.persons[owner].party;
        world
            .outside
            .guardians
            .lock()
            .unwrap()
            .insert((owner, guardian));
    }
    let start = setup(&world);
    let exec = Arc::new(Exec::new(world));
    drive(exec.clone(), Arc::new(list.to_vec()), actors).await;
    let records = exec.records.lock().unwrap().clone();
    let limit = 200_000 + records.len() * 20;
    let (model, mut faults) = match find_order(&start, &records, limit) {
        Ok(model) => (Some(model), Vec::new()),
        Err(none) => (
            None,
            vec![format!(
                "VER-043 no order (search limit: {}), {} ordered, at {:?}, model allows {:?}",
                none.limit, none.ordered, none.at, none.allowed
            )],
        ),
    };
    match &model {
        Some(model) => faults.extend(check::all(&exec.world, model).await),
        None => faults.extend(check::invariants(&exec.world, Double::Honest)),
    }
    Ran {
        exec,
        model,
        faults,
        records,
    }
}

/// Removes parts of the sequence as long as it still fails, at most `tries` times.
async fn shorten(seed: u64, mut list: Vec<Step>, actors: usize, mut tries: u32) -> Vec<Step> {
    let mut size = list.len() / 2;
    while size > 0 && tries > 0 {
        let mut at = 0;
        while at < list.len() && tries > 0 {
            let mut shorter = list.clone();
            shorter.drain(at..(at + size).min(list.len()));
            tries -= 1;
            if run_steps(seed, &shorter, actors).await.faults.is_empty() {
                at += size;
            } else {
                list = shorter;
            }
        }
        size /= 2;
    }
    list
}

pub(crate) async fn run(config: Config) -> Ran {
    let list = steps(config.seed, config.steps, config.one);
    let ran = run_steps(config.seed, &list, config.actors).await;
    if !ran.faults.is_empty() {
        let short = shorten(config.seed, list, config.actors, 150).await;
        panic!(
            "seed {} with {} steps and {} actors failed: {:#?}\nshortest sequence ({} steps): {short:#?}",
            config.seed,
            config.steps,
            config.actors,
            ran.faults,
            short.len()
        );
    }
    ran
}

fn number(name: &str, otherwise: u64) -> u64 {
    std::env::var(name).map_or(otherwise, |text| text.parse().unwrap())
}

/// How often each kind of answer came, so that a run that does nothing is seen.
fn tally(records: &[Record]) -> std::collections::BTreeMap<String, usize> {
    let mut all = std::collections::BTreeMap::new();
    for record in records {
        let step = format!("{:?}", record.op);
        let step = step.split([' ', '{']).next().unwrap();
        let answer = match &record.answer {
            moneymodel::Answer::Quoted { .. } => "quoted".to_owned(),
            moneymodel::Answer::Moved { state, reason, .. } => format!("{state} {reason:?}"),
            other => format!("{other:?}"),
        };
        *all.entry(format!("{step} {answer}")).or_insert(0) += 1;
    }
    all
}

/// Three fixed seeds, 300 steps, 8 actors. `MONEYRUN_SEED`, `MONEYRUN_STEPS`,
/// `MONEYRUN_ACTORS` and `MONEYRUN_ONE_WALLET` make one long run instead.
// Verifies: VER-042, VER-043.
#[tokio::test(flavor = "multi_thread")]
async fn random_runs_agree_with_the_model() {
    let long = std::env::var_os("MONEYRUN_STEPS").is_some();
    let seeds = if long {
        vec![number("MONEYRUN_SEED", 1)]
    } else {
        vec![1, 2, 3]
    };
    for seed in seeds {
        let began = Timer::now();
        let config = Config {
            seed,
            steps: number("MONEYRUN_STEPS", 300) as usize,
            actors: number("MONEYRUN_ACTORS", 8) as usize,
            one: std::env::var_os("MONEYRUN_ONE_WALLET").is_some(),
        };
        let ran = run(config).await;
        #[expect(clippy::print_stdout, reason = "the time of a long run is noted")]
        if long {
            println!(
                "seed {seed}: {} answers in {:?}: {:#?}",
                ran.records.len(),
                began.elapsed(),
                tally(&ran.records)
            );
        }
    }
}

// Verifies: VER-042.
#[tokio::test(flavor = "multi_thread")]
async fn each_planted_fault_of_the_ledger_is_found() {
    let config = Config {
        seed: 4,
        steps: 120,
        actors: 4,
        one: false,
    };
    let ran = run(config).await;
    for (double, rule) in [
        (Double::LostFee, "N-09"),
        (Double::BookedTwice, "N-07"),
        (Double::HoldNotFreed, "N-03"),
        (Double::UnderFloor, "N-02"),
        (Double::RefundAbovePayment, "N-08"),
    ] {
        let found = check::invariants(&ran.exec.world, double);
        assert!(
            found.iter().any(|v| v.starts_with(rule)),
            "{double:?} not found: {found:?}"
        );
    }
}

/// What the run stored, without what the clock of the database and the database itself give.
fn stored(world: &World) -> Vec<String> {
    let of = |table: &str, without: &str, order: &str| {
        world.db.ask(&format!(
            "SELECT coalesce(string_agg((to_jsonb(t) - '{{{without}}}'::text[])::text, E'\\n' \
             ORDER BY {order}), '') FROM {table} t"
        ))
    };
    vec![
        of("ledger.journal", "cause_id,posted_at", "t.source_key, t.id"),
        of(
            "ledger.line",
            "cause_id,posted_at",
            "t.journal_id, t.line_no",
        ),
        of("movement.movement", "cause_id", "t.created_ms, t.id"),
        of("movement.transition", "cause_id", "t.movement_id, t.seq"),
        of(
            "movement.kit_outbox",
            "cause_id,id,at,trace",
            "t.subject, t.sequence",
        ),
    ]
}

// Verifies: ARC-092.
#[tokio::test(flavor = "multi_thread")]
async fn a_recorded_day_played_twice_gives_the_same_bytes() {
    // One actor: the recorded order of the inputs is then the whole input.
    let day = steps(9, 250, false);
    let first = run_steps(9, &day, 1).await;
    let second = run_steps(9, &day, 1).await;
    assert!(first.faults.is_empty(), "{:?}", first.faults);
    let (a, b) = (stored(&first.exec.world), stored(&second.exec.world));
    for (one, other) in a.iter().zip(&b) {
        assert!(!one.is_empty());
        let differ = one.lines().zip(other.lines()).find(|(x, y)| x != y);
        assert_eq!(differ, None);
        assert_eq!(one.len(), other.len());
    }
}

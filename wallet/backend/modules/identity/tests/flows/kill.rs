// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every sample of an operation that changes something, stopped at each step boundary in turn
//! and then sent again with the same key: an answer, one effect, nothing half done. And two
//! programs that claim the same job.

use core::future::{Future, ready};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use identity::OPERATIONS;
use kit_contract::suite::Bench;
use kit_contract::{Body, Call, Door, Halted, Operation, Value};
use kit_flow::{Boundaries, Boundary, Watch};
use kit_jobs::Ran;

use crate::interface::Real;
use crate::newphone::{count, finish, joining, remove, with_pin};
use crate::phone::trusted;
use crate::stage;
use crate::world::World;

/// A program that is killed at the step with this number, the first one being 0.
pub(crate) struct Nth {
    pub(crate) at: usize,
    pub(crate) seen: AtomicUsize,
}

impl Watch for Nth {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        let seen = self.seen.fetch_add(1, Ordering::SeqCst);
        assert!(
            seen != self.at,
            "killed at {} {}",
            boundary.flow,
            boundary.step
        );
    }
}

/// What the suite would send for a sample.
#[derive(Clone)]
struct Sent {
    given: String,
    operation: String,
    call: Call,
    request: Value,
}

/// Notes what the suite sends, and does nothing.
#[derive(Default)]
struct Recorder(Arc<Mutex<Vec<Sent>>>);

struct Noting {
    given: String,
    sent: Arc<Mutex<Vec<Sent>>>,
}

impl Door for Noting {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let request = request.into_value();
        self.sent.lock().unwrap().push(Sent {
            given: self.given.clone(),
            operation: operation.to_owned(),
            call: call.clone(),
            request: request.clone(),
        });
        Ok(Body::new(request))
    }
}

impl Bench for Recorder {
    type Door = Noting;

    fn stage(&self, given: &str) -> impl Future<Output = Noting> + Send {
        ready(Noting {
            given: given.to_owned(),
            sent: self.0.clone(),
        })
    }

    fn effects(&self, _: &Noting) -> impl Future<Output = usize> + Send {
        ready(0)
    }
}

/// The calls of the samples that have an answer and change something.
async fn samples() -> Vec<Sent> {
    let cases: Value = serde_json::from_str(include_str!("../../cases.json")).unwrap();
    let recorder = Recorder::default();
    drop(Box::pin(identity::suite::run(&recorder)).await);
    // The suite sends each sample once, in their order, before its further checks.
    let sent = recorder.0.lock().unwrap();
    let cases = cases.as_array().unwrap();
    cases
        .iter()
        .zip(sent.iter())
        .filter(|(case, sent)| {
            assert_eq!(case["operation"].as_str(), Some(sent.operation.as_str()));
            let operation = Operation::find(OPERATIONS, &sent.operation).unwrap();
            case.get("answer").is_some() && operation.changes()
        })
        .map(|(_, sent)| sent.clone())
        .collect()
}

/// Rows that are there beyond those of the situation, and the states of what has one.
fn standing(world: &World) -> String {
    world.db.ask(
        "SELECT concat_ws(' | ',
           (SELECT string_agg(relation || ':' || n, ',' ORDER BY relation) FROM
              (SELECT relation, sum(added - removed) AS n FROM kit.changes
                 WHERE relation NOT IN ('identity.request', 'identity.attempt', 'identity.signal')
                 GROUP BY relation) AS rows WHERE n <> 0),
           (SELECT string_agg(concat_ws(':', state, end_reason, way), ','
              ORDER BY concat_ws(':', state, end_reason, way)) FROM identity.session),
           (SELECT string_agg(state, ',' ORDER BY state) FROM identity.device),
           (SELECT string_agg(state, ',' ORDER BY state) FROM identity.access),
           (SELECT string_agg(state, ',' ORDER BY state) FROM identity.approval_state))",
    )
}

struct Run {
    steps: usize,
    killed: bool,
    again: Result<(), String>,
    standing: String,
}

fn send(real: &Arc<Real>, sent: &Sent) -> tokio::task::JoinHandle<Result<(), String>> {
    let (real, sent) = (real.clone(), sent.clone());
    tokio::spawn(async move {
        let request = Body::new(sent.request);
        let answer = real.call(&sent.call, &sent.operation, request).await;
        answer.map(drop).map_err(|halt| format!("{halt:?}"))
    })
}

/// The sample with a program that is killed at step `at`; then the same request again.
async fn run(sent: &Sent, at: usize) -> Run {
    let shape = stage::shape(&sent.operation, &sent.request);
    let mut staged = stage::situation(&sent.given, &shape).await;
    let watch = Arc::new(Nth {
        at,
        seen: AtomicUsize::new(0),
    });
    staged
        .world
        .sign_in
        .watched_by(Boundaries::watched(watch.clone()));
    let staged = Arc::new(staged);
    let real = Arc::new(Real::prepared(&sent.given, &shape, staged.clone()));
    let first = send(&real, sent).await;
    let steps = watch.seen.load(Ordering::SeqCst);
    let killed = first.is_err();
    let again = if let Ok(answer) = first {
        answer
    } else {
        // The claim of the killed program runs out after 30 s of the database.
        stage::behind(
            &staged.world,
            "request",
            "UPDATE identity.request SET claimed_at = claimed_at - interval '31 seconds'",
        );
        send(&real, sent).await.unwrap()
    };
    Run {
        steps,
        killed,
        again,
        standing: standing(&staged.world),
    }
}

/// The rows of the situation before anything was sent.
async fn untouched(sent: &Sent) -> String {
    let shape = stage::shape(&sent.operation, &sent.request);
    standing(&stage::situation(&sent.given, &shape).await.world)
}

/// Whether a stopped and repeated run left what it may leave.
async fn right(sent: &Sent, clean: &Run, stopped: &Run) -> bool {
    if stopped.standing == clean.standing {
        return true;
    }
    if stopped.again.is_ok() {
        return false;
    }
    match sent.operation.as_str() {
        // These never run late (the database refuses it): staff decide anew, so nothing at all
        // is right too.
        "UnblockAccess" | "SetConfirmer" => stopped.standing == untouched(sent).await,
        // The counter counts tokens handed out, and the refused repeat hands out none.
        "SwitchRole" | "StartUssdSession" => {
            stopped.standing == clean.standing.replace("identity.token_rate:1,", "")
        }
        _ => false,
    }
}

async fn every_step(sent: Sent) -> Vec<String> {
    let name = format!("{} ({})", sent.operation, sent.given);
    let clean = run(&sent, usize::MAX).await;
    let mut found = Vec::new();
    if let Err(answer) = &clean.again {
        return vec![format!("{name}: without a stop: {answer}")];
    }
    for at in 0..clean.steps {
        let stopped = run(&sent, at).await;
        if !stopped.killed {
            found.push(format!("{name}: step {at} was not reached again"));
        }
        // Where the answer holds a secret, a repeat is refused; the effect is there all the same.
        if !right(&sent, &clean, &stopped).await {
            let answer = if stopped.again.is_ok() {
                "an answer"
            } else {
                "a refusal"
            };
            found.push(format!("{name}: step {at}: {answer}, another effect"));
        }
    }
    found
}

/// Samples that have no answer in this harness, so that no stop of theirs is tried here; a new
/// one fails the test. What the first five ask for is not built, or stays refused (`suite.txt`).
/// The others need a second proof or another caller than a sample can name: their flows are
/// stopped in `kill_more.rs`.
const UNRUN: [&str; 10] = [
    "AddProof (a sign-in on a new phone waits for its proofs)",
    "EndSession (a user of the company is signed in at a browser)",
    "GetChallenge ()",
    "GetEvidence (the movement has not left yet)",
    "PrepareApproval (the session is in a browser)",
    "AnswerApproval (a new phone asks this one and only the session is given)",
    "ChangePhone (a code was sent to the new number)",
    "CompleteRecovery (a recovery of a forgotten PIN is ready)",
    "RedeemPayerCode (the person has an active payer code)",
    "VerifyApproval (the content of a change is prepared)",
];

// Verifies: VER-050.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_and_the_same_request_again_give_one_effect() {
    let waiting = Arc::new(Mutex::new(samples().await));
    let mut workers = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let waiting = waiting.clone();
        let runtime = tokio::runtime::Handle::current();
        // A situation cannot move between threads while it is made.
        workers.spawn_blocking(move || {
            let mut found = Vec::new();
            loop {
                let next = waiting.lock().unwrap().pop();
                let Some(next) = next else { break found };
                found.extend(runtime.block_on(every_step(next)));
            }
        });
    }
    let mut found: Vec<String> = workers.join_all().await.concat();
    found.sort();
    let (unrun, found): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|line| line.contains(": without a stop: "));
    assert!(
        found.is_empty(),
        "a stop with another effect than none: {found:#?}"
    );
    let unrun: Vec<_> = unrun
        .iter()
        .filter_map(|line| line.split_once(": without a stop: "))
        .map(|(name, _)| name)
        .collect();
    let mut expected = UNRUN;
    expected.sort_unstable();
    assert_eq!(unrun, expected, "a sample that no stop has tried");
}

// Verifies: IDN-042.
#[tokio::test(flavor = "multi_thread")]
async fn two_programs_that_claim_one_job_end_the_keys_once() {
    let world = World::new().await;
    trusted(&world);
    let joining = joining(&world).await;
    let world = with_pin(world, &joining);
    finish(&world, &joining, None).await.unwrap();
    remove(&world, joining.registered.device_id).await;
    *world.answers.guard_ends.lock().unwrap() = Some(true);
    let (first, second) = tokio::join!(
        world.sign_in.run_job(&world.database),
        world.sign_in.run_job(&world.database),
    );
    let ran = [first.unwrap(), second.unwrap()];
    let done = ran.iter().filter(|ran| **ran == Some(Ran::Done)).count();
    assert_eq!(done, 1, "{ran:?}");
    assert_eq!(world.answers.ended_keys.lock().unwrap().len(), 1);
    assert_eq!(count(&world, "kit_jobs WHERE state = 'open'"), "0");
}

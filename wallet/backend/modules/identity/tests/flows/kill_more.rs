// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Flows that the samples do not reach, stopped at each step boundary in turn and then asked
//! again: the bank's own sign-in, the approval on USSD, the jobs of a recovery and the changes
//! whose samples need more than a sample can say.

use core::future::Future;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use kit_flow::Boundaries;
use kit_jobs::Ran;
use proofs::{PinChannel, PinPurpose};

use crate::approvals;
use crate::external;
use crate::kill::Nth;
use crate::newphone::{add_proof, count, face};
use crate::payer;
use crate::phone::trusted;
use crate::recovery::{events, look};
use crate::recovery_done;
use crate::recovery_pin::{Recovering, recovering};
use crate::recovery_wait::{confirmed, end_wait_time, lost_phone};
use crate::roles;
use crate::sessions::sign_in;
use crate::stage;
use crate::ussd;
use crate::world::World;
use identity::{IdentityRecoveryState as State, Settings};

/// Kills the program at the step with this number, counted from now.
fn watch<P>(world: &mut World<P>, at: usize) {
    let nth = Nth {
        at,
        seen: AtomicUsize::new(0),
    };
    world.sign_in.watched_by(Boundaries::watched(Arc::new(nth)));
}

/// The answer, or nothing where the program was killed. A thread of its own holds the run, so
/// that its borrows stay on it.
async fn stopped<T, F>(run: impl FnOnce() -> F + Send + 'static) -> Option<T>
where
    T: Send + 'static,
    F: Future<Output = T>,
{
    let runtime = tokio::runtime::Handle::current();
    let done = tokio::task::spawn_blocking(move || runtime.block_on(run()));
    done.await.ok()
}

// Verifies: VER-050, IDN-035.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_bank_sign_in_gives_one_session_or_none() {
    for at in 0.. {
        let (mut world, bank) = external::world(true).await;
        let begun = external::begin(&world).await;
        let claims = external::claims(&world, &begun.nonce, ("", ""));
        let token = bank.sign(external::HEADER, &claims);
        bank.signed_in("code-1", &external::challenge(), token);
        watch(&mut world, at);
        let world = Arc::new(world);
        let (session, state) = (begun.session, begun.state.clone());
        let hand = move |world: Arc<World>, state: String| async move {
            let answer = ("code-1", state.as_str(), external::VERIFIER);
            external::hand_in(&world, session, answer).await.is_ok()
        };
        let first = stopped({
            let (world, state) = (world.clone(), state.clone());
            move || hand(world, state)
        })
        .await;
        let given = match first {
            Some(given) => given,
            None => hand(world.clone(), state).await,
        };
        // The bank gives its token once: a repeat that has lost it signs nobody in.
        let finish = {
            let (world, browser) = (world.clone(), Arc::new(begun.browser));
            move || {
                let (world, browser) = (world.clone(), browser.clone());
                move || async move { external::done(&world, session, &browser).await.map(drop) }
            }
        };
        let finished = stopped(finish()).await;
        let whole = first.is_some() && finished.is_some();
        let done = match finished {
            Some(done) => done,
            None => finish()().await,
        };
        let active = count(&world, "session WHERE state = 'active'");
        assert_eq!(active, if done.is_ok() { "1" } else { "0" }, "step {at}");
        // Without a stop in the proof, it is given and the sign-in completes.
        if whole {
            assert!(given, "step {at}");
        }
        if whole {
            break;
        }
    }
}

// Verifies: VER-050, IDN-113.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_approval_on_ussd_is_used_once() {
    for at in 0.. {
        let world = World::new().await;
        trusted(&world);
        let own = ussd::payment(&world, 100);
        let sealed = ussd::last_page(&world, &own, ussd::LINE);
        let said = (PinPurpose::Approve, PinChannel::Ussd);
        let mut world = ussd::answering_for(world, &sealed, "PIN_PURPOSE_APPROVE", said);
        ussd::line(&world, ussd::LINE).await;
        watch(&mut world, at);
        let world = Arc::new(world);
        let approve = |world: Arc<World>| {
            let (own, sealed) = (own.clone(), sealed.clone());
            async move { ussd::approve(&world, "movement.Submit", &own, &sealed, 1).await }
        };
        let first = stopped({
            let run = approve(world.clone());
            move || run
        })
        .await;
        let killed = first.is_none();
        let answer = match first {
            Some(answer) => answer,
            None => approve(world.clone()).await,
        };
        assert_eq!(answer, Ok(()), "step {at}");
        assert_eq!(count(&world, "evidence"), "1", "step {at}");
        if !killed {
            break;
        }
    }
}

// Verifies: VER-050, IDN-101.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_recovery_job_is_taken_up_again() {
    for at in 0.. {
        let Recovering { mut world, told } = recovering(Settings::default()).await;
        trusted(&world);
        let (id, session, _) = lost_phone(&world).await;
        confirmed(&world, id);
        add_proof(&world, session, face()).await.unwrap();
        end_wait_time(&world);
        watch(&mut world, at);
        let world = Arc::new(world);
        let jobs = |world: Arc<World<_>>| async move {
            while world.sign_in.run_job(&world.database).await.unwrap() == Some(Ran::Done) {}
        };
        let killed = stopped({
            let run = jobs(world.clone());
            move || run
        })
        .await
        .is_none();
        if killed {
            // The claim of the killed program runs out.
            let again = "UPDATE identity.kit_jobs SET due_at = '2000-01-01' WHERE state = 'open' AND attempts > 0";
            stage::behind(&world, "kit_jobs", again);
            jobs(world.clone()).await;
        }
        assert_eq!(look(&world, id).await.state, State::Ready, "step {at}");
        assert_eq!(events(&world, "recoveryWaiting"), "2", "step {at}");
        assert_eq!(told.opened.lock().unwrap().len(), 1, "step {at}");
        let open = count(
            &world,
            "kit_jobs WHERE state = 'open' AND name LIKE '%Recovery%'",
        );
        assert_eq!(open, "0", "step {at}");
        if !killed {
            break;
        }
    }
}

// Verifies: VER-050, IDN-103.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_completion_of_a_recovery_completes_once() {
    for at in 0.. {
        let Recovering { mut world, .. } = recovering(Settings::default()).await;
        let phone = trusted(&world);
        let id = recovery_done::ready(&world, &phone).await;
        watch(&mut world, at);
        let world = Arc::new(world);
        let entries = recovery_done::entries(&phone.phone_key);
        let first = stopped({
            let (world, entries) = (world.clone(), entries.clone());
            move || async move { recovery_done::complete(&world, id, entries).await.is_ok() }
        })
        .await;
        let killed = first.is_none();
        let ok = match first {
            Some(ok) => ok,
            None => recovery_done::complete(&world, id, entries).await.is_ok(),
        };
        assert!(ok, "step {at}");
        assert_eq!(look(&world, id).await.state, State::Completed, "step {at}");
        assert_eq!(events(&world, "recoveryCompleted"), "1", "step {at}");
        if !killed {
            break;
        }
    }
}

// Verifies: VER-050, IDN-072.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_check_of_an_approval_uses_it_once() {
    for at in 0.. {
        let (mut world, phone, session) = approvals::ready().await;
        let prepared = approvals::prepare(&world, &phone, session, "movement.Submit").await;
        let content = approvals::content_of(&prepared.unwrap());
        let proof = approvals::signed(&phone.approval_key, &content);
        let asked = approvals::request("movement.Submit", &content, vec![proof], 1);
        watch(&mut world, at);
        let world = Arc::new(world);
        let verify = |world: Arc<World>| {
            let asked = asked.clone();
            async move { approvals::verify(&world, asked).await.is_ok() }
        };
        let first = stopped({
            let run = verify(world.clone());
            move || run
        })
        .await;
        let killed = first.is_none();
        let ok = match first {
            Some(ok) => ok,
            None => verify(world.clone()).await,
        };
        assert!(ok, "step {at}");
        assert_eq!(count(&world, "evidence"), "1", "step {at}");
        if !killed {
            break;
        }
    }
}

// Verifies: VER-050, IDN-080.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_redemption_of_a_payer_code_uses_it_once() {
    for at in 0.. {
        let (mut world, phone, session) = payer::ready().await;
        let code = payer::cash(&world, &phone, session, 1).await;
        let input = payer::typed(code.digits.as_str());
        let at_outlet = "agt_01m8qedc00e008000000000001";
        let asked = payer::request(input, 900, at_outlet, 1);
        watch(&mut world, at);
        let world = Arc::new(world);
        let redeem = |world: Arc<World>| {
            let asked = asked.clone();
            async move { payer::redeem(&world, asked).await.is_ok() }
        };
        let first = stopped({
            let run = redeem(world.clone());
            move || run
        })
        .await;
        let killed = first.is_none();
        let ok = match first {
            Some(ok) => ok,
            None => redeem(world.clone()).await,
        };
        assert!(ok, "step {at}");
        let used = count(&world, "payer_code WHERE state = 'redeemed'");
        assert_eq!(used, "1", "step {at}");
        if !killed {
            break;
        }
    }
}

// Verifies: VER-050, IDN-076.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_change_of_the_number_changes_it_once() {
    for at in 0.. {
        let mut world = World::new().await;
        let phone = Arc::new(trusted(&world));
        let session = sign_in(&world, &phone).await;
        roles::code_for_new_number(&world, session, "314159");
        watch(&mut world, at);
        let world = Arc::new(world);
        let renumber = |world: Arc<World>| {
            let phone = phone.clone();
            async move {
                let asked = ("314159", true, 1);
                roles::renumber(&world, &phone, session, asked)
                    .await
                    .is_ok()
            }
        };
        let first = stopped({
            let run = renumber(world.clone());
            move || run
        })
        .await;
        let killed = first.is_none();
        let ok = match first {
            Some(ok) => ok,
            None => renumber(world.clone()).await,
        };
        assert!(ok, "step {at}");
        assert_eq!(count(&world, "phone_change"), "1", "step {at}");
        if !killed {
            break;
        }
    }
}

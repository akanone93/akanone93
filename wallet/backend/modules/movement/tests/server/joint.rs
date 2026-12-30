// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments from a joint wallet whose holders all have to confirm (`WAL-041`), and the attacks
//! on them.

use kit_contract::EntityRef;
use kit_db::Cause;
use kit_ids::{DeviceId, SessionId, WalletId};
use movement::{Fault, Gone, Movement, MovementDecision, MovementQuote, MovementState};
use wallets::{
    Evidence, Opening, Proposed, WalletHolderRight, WalletKind, WalletPurpose, WalletSigning,
};

use crate::second::{Decides, decide, invalid, yes};
use crate::world::{Person, World, code, etb, key};

/// A joint wallet with money, with its owner first among the holders.
pub(crate) struct Joint {
    pub(crate) wallet: WalletId,
    pub(crate) all: Vec<Person>,
}

impl Joint {
    /// The payer: the owner, seen as holder of the joint wallet.
    fn owner(&self) -> &Person {
        &self.all[0]
    }
}

pub(crate) async fn joint(
    world: &World,
    holders: usize,
    signing: WalletSigning,
    units: i64,
) -> Joint {
    let mut all = Vec::new();
    for _ in 0..holders {
        all.push(world.person(0).await);
    }
    let nth = world.next();
    let opening = Opening {
        key: key(2_000_000 + nth),
        kind: WalletKind::Customer,
        purpose: WalletPurpose::Joint,
        currency: etb(),
        owner: EntityRef::parse(&all[0].party.to_string()).unwrap(),
        signing: Some(signing),
        holders: all[1..]
            .iter()
            .map(|one| Proposed {
                party_id: one.party,
                right: WalletHolderRight::JointHolder,
                relation_id: None,
            })
            .collect(),
        evidence: Evidence {
            class: code("confirmation"),
            hash: [7; 32],
            confirmed_by: Some(all[0].party),
        },
    };
    let mut context = world.context();
    let opened = context
        .transaction(Cause::operation("wallet.Test"), async |tx| {
            world.wallets.open(tx, &opening).await
        })
        .await
        .unwrap();
    for one in &all[1..] {
        context
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                world
                    .wallets
                    .answer_invitation(tx, opened.wallet_id, one.party, true)
                    .await
            })
            .await
            .unwrap();
    }
    world.record(all[0].party, opened.wallet_id, nth);
    let parties: Vec<_> = all.iter().map(|one| one.party).collect();
    facts(world, opened.wallet_id, |facts| {
        facts.holders.clone_from(&parties);
        facts.all_sign = signing == WalletSigning::All;
    });
    world.fund(opened.wallet_id, units).await;
    for one in &mut all {
        one.wallet = opened.wallet_id;
    }
    Joint {
        wallet: opened.wallet_id,
        all,
    }
}

fn facts(world: &World, wallet: WalletId, change: impl FnOnce(&mut movement::WalletFacts)) {
    let mut all = world.outside.wallets.lock().unwrap();
    change(all.get_mut(&wallet.to_bytes()).unwrap());
}

/// A payment from the joint wallet that waits for the other holders.
pub(crate) async fn waiting(
    world: &World,
    joint: &Joint,
    to: &Person,
    units: i64,
) -> (MovementQuote, Movement) {
    let quote = world.quote(joint.owner(), to.wallet, units).await.unwrap();
    let of_key = key(world.next());
    let movement = world
        .submit(joint.owner(), &quote, of_key, true)
        .await
        .unwrap();
    assert_eq!(movement.state, MovementState::AwaitingApproval);
    (quote, movement)
}

fn reason(movement: &Movement) -> Option<&str> {
    movement.reason.as_ref().map(kit_contract::Code::as_str)
}

fn not_all(answer: &Result<Movement, Fault>) -> bool {
    matches!(answer, Ok(one) if one.state == MovementState::Refused
        && reason(one) == Some("WLT-1058"))
}

fn states(world: &World) -> String {
    let asked = "SELECT string_agg(state || coalesce(' ' || reason, ''), ',' ORDER BY amount) \
         FROM movement.movement";
    world.db.ask(asked).trim().to_owned()
}

// Verifies: WAL-041, MOV-052, MOV-054. Example: WAL-041/a (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_joint_wallet_pays_after_every_holder_has_confirmed_the_same_content() {
    let world = World::new().await;
    let shared = joint(&world, 3, WalletSigning::All, 100_000).await;
    let (bob, stranger) = (world.person(0).await, world.person(0).await);
    let [owner, second, third] = [&shared.all[0], &shared.all[1], &shared.all[2]];
    let quote = world.quote(owner, bob.wallet, 1_000).await.unwrap();
    let need = quote.second_person.clone().unwrap();
    assert_eq!(
        (need.approvers, need.rule.as_str()),
        (2, "wallet.signing_all")
    );
    let other = world.quote(owner, bob.wallet, 9_000).await.unwrap();
    let movement = world.submit(owner, &quote, key(1), true).await.unwrap();
    assert_eq!(movement.state, MovementState::AwaitingApproval);
    let first = yes(&world, second, &quote);
    let id = first.approval.unwrap().1;
    let after_one = decide(&world, &movement, first).await.unwrap();
    assert_eq!(after_one.state, MovementState::AwaitingApproval);
    // Once more, also from another phone, confirms nothing further.
    let mut other_phone = second.clone();
    other_phone.device = DeviceId::new(&*world.clock, &*world.random);
    other_phone.session = SessionId::new(&*world.clock, &*world.random);
    assert!(invalid(
        &decide(&world, &movement, yes(&world, &other_phone, &quote)).await
    ));
    let same = Decides {
        who: second,
        decision: MovementDecision::Approve,
        approval: Some((&quote, id)),
    };
    let repeated = decide(&world, &movement, same).await.unwrap();
    assert_eq!(repeated.state, MovementState::AwaitingApproval);
    // No holder, the payer, another holder's phone and other content.
    let unknown = decide(&world, &movement, yes(&world, &stranger, &quote)).await;
    assert!(matches!(unknown, Err(Fault::General(_))), "{unknown:?}");
    assert!(invalid(
        &decide(&world, &movement, yes(&world, owner, &quote)).await
    ));
    for device in [owner.device, second.device] {
        let mut borrowed = third.clone();
        borrowed.device = device;
        assert!(invalid(
            &decide(&world, &movement, yes(&world, &borrowed, &quote)).await
        ));
    }
    assert!(invalid(
        &decide(&world, &movement, yes(&world, third, &other)).await
    ));
    assert_eq!(world.available(bob.wallet).await, 0);
    // The last holder, twice at the same moment: one booking.
    let last = yes(&world, third, &quote);
    let approval = last.approval.unwrap();
    let again = Decides {
        who: third,
        decision: MovementDecision::Approve,
        approval: Some((approval.0, approval.1)),
    };
    let (one, two) = tokio::join!(
        decide(&world, &movement, last),
        decide(&world, &movement, again)
    );
    assert!(one.is_ok() || two.is_ok(), "{one:?} {two:?}");
    assert_eq!(states(&world), "completed");
    assert_eq!(world.available(bob.wallet).await, 1_000);
    assert_eq!(world.count("movement.approval"), "2");
    let kept = world.db.ask(
        "SELECT count(*) FROM movement.approval AS a JOIN movement.movement AS m \
         ON m.id = a.movement_id WHERE a.content_hash = m.approval_hash",
    );
    assert_eq!(kept.trim(), "2");
    world.consistent();
}

// Verifies: WAL-041, WAL-042.
#[tokio::test(flavor = "multi_thread")]
async fn holders_and_signing_are_read_again_before_the_booking() {
    let world = World::new().await;
    let bob = world.person(0).await;
    // A holder who joined later stops what the others have confirmed.
    let grown = joint(&world, 2, WalletSigning::All, 10_000).await;
    let (quote, movement) = waiting(&world, &grown, &bob, 1_001).await;
    let late = world.person(0).await;
    facts(&world, grown.wallet, |facts| facts.holders.push(late.party));
    let done = decide(&world, &movement, yes(&world, &grown.all[1], &quote)).await;
    assert!(not_all(&done), "{done:?}");
    // A holder whose right ended after confirming does not count.
    let shrunk = joint(&world, 3, WalletSigning::All, 10_000).await;
    let (quote, movement) = waiting(&world, &shrunk, &bob, 1_002).await;
    decide(&world, &movement, yes(&world, &shrunk.all[1], &quote))
        .await
        .unwrap();
    let gone = shrunk.all[1].party;
    facts(&world, shrunk.wallet, |facts| {
        facts.holders.retain(|one| *one != gone);
    });
    let done = decide(&world, &movement, yes(&world, &shrunk.all[2], &quote)).await;
    assert!(not_all(&done), "{done:?}");
    // Raised to `all` between the quote and the payment.
    let raised = joint(&world, 2, WalletSigning::AnyOne, 10_000).await;
    let quote = world
        .quote(raised.owner(), bob.wallet, 1_003)
        .await
        .unwrap();
    assert!(quote.second_person.is_none());
    facts(&world, raised.wallet, |facts| facts.all_sign = true);
    let paid = world.submit(raised.owner(), &quote, key(3), true).await;
    assert!(not_all(&paid), "{paid:?}");
    // The same where only the wallet knows it: it refuses under its own lock.
    let stale = joint(&world, 2, WalletSigning::AnyOne, 10_000).await;
    let quote = world.quote(stale.owner(), bob.wallet, 1_004).await.unwrap();
    let mut context = world.context();
    context
        .transaction(Cause::operation("wallet.Test"), async |tx| {
            world
                .wallets
                .set_signing(
                    tx,
                    stale.wallet,
                    stale.owner().party,
                    WalletSigning::All,
                    &[],
                )
                .await
        })
        .await
        .unwrap();
    let paid = world.submit(stale.owner(), &quote, key(4), true).await;
    assert!(not_all(&paid), "{paid:?}");
    assert_eq!(world.available(bob.wallet).await, 0);
    world.consistent();
}

// Verifies: WAL-041, MOV-052 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_decline_or_a_change_of_the_wallet_while_it_waits_pays_nothing_wrong() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let pair = joint(&world, 3, WalletSigning::All, 10_000).await;
    let [second, third] = [&pair.all[1], &pair.all[2]];
    let (quote, movement) = waiting(&world, &pair, &bob, 1_000).await;
    let no = Decides {
        who: third,
        decision: MovementDecision::Decline,
        approval: None,
    };
    let (yes_one, declined) = tokio::join!(
        decide(&world, &movement, yes(&world, second, &quote)),
        decide(&world, &movement, no)
    );
    assert_eq!(
        declined.unwrap().state,
        MovementState::Cancelled,
        "{yes_one:?}"
    );
    assert!(
        invalid(&decide(&world, &movement, yes(&world, second, &quote)).await) || yes_one.is_ok()
    );
    assert_eq!(world.available(bob.wallet).await, 0);
    // The money has gone while it waited.
    let (quote, movement) = waiting(&world, &pair, &bob, 8_000).await;
    let (small, smaller) = waiting(&world, &pair, &bob, 5_000).await;
    for who in [second, third] {
        decide(&world, &smaller, yes(&world, who, &small))
            .await
            .unwrap();
    }
    decide(&world, &movement, yes(&world, second, &quote))
        .await
        .unwrap();
    let done = decide(&world, &movement, yes(&world, third, &quote))
        .await
        .unwrap();
    assert_eq!(done.state, MovementState::Refused);
    // The limit of the day has been lowered while it waited.
    let (quote, movement) = waiting(&world, &pair, &bob, 2_000).await;
    decide(&world, &movement, yes(&world, second, &quote))
        .await
        .unwrap();
    let mut world = world;
    world.ruled(100);
    let done = decide(&world, &movement, yes(&world, third, &quote))
        .await
        .unwrap();
    assert_eq!(done.state, MovementState::Refused);
    assert_eq!(world.available(bob.wallet).await, 5_000);
    world.consistent();
}

// Verifies: WAL-041, MOV-061, IDN-054 (F).
#[tokio::test(flavor = "multi_thread")]
async fn the_job_books_with_the_kept_confirmations_and_not_for_an_ended_one() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let mut pairs = Vec::new();
    for units in [1_000, 1_001, 1_002] {
        let pair = joint(&world, 3, WalletSigning::All, 10_000).await;
        let (quote, movement) = waiting(&world, &pair, &bob, units).await;
        decide(&world, &movement, yes(&world, &pair.all[1], &quote))
            .await
            .unwrap();
        pairs.push((pair, quote, movement));
    }
    // The payer is blocked between the two approvals; so is an approver.
    world.outside.end_of(Gone::Person(pairs[1].0.all[0].party));
    world.outside.end_of(Gone::Person(pairs[2].0.all[1].party));
    // The program ends right after the last decision; the job finishes it.
    for (nth, (pair, quote, movement)) in pairs.iter().enumerate() {
        world.engine.stop_at(1);
        let decided = decide(&world, movement, yes(&world, &pair.all[2], quote)).await;
        world.engine.stop_at(0);
        assert!(decided.is_err(), "{nth}: {decided:?}");
    }
    assert_eq!(world.available(bob.wallet).await, 0);
    world
        .engine
        .resume(&mut world.context(), i64::MAX, 10)
        .await
        .unwrap();
    assert_eq!(
        states(&world),
        "completed,refused WLT-1430,refused WLT-1430"
    );
    assert_eq!(world.available(bob.wallet).await, 1_000);
    world.consistent();
}

// Verifies: WAL-041, MOV-052 (S).
#[tokio::test(flavor = "multi_thread")]
async fn approvals_end_with_the_content_and_a_mandate_has_none() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let pair = joint(&world, 3, WalletSigning::All, 10_000).await;
    let (quote, movement) = waiting(&world, &pair, &bob, 1_000).await;
    decide(&world, &movement, yes(&world, &pair.all[1], &quote))
        .await
        .unwrap();
    // The job does nothing with one approval of two, and ends it with its content.
    world.clock.set(quote.content.as_ref().unwrap().until);
    assert!(invalid(
        &decide(&world, &movement, yes(&world, &pair.all[2], &quote)).await
    ));
    world
        .engine
        .resume(&mut world.context(), i64::MAX, 10)
        .await
        .unwrap();
    assert_eq!(states(&world), "expired");
    assert_eq!(world.available(pair.wallet).await, 10_000);
}

// Verifies: WAL-041, MOV-052, MOV-016 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_authorises_no_joint_payment_without_every_holder() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let pair = joint(&world, 3, WalletSigning::All, 10_000).await;
    let (quote, movement) = waiting(&world, &pair, &bob, 1_000).await;
    decide(&world, &movement, yes(&world, &pair.all[1], &quote))
        .await
        .unwrap();
    let engine = |sql: &str| world.db.psql("engine", &["SET ROLE movement_write", sql]);
    for write in [
        "UPDATE movement.need SET holders = '{}'",
        "DELETE FROM movement.approval",
        "INSERT INTO movement.approval (movement_id, approval_id, party, device, decision, \
         content_hash, decided_ms, cause_id) SELECT id, gen_random_uuid(), party, 'x', \
         'approve', approval_hash, created_ms, cause_id FROM movement.movement",
    ] {
        assert!(
            engine(write).unwrap_err().contains("permission denied"),
            "{write}"
        );
    }
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    for from in [
        "SET state = 'checking', etag = etag + 1",
        "SET state = 'authorised', etag = etag + 1",
    ] {
        let forced = format!("UPDATE movement.movement {from}");
        let refused = world
            .db
            .psql("postgres", &["BEGIN", cause, &forced, "COMMIT"]);
        assert!(refused.is_err(), "{from}");
    }
    // Somebody who is no named holder is not recorded, whoever asks.
    let stranger = format!(
        "SELECT movement.decide(id, gen_random_uuid(), '{}', 'y', 'approve', approval_hash, \
         created_ms, gen_random_uuid(), 'k') FROM movement.movement",
        bob.party
    );
    let answer = world.db.psql(
        "engine",
        &[
            "BEGIN",
            cause,
            "SET ROLE movement_write",
            &stranger,
            "ROLLBACK",
        ],
    );
    assert!(answer.unwrap().contains("refused"));
    assert_eq!(states(&world), "awaiting_approval");
}

// Verifies: WAL-041, MOV-053 (S).
#[tokio::test(flavor = "multi_thread")]
async fn no_mandate_pays_from_a_wallet_that_needs_every_holder() {
    let world = World::new().await;
    let bob = world.person(0).await;
    let pair = joint(&world, 2, WalletSigning::All, 10_000).await;
    let id = crate::mandates::mandate(&world, pair.owner(), &bob, 1_000).await;
    let quoted = crate::mandates::quote(&world, (id, 1), (pair.owner(), &bob), 500).await;
    let refused = matches!(&quoted, Err(Fault::Wallet(wallets::Fault::Refused(error)))
        if *error == wallets::WalletError::HolderApprovalMissing);
    assert!(refused, "{quoted:?}");
    // Raised after the quote: the execution is refused before it is booked.
    let any = joint(&world, 2, WalletSigning::AnyOne, 10_000).await;
    let id = crate::mandates::mandate(&world, any.owner(), &bob, 1_000).await;
    let quote = crate::mandates::quote(&world, (id, 1), (any.owner(), &bob), 500)
        .await
        .unwrap();
    facts(&world, any.wallet, |facts| facts.all_sign = true);
    let answer = crate::mandates::pay(&world, (id, 1), &quote).await;
    assert!(not_all(&answer), "{answer:?}");
    assert_eq!(world.available(bob.wallet).await, 0);
}

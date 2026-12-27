// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Approval with a sealed PIN and by a second person, and the attacks on both.

use kit_contract::{Admitted, Assurance, Call, Code, Hash, Language};
use kit_contract::{Approved, Base64, Caller, Channel, Device, Principal, Session, Strength};
use kit_ids::{ApprovalId, CellId, Instant};
use movement::{
    ApproveWithPinRequest, DecideApprovalRequest, Fault, Movement, MovementDecision, MovementError,
    MovementEvidence, MovementEvidenceMethod, MovementQuote, MovementSecondPerson, MovementShown,
    MovementState, MovementWaiting, SealedPin, op,
};

use crate::pins::{encode, request};
use crate::world::{CELL, Person, World, code, key, money};

fn evidence(quote: &MovementQuote) -> MovementEvidence {
    let hash = |byte: &str| Hash::parse(&byte.repeat(32)).unwrap();
    MovementEvidence {
        method: MovementEvidenceMethod::Pin,
        content: quote.content.clone().unwrap(),
        shown: MovementShown {
            release: hash("11"),
            language: Language::parse("en").unwrap(),
            lines: hash("22"),
        },
        challenge: Base64::parse(&encode(&[1; 32])).unwrap(),
        signature: Some(Base64::parse(&encode(&[2; 64])).unwrap()),
        key: None,
        device: None,
        pin_proof: None,
        to_name: None,
    }
}

const ENVELOPE: &str = "c2VhbGVkIHBpbiA0ODIx";

/// The fake PIN service that answers this person for exactly this quote, with `answer`.
fn service(world: &World, who: &Person, content: &str, answer: &str) {
    let seen = format!(
        "{{\"language\":\"en\",\"lines\":\"{}\",\"release\":\"{}\"}}",
        "IiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiIiI",
        "11".repeat(32)
    );
    let phone_key = "ab".repeat(32);
    let asked = request(&SealedPin {
        party: who.party,
        device: who.device,
        phone_key: &phone_key,
        envelope: ENVELOPE,
        content,
        shown: &seen,
        signature: "",
    });
    let asked = kit_contract::Wire::write(&asked).to_string();
    let script = format!(
        "[{{\"name\":\"pin\",\"operation\":\"CheckPin\",\"caller\":\"system\",\"request\":{asked},{answer}}}]"
    );
    *world.outside.pin_service.lock().unwrap() = Some(pin_fake::PinFake::new(&script).unwrap());
}

const RIGHT: &str = "\"answer\":{\"pinProof\":\"cHJvb2Y=\"}";
const WRONG: &str = "\"refusal\":{\"code\":\"WLT-1358\",\"values\":{\"attemptsLeft\":2}}";

async fn with_pin(
    world: &World,
    who: &Person,
    quote: &MovementQuote,
    evidence: MovementEvidence,
    of_key: u32,
) -> Result<Movement, Fault> {
    let (hash, act) = world.seen(quote);
    let admitted = world
        .admitted::<op::ApproveWithPin>(who, Some((&hash, &act)), key(of_key))
        .unwrap();
    let request = ApproveWithPinRequest {
        quote_id: quote.quote_id,
        evidence,
        envelope: Base64::parse(ENVELOPE).unwrap(),
        input_statement: None,
        confirm_duplicate: true,
    };
    let answer = world
        .engine
        .approve_with_pin(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.movement)
}

// Verifies: MOV-051.
#[tokio::test(flavor = "multi_thread")]
async fn a_pin_pays_only_once_the_service_has_said_yes_to_this_content() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let other = world.quote(&alice, bob.wallet, 9_000).await.unwrap();
    let content = canonical(&quote);
    // Silent: nothing is stored and the quote stays open.
    let silent = with_pin(&world, &alice, &quote, evidence(&quote), 1).await;
    assert!(matches!(silent, Err(Fault::Pin(_))), "{silent:?}");
    service(&world, &alice, &content, WRONG);
    let wrong = with_pin(&world, &alice, &quote, evidence(&quote), 2).await;
    assert!(matches!(wrong, Err(Fault::Pin(_))), "{wrong:?}");
    // Content of another quote, or with another amount, never reaches the service.
    let swapped = with_pin(&world, &alice, &quote, evidence(&other), 3).await;
    let mut changed = evidence(&quote);
    changed.content.rows[0].value = kit_contract::PersonalText::new("1.00 ETB".to_owned());
    let lied = with_pin(&world, &alice, &quote, changed, 4).await;
    for refused in [swapped, lied] {
        assert!(matches!(
            refused,
            Err(Fault::Refused(MovementError::ApprovalInvalid))
        ));
    }
    assert_eq!(world.count("movement.movement"), "0");
    service(&world, &alice, &content, RIGHT);
    let done = with_pin(&world, &alice, &quote, evidence(&quote), 5)
        .await
        .unwrap();
    assert_eq!(done.state, MovementState::Completed);
    // A repeat answers the same movement without the service; another key pays nothing.
    *world.outside.pin_service.lock().unwrap() = None;
    let again = with_pin(&world, &alice, &quote, evidence(&quote), 5)
        .await
        .unwrap();
    assert_eq!(again.movement_id, done.movement_id);
    let second = with_pin(&world, &alice, &quote, evidence(&quote), 6).await;
    assert!(second.is_err());
    assert_eq!(world.count("movement.movement"), "1");
    assert_eq!(world.available(bob.wallet).await, 1_000);
    // The envelope is nowhere in the database.
    let kept = world.db.ask(&format!(
        "SELECT count(*) FROM movement.movement AS m WHERE m::text LIKE '%{ENVELOPE}%'"
    ));
    assert_eq!(kept.trim(), "0");
    world.consistent();
}

/// The canonical bytes of the content of a quote, as the person signs them.
fn canonical(quote: &MovementQuote) -> String {
    crate::world::canonical(quote)
}

async fn guarded(world: &World, who: &Person, to: &Person, units: i64) -> MovementQuote {
    let second = MovementSecondPerson {
        rule: code("guardian"),
        approvers: 1,
        set_by: code("accounts"),
    };
    world
        .quote_with(who, to.wallet, units, Some(second))
        .await
        .unwrap()
}

pub(crate) struct Decides<'a> {
    pub(crate) who: &'a Person,
    pub(crate) decision: MovementDecision,
    /// The content that was approved, and the ID of the approval.
    pub(crate) approval: Option<(&'a MovementQuote, ApprovalId)>,
}

pub(crate) async fn decide(
    world: &World,
    movement: &Movement,
    asked: Decides<'_>,
) -> Result<Movement, Fault> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let session = Session::proven(
        asked.who.session,
        asked.who.party,
        Hash::parse(&"ab".repeat(32)).unwrap(),
    );
    let approved = asked.approval.map(|(quote, id)| {
        let (content, act) = world.seen(quote);
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let approved = Approved::proven(id, Strength::Approve, Code::parse(&act).unwrap(), content);
        approved
    });
    let cell = CellId::parse(CELL).unwrap();
    let principal = Principal::person(cell, Channel::App, Caller::Customer, session, approved)
        .unwrap()
        .on_device(Device {
            id: asked.who.device,
            assurance: Assurance::Al3,
        });
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let asking = Call::new(principal, deadline).with_key(key(world.next()));
    let admitted: Admitted<op::DecideApproval> = Admitted::check(&asking).unwrap();
    let request = DecideApprovalRequest {
        waiting: MovementWaiting::MovementId(movement.movement_id),
        decision: asked.decision,
        evidence: Vec::new(),
        wallet_id: None,
    };
    let answer = world
        .engine
        .decide_approval(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.movement.unwrap())
}

pub(crate) fn yes<'a>(world: &World, who: &'a Person, quote: &'a MovementQuote) -> Decides<'a> {
    let id = ApprovalId::new(&*world.clock, &*world.random);
    Decides {
        who,
        decision: MovementDecision::Approve,
        approval: Some((quote, id)),
    }
}

pub(crate) fn invalid(answer: &Result<Movement, Fault>) -> bool {
    matches!(answer, Err(Fault::Refused(MovementError::ApprovalInvalid)))
}

// Verifies: MOV-052. Verifies: MOV-054.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_right_second_person_approves_and_only_once() {
    let world = World::new().await;
    let (child, bob) = (world.person(100_000).await, world.person(0).await);
    let (guardian, stranger) = (world.person(0).await, world.person(0).await);
    world.guardians(child.party, &[guardian.party]);
    let quote = guarded(&world, &child, &bob, 1_000).await;
    let other = guarded(&world, &child, &bob, 2_000).await;
    let waiting = world.submit(&child, &quote, key(1), false).await.unwrap();
    let second = world.submit(&child, &other, key(2), false).await.unwrap();
    assert_eq!(waiting.state, MovementState::AwaitingApproval);
    assert_eq!(world.available(bob.wallet).await, 0);
    // The initiator, a stranger, the initiator's phone and other content do not count.
    let own = decide(&world, &waiting, yes(&world, &child, &quote)).await;
    assert!(invalid(&own), "{own:?}");
    let unknown = decide(&world, &waiting, yes(&world, &stranger, &quote)).await;
    assert!(matches!(unknown, Err(Fault::General(_))));
    let mut same_phone = guardian.clone();
    same_phone.device = child.device;
    assert!(invalid(
        &decide(&world, &waiting, yes(&world, &same_phone, &quote)).await
    ));
    assert!(invalid(
        &decide(&world, &waiting, yes(&world, &guardian, &other)).await
    ));
    // The module role cannot write an approval, and the owner cannot write a false one.
    let direct = "INSERT INTO movement.approval (movement_id, approval_id, party, device, decision, \
         content_hash, decided_ms, cause_id) SELECT id, gen_random_uuid(), party, device, \
         'approve', approval_hash, created_ms, cause_id FROM movement.movement LIMIT 1";
    let refused = world
        .db
        .psql("engine", &["SET ROLE movement_write", direct]);
    assert!(refused.unwrap_err().contains("permission denied"));
    assert!(world.db.psql("postgres", &[direct]).is_err());
    let forced =
        "UPDATE movement.movement SET state = 'checking' WHERE state = 'awaiting_approval'";
    assert!(world.db.psql("postgres", &[forced]).is_err());
    // Two approvals at the same time: one payment.
    world.guardians(child.party, &[guardian.party, stranger.party]);
    let (first, also) = tokio::join!(
        decide(&world, &waiting, yes(&world, &guardian, &quote)),
        decide(&world, &waiting, yes(&world, &stranger, &quote)),
    );
    assert!(first.is_ok() != also.is_ok(), "{first:?} {also:?}");
    let done = first.or(also).unwrap();
    assert_eq!(done.state, MovementState::Completed);
    assert_eq!(world.available(bob.wallet).await, 1_000);
    // The approval that was used counts for no other movement.
    let used = world.db.ask("SELECT approval_id FROM movement.approval");
    let hex: String = used.trim().chars().filter(|c| *c != '-').collect();
    let bytes = u128::from_str_radix(&hex, 16).unwrap().to_be_bytes();
    let replayed = Decides {
        who: &guardian,
        decision: MovementDecision::Approve,
        approval: Some((&other, ApprovalId::from_bytes(bytes).unwrap())),
    };
    assert!(invalid(&decide(&world, &second, replayed).await));
    let declined = Decides {
        who: &guardian,
        decision: MovementDecision::Decline,
        approval: None,
    };
    let cancelled = decide(&world, &second, declined).await.unwrap();
    assert_eq!(cancelled.state, MovementState::Cancelled);
    assert!(invalid(
        &decide(&world, &second, yes(&world, &guardian, &other)).await
    ));
    assert_eq!(world.available(child.wallet).await, 98_425);
    world.consistent();
}

// Verifies: MOV-052, MOV-064.
// Example: MOV-064/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_after_the_end_pays_nothing() {
    let world = World::new().await;
    let (child, bob) = (world.person(100_000).await, world.person(0).await);
    let guardian = world.person(0).await;
    world.guardians(child.party, &[guardian.party]);
    let quote = guarded(&world, &child, &bob, 1_000).await;
    let silent = guarded(&world, &child, &bob, 3_000).await;
    let waiting = world.submit(&child, &quote, key(1), false).await.unwrap();
    let forgotten = world.submit(&child, &silent, key(2), false).await.unwrap();
    world.clock.set(quote.content.as_ref().unwrap().until);
    assert!(invalid(
        &decide(&world, &waiting, yes(&world, &guardian, &quote)).await
    ));
    // The job ends what nobody has decided.
    world
        .engine
        .resume(&mut world.context(), i64::MAX, 10)
        .await
        .unwrap();
    let states = world
        .db
        .ask("SELECT string_agg(state, ' ') FROM movement.movement");
    assert_eq!(states.trim(), "expired expired");
    assert_eq!(forgotten.state, MovementState::AwaitingApproval);
    assert_eq!(world.available(child.wallet).await, 100_000);
    assert_eq!(money(0).minor_units(), 0);
}

// Verifies: PRF-015.
#[tokio::test(flavor = "multi_thread")]
async fn a_pin_without_the_signature_of_the_phone_never_reaches_the_service() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_000).await, world.person(0).await);
    let quote = world.quote(&alice, bob.wallet, 1_000).await.unwrap();
    let mut unsigned = evidence(&quote);
    unsigned.signature = None;
    let (hash, act) = world.seen(&quote);
    let admitted = world
        .admitted::<op::ApproveWithPin>(&alice, Some((&hash, &act)), key(1))
        .unwrap();
    let request = ApproveWithPinRequest {
        quote_id: quote.quote_id,
        evidence: unsigned,
        envelope: Base64::parse(ENVELOPE).unwrap(),
        input_statement: None,
        confirm_duplicate: true,
    };
    let answer = world
        .engine
        .approve_with_pin(&mut world.context(), &admitted, request)
        .await;
    let refused = MovementError::ApprovalInvalid;
    assert!(matches!(answer, Err(Fault::Refused(error)) if error == refused));
    assert_eq!(world.count("movement.movement"), "0");
}

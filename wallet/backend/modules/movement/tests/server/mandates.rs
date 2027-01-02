// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandates: what a person confirmed for later payments, and the attacks on it.

use std::sync::atomic::Ordering;

use kit_contract::{
    Admitted, Approved, Base64, Call, Confirmation, Declared, EntityRef, Hash, Module, Principal,
    Strength, Token, UuidText,
};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, CellId, Instant, MandateId};
use movement::{
    EndMandateRequest, Fault, GetMandateRequest, GetStateRequest, GetStateResponse, Movement,
    MovementAmountMode, MovementEndpoint, MovementEndpointKind, MovementError, MovementLookup,
    MovementMandate, MovementMandateState, MovementMandateTerms, MovementMandateUse, MovementProof,
    MovementQuote, MovementRhythm, MovementState, PutMandateRequest, QuoteRequest, SubmitRequest,
    op,
};

use crate::pins::encode;
use crate::world::{CELL, Person, World, code, key, money};

pub(crate) fn module<O: Declared>(
    world: &World,
    module: Module,
    handed: Option<(&Person, &str)>,
) -> Admitted<O> {
    let cell = CellId::parse(CELL).unwrap();
    let mut principal = Principal::module(cell, module, module.purposes()[0]).unwrap();
    if let Some((person, content)) = handed {
        let hash = world.db.ask(&format!(
            "SELECT encode(sha256(convert_to('{}', 'UTF8')), 'hex')",
            content.replace('\'', "''")
        ));
        let id = ApprovalId::new(&*world.clock, &*world.random);
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let approved = Approved::proven(
            id,
            Strength::Approve,
            code("mandate"),
            Hash::parse(hash.trim()).unwrap(),
        );
        principal = principal.handing_on(person.party, approved);
    }
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    Admitted::check(&Call::new(principal, deadline).with_key(key(world.next()))).unwrap()
}

/// The call of a module with this key.
pub(crate) fn module_with<O: Declared>(module: Module, of: UuidText) -> Admitted<O> {
    let cell = CellId::parse(CELL).unwrap();
    let principal = Principal::module(cell, module, module.purposes()[0]).unwrap();
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    Admitted::check(&Call::new(principal, deadline).with_key(of)).unwrap()
}

pub(crate) fn endpoint(person: &Person) -> MovementEndpoint {
    MovementEndpoint {
        kind: MovementEndpointKind::Wallet,
        reference: Some(EntityRef::parse(&person.wallet.to_string()).unwrap()),
        account_id: None,
        account_code: None,
    }
}

/// The content that the payer reads and confirms.
pub(crate) fn content(world: &World, id: MandateId, to: &Person, most: i64) -> String {
    let facts = world.outside.wallets.lock().unwrap()[&to.wallet.to_bytes()].clone();
    let name = facts.name.replace('"', "\\\"");
    let most = money(most).to_decimal_text();
    format!(
        "{{\"act\":\"mandate\",\"ref\":\"{id}\",\"rows\":[\
         {{\"key\":\"to_account\",\"type\":\"account\",\"value\":\"{}\"}},\
         {{\"key\":\"to_name\",\"type\":\"name\",\"value\":\"{name}\"}},\
         {{\"key\":\"most\",\"type\":\"amount\",\"value\":\"{most} ETB\"}},\
         {{\"key\":\"schedule\",\"type\":\"schedule\",\"value\":\"weekly;-;-\"}}],\
         \"until\":\"2026-03-10T09:05:00.000Z\",\"v\":\"1\"}}",
        facts.number
    )
}

pub(crate) struct Asked<'a> {
    pub(crate) id: MandateId,
    pub(crate) payer: &'a Person,
    pub(crate) to: &'a Person,
    /// The largest amount of the terms, and the one that the person has confirmed.
    pub(crate) most: i64,
    pub(crate) confirmed: i64,
    /// The former mandate that this one ends.
    pub(crate) replaces: Option<MandateId>,
}

pub(crate) async fn put(world: &World, asked: Asked<'_>) -> Result<MovementMandate, Fault> {
    let text = content(world, asked.id, asked.to, asked.confirmed);
    let base64 = |bytes: &[u8]| Base64::parse(&encode(bytes)).unwrap();
    let confirmation = Confirmation {
        method: kit_contract::ConfirmationMethod::Signature,
        content: base64(text.as_bytes()),
        shown: base64(b"{}"),
        challenge: base64(&[1; 32]),
        signature: None,
        key: Token::parse("key").unwrap(),
        device: Token::parse("device").unwrap(),
        pin_proof: None,
    };
    let request = PutMandateRequest {
        mandate_id: asked.id,
        party_id: asked.payer.party,
        acting_for: None,
        terms: MovementMandateTerms {
            destination: endpoint(asked.to),
            most: money(asked.most),
            rhythm: MovementRhythm::Weekly,
            executions: None,
            last_day: None,
            program: None,
        },
        confirmation,
        further_evidence: Vec::new(),
        second_person: None,
        replaces: asked.replaces,
    };
    let admitted = module::<op::PutMandate>(world, Module::Transfers, Some((asked.payer, &text)));
    let answer = world
        .engine
        .put_mandate(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.mandate)
}

pub(crate) async fn mandate(world: &World, payer: &Person, to: &Person, most: i64) -> MandateId {
    let id = MandateId::new(&*world.clock, &*world.random);
    let asked = Asked {
        id,
        payer,
        to,
        most,
        confirmed: most,
        replaces: None,
    };
    assert_eq!(
        put(world, asked).await.unwrap().state,
        MovementMandateState::Active
    );
    id
}

pub(crate) async fn quote(
    world: &World,
    (id, execution): (MandateId, u32),
    (from, to): (&Person, &Person),
    units: i64,
) -> Result<MovementQuote, Fault> {
    let request = QuoteRequest {
        movement_type: code("p2p_transfer"),
        source: endpoint(from),
        destination: endpoint(to),
        amount_mode: MovementAmountMode::Send,
        amount: money(units),
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: Some(MovementMandateUse {
            mandate_id: id,
            execution,
            order: None,
        }),
        counter: None,
        counter_receiver: None,
    };
    let admitted = module::<op::Quote>(world, Module::Transfers, None);
    let answer = world
        .engine
        .quote(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.quote)
}

pub(crate) async fn pay(
    world: &World,
    (id, execution): (MandateId, u32),
    quote: &MovementQuote,
) -> Result<Movement, Fault> {
    let request = SubmitRequest {
        quote_id: quote.quote_id,
        proofs: vec![MovementProof::Mandate(MovementMandateUse {
            mandate_id: id,
            execution,
            order: None,
        })],
        confirm_duplicate: true,
        note_ref: None,
    };
    let admitted = module::<op::Submit>(world, Module::Transfers, None);
    let answer = world
        .engine
        .submit(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.movement)
}

pub(crate) async fn end(
    world: &World,
    by: Module,
    id: MandateId,
) -> Result<MovementMandate, Fault> {
    let admitted = module::<op::EndMandate>(world, by, None);
    let request = EndMandateRequest { mandate_id: id };
    let answer = world
        .engine
        .end_mandate(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.mandate)
}

pub(crate) fn not_valid<T: core::fmt::Debug>(answer: &Result<T, Fault>) -> bool {
    matches!(answer, Err(Fault::Refused(MovementError::MandateNotValid)))
}

// Verifies: MOV-053. Verifies: MOV-057. Verifies: MOV-058 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_mandate_pays_within_what_was_confirmed_and_nothing_after_its_end() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let id = mandate(&world, &alice, &bob, 2_000).await;
    assert!(not_valid(
        &quote(&world, (id, 1), (&alice, &bob), 2_001).await
    ));
    // Another receiver than the confirmed one.
    let eve = world.person(0).await;
    assert!(not_valid(
        &quote(&world, (id, 1), (&alice, &eve), 100).await
    ));
    // Two executions at once, in one week: one is paid.
    let one = quote(&world, (id, 1), (&alice, &bob), 2_000).await.unwrap();
    let two = quote(&world, (id, 2), (&alice, &bob), 2_000).await.unwrap();
    let (first, second) = tokio::join!(pay(&world, (id, 1), &one), pay(&world, (id, 2), &two));
    let done = [first.unwrap(), second.unwrap()];
    let completed = done
        .iter()
        .filter(|m| m.state == MovementState::Completed)
        .count();
    assert_eq!(completed, 1, "{done:?}");
    let refused = done
        .iter()
        .find(|m| m.state == MovementState::Refused)
        .unwrap();
    assert_eq!(refused.reason.as_ref().unwrap().as_str(), "WLT-1121");
    assert_eq!(world.available(bob.wallet).await, 2_000);
    // A week later the next one is due; an execution is never paid twice.
    let week = Instant::from_unix_millis(done[0].created_at.unix_millis() + 7 * 86_400_000);
    let week = week.unwrap();
    world.clock.set(week);
    world.turn_day("2026-03-17").await;
    let paid = done
        .iter()
        .find(|m| m.state == MovementState::Completed)
        .unwrap();
    let again = quote(&world, (id, paid.execution.unwrap()), (&alice, &bob), 500)
        .await
        .unwrap();
    let again = pay(&world, (id, paid.execution.unwrap()), &again)
        .await
        .unwrap();
    assert_eq!(again.state, MovementState::Refused);
    // A quote made before the end does not pay after it, although the guard is silent.
    let late = quote(&world, (id, 3), (&alice, &bob), 500).await.unwrap();
    world.outside.guard_down.store(true, Ordering::SeqCst);
    assert!(not_valid(&end(&world, Module::Lending, id).await));
    let ended = end(&world, Module::Transfers, id).await.unwrap();
    assert_eq!(ended.state, MovementMandateState::Ended);
    let after = pay(&world, (id, 3), &late).await;
    assert!(not_valid(&after) || after.unwrap().state == MovementState::Refused);
    assert!(not_valid(
        &quote(&world, (id, 4), (&alice, &bob), 500).await
    ));
    assert_eq!(world.available(bob.wallet).await, 2_000);
    // The job tells the guard when it answers again.
    world.outside.guard_down.store(false, Ordering::SeqCst);
    world
        .engine
        .resume(&mut world.context(), i64::MAX, 10)
        .await
        .unwrap();
    assert_eq!(*world.outside.guard_ended.lock().unwrap(), [id]);
    let events = world
        .db
        .ask("SELECT count(*) FROM movement.kit_outbox WHERE subject::text LIKE 'mnd%'");
    assert_eq!(events.trim(), "2");
    world.consistent();
}

// Verifies: MOV-055 (S).
#[tokio::test(flavor = "multi_thread")]
async fn nobody_raises_a_mandate_and_the_guard_must_have_entered_it() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let id = MandateId::new(&*world.clock, &*world.random);
    let asked = |most, confirmed| Asked {
        id,
        payer: &alice,
        to: &bob,
        most,
        confirmed,
        replaces: None,
    };
    let raised = put(&world, asked(50_000, 2_000)).await;
    assert!(matches!(
        raised,
        Err(Fault::Refused(MovementError::ApprovalInvalid))
    ));
    world.outside.guard_down.store(true, Ordering::SeqCst);
    let waiting = put(&world, asked(2_000, 2_000)).await.unwrap();
    assert_eq!(waiting.state, MovementMandateState::Waiting);
    assert!(not_valid(
        &quote(&world, (id, 1), (&alice, &bob), 100).await
    ));
    world.outside.guard_down.store(false, Ordering::SeqCst);
    let active = put(&world, asked(2_000, 2_000)).await.unwrap();
    assert_eq!(active.state, MovementMandateState::Active);
    let reused = put(&world, asked(50_000, 50_000)).await;
    assert!(
        matches!(reused, Err(Fault::General(GeneralError::KeyReused))),
        "{reused:?}"
    );
    let raise = "UPDATE movement.mandate SET most = 50000";
    let role = world.db.psql("engine", &["SET ROLE movement_write", raise]);
    assert!(role.unwrap_err().contains("permission denied"));
    assert!(world.db.psql("postgres", &[raise]).is_err());
    let insert = "INSERT INTO movement.mandate SELECT * FROM movement.mandate";
    let role = world
        .db
        .psql("engine", &["SET ROLE movement_write", insert]);
    assert!(role.unwrap_err().contains("permission denied"));
    // A customer cannot submit what the module has quoted.
    let quoted = quote(&world, (id, 1), (&alice, &bob), 100).await.unwrap();
    let stolen = world.submit(&alice, &quoted, key(world.next()), true).await;
    assert!(stolen.is_err(), "{stolen:?}");
    assert_eq!(world.available(alice.wallet).await, 100_000);
}

pub(crate) async fn state(
    world: &World,
    by: Module,
    lookup: MovementLookup,
) -> Result<GetStateResponse, Fault> {
    let admitted = module::<op::GetState>(world, by, None);
    let request = GetStateRequest { lookup };
    world
        .engine
        .get_state(&mut world.context(), &admitted, request)
        .await
}

fn unknown<T>(answer: &Result<T, Fault>) -> bool {
    matches!(answer, Err(Fault::General(GeneralError::NotFound)))
}

// Verifies: MOV-096 (S), PMT-042 (I).
#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_of_a_mandate_learns_how_it_stands() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let id = mandate(&world, &alice, &bob, 2_000).await;
    let ask = async |by: Module, id| {
        let admitted = module::<op::GetMandate>(&world, by, None);
        let request = GetMandateRequest { mandate_id: id };
        let mut ctx = world.context();
        let answer = world.engine.get_mandate(&mut ctx, &admitted, request);
        answer.await.map(|answer| answer.mandate)
    };
    let found = ask(Module::Transfers, id).await.unwrap();
    assert_eq!(
        (found.mandate_id, found.party_id, found.state),
        (id, alice.party, MovementMandateState::Active)
    );
    assert!(unknown(&ask(Module::Payments, id).await));
    let none = MandateId::from_bytes(bob.wallet.to_bytes()).unwrap();
    assert!(unknown(&ask(Module::Transfers, none).await));
}

// Verifies: MOV-096 (S).
#[tokio::test(flavor = "multi_thread")]
async fn only_the_asking_module_learns_how_a_movement_stands() {
    let world = World::new().await;
    let (alice, bob) = (world.person(100_000).await, world.person(0).await);
    let id = mandate(&world, &alice, &bob, 2_000).await;
    let paid = quote(&world, (id, 1), (&alice, &bob), 100).await.unwrap();
    let unused = quote(&world, (id, 2), (&alice, &bob), 100).await.unwrap();
    let by_quote = |quote: &MovementQuote| MovementLookup::QuoteId(quote.quote_id);
    let open = state(&world, Module::Transfers, by_quote(&paid))
        .await
        .unwrap();
    assert!(open.standing.is_none() && open.may_follow);
    let done = pay(&world, (id, 1), &paid).await.unwrap();
    let stored = world
        .db
        .ask("SELECT idempotency_key FROM movement.movement");
    let used = MovementLookup::Key(UuidText::parse(stored.trim()).unwrap());
    let movement = MovementLookup::MovementId(done.movement_id);
    for lookup in [by_quote(&paid), used, movement.clone()] {
        let found = state(&world, Module::Transfers, lookup).await.unwrap();
        assert!(!found.may_follow);
        assert_eq!(found.standing.unwrap().state, MovementState::Completed);
    }
    for lookup in [by_quote(&paid), by_quote(&unused), movement] {
        assert!(unknown(&state(&world, Module::Payments, lookup).await));
    }
    let own = world.quote(&alice, bob.wallet, 100).await.unwrap();
    assert!(unknown(
        &state(&world, Module::Transfers, by_quote(&own)).await
    ));
    let new = state(&world, Module::Transfers, MovementLookup::Key(key(999_999))).await;
    assert!(new.unwrap().may_follow);
    world.clock.set(unused.expires_at);
    let ended = state(&world, Module::Transfers, by_quote(&unused))
        .await
        .unwrap();
    assert!(ended.standing.is_none() && !ended.may_follow);
    // Also a submission that still holds an earlier time stores nothing now.
    world.clock.set(unused.arrives_from);
    let late = pay(&world, (id, 2), &unused).await;
    assert!(late.is_err(), "{late:?}");
    assert_eq!(world.count("movement.movement"), "1");
}

// Verifies: IDN-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_stored_execution_ends_with_the_person_and_not_with_a_session() {
    let world = World::new().await;
    let (alice, bob) = (world.person(10_000).await, world.person(0).await);
    let carol = world.person(10_000).await;
    let of_alice = mandate(&world, &alice, &bob, 1_000).await;
    let of_carol = mandate(&world, &carol, &bob, 1_000).await;
    for (id, payer) in [(of_alice, &alice), (of_carol, &carol)] {
        let quoted = quote(&world, (id, 1), (payer, &bob), 500).await.unwrap();
        world.engine.stop_at(1);
        assert!(pay(&world, (id, 1), &quoted).await.is_err());
        world.engine.stop_at(0);
    }
    world.outside.end_of(movement::Gone::Person(alice.party));
    world.outside.end_of(movement::Gone::Session(carol.session));
    world
        .engine
        .resume(&mut world.context(), i64::MAX, 10)
        .await
        .unwrap();
    let states = world.db.ask(
        "SELECT string_agg(state || coalesce(' ' || reason, ''), ',' ORDER BY state) \
         FROM movement.movement",
    );
    assert_eq!(states.trim(), "completed,refused WLT-1430");
    assert_eq!(world.available(bob.wallet).await, 500);
    assert_eq!(world.available(alice.wallet).await, 10_000);
}

/// Whether this module may call the operation at all.
pub(crate) fn may<O: Declared>(module: Module) -> bool {
    let cell = CellId::parse(CELL).unwrap();
    let principal = Principal::module(cell, module, module.purposes()[0]).unwrap();
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    Admitted::<O>::check(&Call::new(principal, deadline).with_key(key(1))).is_ok()
}

/// The state of a mandate as it is stored.
pub(crate) fn state_of(world: &World, id: MandateId) -> String {
    let hex = format!("{:032x}", u128::from_be_bytes(id.to_bytes()));
    let asked = format!("SELECT state FROM movement.mandate WHERE id = '{hex}'");
    world.db.ask(&asked).trim().to_owned()
}

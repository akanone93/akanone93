// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An adult pays for another adult: what the relation allows, the sum of a month when several
//! payments arrive at once, and who is named afterwards.

use std::sync::{Arc, Mutex};

use kit_contract::{
    ActingFor, Admitted, Approved, Assurance, Call, Caller, Channel, Declared, Device, EntityRef,
    Hash, Principal, Session, Strength,
};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, CellId, Instant, PartyId, RelationId, WalletId};
use movement::{
    Fault, GetRequest, Help, Helpers, Helping, Movement, MovementAmountMode, MovementApi,
    MovementEndpoint, MovementEndpointKind, MovementError, MovementQuote, MovementState,
    QuoteRequest, SubmitRequest, op,
};

use crate::proofs::endpoint;
use crate::world::{CELL, Person, World, code, key, money};

const P2P: &str = "p2p_transfer";
const PAYS: [&str; 2] = ["help.view", "help.pay"];

/// What `parties` would answer: one relation at a time.
#[derive(Default)]
struct Parties {
    help: Mutex<Option<(PartyId, PartyId, Help)>>,
}

impl Helpers for Parties {
    fn help(&self, person: PartyId, owner: PartyId) -> Helping<'_> {
        let known = self.help.lock().unwrap().clone();
        let found = known.filter(|one| (one.0, one.1) == (person, owner));
        Box::pin(async move { found.map(|one| one.2) })
    }
}

/// A world with an owner, a helper who may pay everybody within `most`, and a third person.
struct Scene {
    world: World,
    parties: Arc<Parties>,
    owner: Person,
    helper: Person,
    third: Person,
}

fn endpoint_of(wallet: WalletId) -> MovementEndpoint {
    endpoint(MovementEndpointKind::Wallet, &wallet.to_string())
}

fn named(party: PartyId) -> EntityRef {
    EntityRef::parse(&party.to_string()).unwrap()
}

impl Scene {
    async fn new(most: i64) -> Self {
        let mut world = World::new().await;
        let parties = Arc::new(Parties::default());
        world.engine = world.engine.clone().with_helpers(parties.clone());
        let owner = world.person(200_000).await;
        let (helper, third) = (world.person(50_000).await, world.person(0).await);
        let scene = Self {
            world,
            parties,
            owner,
            helper,
            third,
        };
        scene.allow(true, most, &[], &[]);
        scene
    }

    /// Another agreement: a new relation.
    fn allow(&self, anybody: bool, most: i64, payees: &[EntityRef], roles: &[EntityRef]) {
        let help = Help {
            relation: RelationId::new(&*self.world.clock, &*self.world.random),
            anybody,
            most: money(most),
            payees: payees.to_vec(),
            roles: roles.to_vec(),
        };
        let all = (self.helper.party, self.owner.party, help);
        *self.parties.help.lock().unwrap() = Some(all);
    }

    /// A call of the helper for the owner, with these rights and perhaps an approval.
    fn call<O: Declared>(
        &self,
        rights: &[&str],
        approval: Option<(&Hash, &str)>,
        nth: u32,
    ) -> Result<Admitted<O>, GeneralError> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let (session, approved, whom) = (
            Session::proven(
                self.helper.session,
                self.helper.party,
                Hash::parse(&"ab".repeat(32)).unwrap(),
            ),
            approval.map(|(content, act)| {
                let id = ApprovalId::new(&*self.world.clock, &*self.world.random);
                Approved::proven(id, Strength::Approve, code(act), content.clone())
            }),
            ActingFor::proven(
                named(self.owner.party),
                rights.iter().map(|right| code(right)),
            ),
        );
        let cell = CellId::parse(CELL).unwrap();
        let principal =
            Principal::person(cell, Channel::App, Caller::Customer, session, approved).unwrap();
        let principal = principal.acting(whom).on_device(Device {
            id: self.helper.device,
            assurance: Assurance::Al3,
        });
        let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
        Admitted::check(&Call::new(principal, deadline).with_key(key(nth)))
    }

    async fn quote_as(
        &self,
        rights: &[&str],
        (kind, from, to): (&str, WalletId, MovementEndpoint),
        units: i64,
    ) -> Result<MovementQuote, Fault> {
        let request = QuoteRequest {
            movement_type: code(kind),
            source: endpoint_of(from),
            destination: to,
            amount_mode: MovementAmountMode::Send,
            amount: money(units),
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
            counter: None,
            counter_receiver: None,
        };
        let call = self.call::<op::Quote>(rights, None, self.world.next());
        let call = call.unwrap();
        let mut context = self.world.context();
        let answer = self.world.engine.quote(&mut context, &call, request);
        Ok(answer.await?.quote)
    }

    /// An offer for a payment from the wallet of the owner.
    async fn quote(&self, to: WalletId, units: i64) -> Result<MovementQuote, Fault> {
        let order = (P2P, self.owner.wallet, endpoint_of(to));
        self.quote_as(&PAYS, order, units).await
    }

    async fn submit(&self, quote: &MovementQuote, nth: u32) -> Result<Movement, Fault> {
        let (hash, act) = self.world.seen(quote);
        let call = self.call::<op::Submit>(&PAYS, Some((&hash, &act)), nth);
        let call = call.unwrap();
        let request = SubmitRequest {
            quote_id: quote.quote_id,
            proofs: Vec::new(),
            confirm_duplicate: true,
            note_ref: None,
        };
        let mut context = self.world.context();
        let answer = self.world.engine.submit(&mut context, &call, request);
        Ok(answer.await?.movement)
    }

    /// What is counted in the month of the relation that stands now.
    fn taken(&self) -> String {
        let relation = self
            .parties
            .help
            .lock()
            .unwrap()
            .clone()
            .unwrap()
            .2
            .relation;
        let id = uuid(relation.to_bytes());
        let ask = format!("SELECT movement.helped_sum('{id}', '2026-03')");
        self.world.db.ask(&ask).trim().to_owned()
    }
}

fn uuid(bytes: [u8; 16]) -> String {
    format!("{:032x}", u128::from_be_bytes(bytes))
}

fn not_theirs<T>(answer: &Result<T, Fault>) -> bool {
    matches!(answer, Err(Fault::Refused(MovementError::NotForHelper)))
}

// Verifies: PTY-123, PTY-124.
#[tokio::test(flavor = "multi_thread")]
async fn a_payment_for_another_person_takes_their_money_and_names_both() {
    let scene = Scene::new(50_000).await;
    let (world, owner, helper) = (&scene.world, &scene.owner, &scene.helper);
    let offer = scene.quote(scene.third.wallet, 10_000).await.unwrap();
    let content = offer.content.as_ref().unwrap();
    assert_eq!(content.r#for, Some(named(owner.party)));
    assert_eq!(content.rows.last().unwrap().key.as_str(), "from");

    // The offer is the helper's: the owner cannot accept it, and the helper not as their own.
    for who in [owner, helper] {
        let other = world.submit(who, &offer, key(world.next()), true).await;
        let expired = MovementError::QuoteExpired;
        assert!(
            matches!(&other, Err(Fault::Refused(error)) if *error == expired),
            "{other:?}"
        );
    }
    let nth = world.next();
    let paid = scene.submit(&offer, nth).await.unwrap();
    assert_eq!(
        paid.state,
        MovementState::Completed,
        "{}",
        world.db.ask("SELECT reason FROM movement.movement")
    );
    let all = (owner.wallet, helper.wallet, scene.third.wallet);
    let all = (
        world.available(all.0).await,
        world.available(all.1).await,
        world.available(all.2).await,
    );
    assert_eq!(all, (189_425, 50_000, 10_000));
    let by = (paid.initiator.party_id, &paid.initiator.acting_for);
    assert_eq!(by, (Some(helper.party), &Some(named(owner.party))));
    // The repeat of the key is the same payment and counts once.
    let again = scene.submit(&offer, nth).await.unwrap();
    assert_eq!(again.movement_id, paid.movement_id);
    assert_eq!(scene.taken(), "10575");
    let told = "SELECT count(*) FROM movement.kit_outbox WHERE kind = 'movement.completed.v1' \
        AND position('actedBy' IN data::text) > 0";
    assert_eq!(world.db.ask(told).trim(), "1");

    // Owner and helper see it; a person who may not see does not.
    let what = GetRequest {
        movement_id: paid.movement_id,
    };
    let own = world.admitted::<op::Get>(owner, None, key(world.next()));
    let own = own.unwrap();
    let mut ctx = world.context();
    let found = MovementApi::get(&world.engine, &mut ctx, &own, what.clone());
    let found = found.await.unwrap().details.movement.initiator.party_id;
    assert_eq!(found, Some(helper.party));
    for (right, sees) in [("help.view", true), ("help.pay", false), ("view", false)] {
        let call = scene.call::<op::Get>(&[right], None, world.next()).unwrap();
        let mut ctx = world.context();
        let found = MovementApi::get(&world.engine, &mut ctx, &call, what.clone()).await;
        assert_eq!(found.is_ok(), sees, "{right}");
    }
}

// Verifies: PTY-121, PTY-123, PTY-125, PTY-126.
#[tokio::test(flavor = "multi_thread")]
async fn a_helper_pays_only_what_the_owner_has_opened() {
    let scene = Scene::new(50_000).await;
    let (world, owner, helper) = (&scene.world, &scene.owner, &scene.helper);
    let third = scene.third.wallet;
    let wallet = owner.wallet;
    // Without a right to pay there is no offer, whatever else the person may do.
    for rights in [&["help.view"][..], &["view", "manage"]] {
        let refused = scene.quote_as(rights, (P2P, wallet, endpoint_of(third)), 1_000);
        let refused = refused.await;
        let wanted = MovementError::TypeNotAvailable;
        assert!(
            matches!(&refused, Err(Fault::Refused(error)) if *error == wanted),
            "{refused:?}"
        );
    }
    // Money that changes its form or leaves to an account whose holder nobody can tell.
    let second = world
        .wallet(owner.party, wallets::WalletPurpose::Extra)
        .await;
    let account = world.payee(owner);
    let outside = endpoint(MovementEndpointKind::ExternalAccount, &account.to_string());
    let orders = [
        ("own_transfer", endpoint_of(second)),
        ("bank_transfer_out", outside),
    ];
    for (kind, to) in orders {
        let refused = scene.quote_as(&PAYS, (kind, wallet, to), 1_000).await;
        assert!(not_theirs(&refused), "{kind} {refused:?}");
    }
    // The own wallet of the helper is not open for the money of the owner, nor the other way.
    let from_own = (P2P, helper.wallet, endpoint_of(third));
    assert!(scene.quote_as(&PAYS, from_own, 1_000).await.is_err());

    // To the helper, and to somebody for whom the helper holds a role.
    let mine = scene.quote(helper.wallet, 1_000).await;
    assert!(not_theirs(&mine), "{mine:?}");
    scene.allow(true, 50_000, &[], &[named(scene.third.party)]);
    assert!(not_theirs(&scene.quote(third, 1_000).await));
    // Unless the owner has named exactly this payee.
    scene.allow(false, 50_000, &[named(helper.party)], &[]);
    let offer = scene.quote(helper.wallet, 1_000).await.unwrap();
    assert!(not_theirs(&scene.quote(third, 1_000).await));
    // An offer of one relation is not paid under another one, and not without any.
    scene.allow(true, 50_000, &[named(helper.party)], &[]);
    assert!(not_theirs(&scene.submit(&offer, world.next()).await));
    *scene.parties.help.lock().unwrap() = None;
    let ended = scene.submit(&offer, world.next()).await;
    assert!(
        matches!(ended, Err(Fault::General(GeneralError::NotAllowed))),
        "{ended:?}"
    );
    let none = scene.quote(third, 1_000).await;
    assert!(matches!(
        none,
        Err(Fault::General(GeneralError::NotAllowed))
    ));
    let moved = "SELECT count(*) FROM movement.movement";
    assert_eq!(world.db.ask(moved).trim(), "0");
}

// Verifies: PTY-127.
#[tokio::test(flavor = "multi_thread")]
async fn the_sum_of_a_month_holds_when_payments_arrive_at_once() {
    let scene = Scene::new(30_000).await;
    let (world, third) = (&scene.world, scene.third.wallet);
    assert!(not_theirs(&scene.quote(third, 29_900).await));
    let mut offers = Vec::new();
    for units in [10_000, 10_001, 10_002, 10_003, 10_004] {
        offers.push(scene.quote(third, units).await.unwrap());
    }
    let pay = |nth: usize| scene.submit(&offers[nth], 9_000 + u32::try_from(nth).unwrap());
    let all: [Result<Movement, Fault>; 5] =
        tokio::join!(pay(0), pay(1), pay(2), pay(3), pay(4)).into();
    let done = all.iter().filter(|one| one.is_ok()).count();
    assert_eq!(done, 2, "{all:?}");
    assert_eq!(all.iter().filter(|one| not_theirs(one)).count(), 3);
    let stored =
        "SELECT count(*), count(*) FILTER (WHERE state = 'completed') FROM movement.movement";
    assert_eq!(world.db.ask(stored).trim(), "2|2");
    let taken: i64 = scene.taken().parse().unwrap();
    assert!((21_150..=30_000).contains(&taken), "{taken}");

    // A payment that is stored and refused gives its part back, and only its own.
    let small = scene.quote(third, 5_000).await.unwrap();
    let rules = world.outside.rules.lock().unwrap().remove(P2P).unwrap();
    let refused = scene.submit(&small, world.next()).await.unwrap();
    assert_eq!(refused.state, MovementState::Refused);
    assert_eq!(scene.taken(), taken.to_string());
    world.outside.rules.lock().unwrap().insert(P2P, rules);

    // The next month begins with nothing, an own payment of the owner never counts.
    world.pay(&scene.owner, third, 20_000).await;
    assert_eq!(scene.taken(), taken.to_string());
    let april = Instant::parse("2026-04-02T09:00:00.000Z").unwrap();
    world.clock.set(april);
    world.turn_day("2026-04-02").await;
    let next = scene.quote(third, 10_000).await.unwrap();
    let next = scene.submit(&next, world.next()).await.unwrap();
    assert_eq!(next.state, MovementState::Completed);
    assert_eq!(scene.taken(), taken.to_string());
}

// Verifies: PTY-127.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_lets_no_payment_of_a_helper_pass_uncounted() {
    let scene = Scene::new(50_000).await;
    let world = &scene.world;
    let offer = scene.quote(scene.third.wallet, 10_000).await.unwrap();
    let paid = scene.submit(&offer, world.next()).await.unwrap();
    let id = uuid(paid.movement_id.to_bytes());
    let as_engine = |sql: &str| world.db.psql("engine", &["SET ROLE movement_write", sql]);
    for sql in [
        "INSERT INTO movement.helped (movement_id, relation_id, person, month, units) SELECT \
            movement_id, relation_id, person, month, 1 FROM movement.helped",
        "UPDATE movement.helped SET units = 1",
        "DELETE FROM movement.helped",
        "DELETE FROM movement.quote_helper",
    ] {
        let refused = as_engine(sql).unwrap_err();
        assert!(refused.contains("permission denied"), "{sql}: {refused}");
    }
    // The owner of the tables changes nothing either, and a movement of such an offer without
    // its entry is refused at the end of the transaction.
    assert!(
        world
            .db
            .psql("postgres", &["DELETE FROM movement.helped"])
            .is_err()
    );
    let second = scene.quote(scene.third.wallet, 10_000).await.unwrap();
    let copy = format!(
        "INSERT INTO movement.movement SELECT (jsonb_populate_record(m, jsonb_build_object(\
            'id', gen_random_uuid(), 'reference', 'AB12CD34EF', 'state', 'received', \
            'idempotency_key', gen_random_uuid(), 'approval_id', gen_random_uuid(), \
            'final_ms', NULL, 'cause_id', NULL, 'hold_id', NULL, 'reason', NULL, 'quote_id', q.id, \
            'approval_hash', q.content_hash))).* \
            FROM movement.movement AS m, movement.quote AS q WHERE m.id = '{id}' AND q.id = '{}'",
        uuid(second.quote_id.to_bytes())
    );
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let refused = world
        .db
        .psql("postgres", &["BEGIN", cause, &copy, "COMMIT"]);
    let refused = refused.unwrap_err();
    assert!(refused.contains("is not counted"), "{refused}");
}

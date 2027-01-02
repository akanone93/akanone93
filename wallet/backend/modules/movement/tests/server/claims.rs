// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money for a phone number without a wallet: reserved, then claimed, ended or cancelled, and
//! never two of these.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use kit_contract::EntityRef;
use kit_db::{DbError, Tx, Work};
use kit_ids::{Instant, MovementId, OutsideAccountId, PartyId, WalletId};
use movement::{
    Claims, DecideApprovalRequest, Fault, Gone, Movement, MovementAmountMode, MovementDecision,
    MovementEndpoint, MovementEndpointKind, MovementError, MovementQuote, MovementState,
    MovementWaiting, Payee, QuoteRequest, op,
};

use crate::sea::uuid;
use crate::world::{Person, World, code, key, money};

/// Who has the number now, as `transfers` would say.
#[derive(Default)]
pub(crate) struct Phones(
    Mutex<BTreeSet<PartyId>>,
    /// What is offered to whom, into which wallet.
    pub(crate) Mutex<Vec<(PartyId, MovementId, WalletId)>>,
);

impl Claims for Phones {
    fn claimant<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: MovementId,
        _: OutsideAccountId,
        person: PartyId,
    ) -> Work<'t, bool, DbError> {
        let has = self.0.lock().unwrap().contains(&person);
        Box::pin(async move { Ok(has) })
    }

    fn offered<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        person: PartyId,
    ) -> Work<'t, Vec<(MovementId, WalletId)>, DbError> {
        let all = self.1.lock().unwrap();
        let own = all.iter().filter(|one| one.0 == person);
        let own = own.map(|one| (one.1, one.2)).collect();
        Box::pin(async move { Ok(own) })
    }
}

pub(crate) struct Sent {
    pub(crate) world: World,
    pub(crate) phones: Arc<Phones>,
    pub(crate) alice: Person,
}

pub(crate) async fn sent() -> Sent {
    let mut world = World::new().await;
    let phones = Arc::new(Phones::default());
    world.engine = world.engine.clone().with_claims(phones.clone());
    let alice = world.person(1_000_000).await;
    Sent {
        world,
        phones,
        alice,
    }
}

impl Sent {
    pub(crate) async fn quote(&self, units: i64, number: &str) -> Result<MovementQuote, Fault> {
        let world = &self.world;
        let to = OutsideAccountId::new(&*world.clock, &*world.random);
        let payee = Payee {
            account: number.to_owned(),
            name: "Kebede".to_owned(),
        };
        let owned = (self.alice.party, payee);
        let payees = &world.outside.sea.payees;
        payees.lock().unwrap().insert(to.to_bytes(), owned);
        let endpoint = |kind, reference: String| MovementEndpoint {
            kind,
            reference: Some(EntityRef::parse(&reference).unwrap()),
            account_id: None,
            account_code: None,
        };
        let request = QuoteRequest {
            movement_type: code("claim_transfer"),
            source: endpoint(MovementEndpointKind::Wallet, self.alice.wallet.to_string()),
            destination: endpoint(MovementEndpointKind::Alias, to.to_string()),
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
        let of_key = key(world.next());
        let admitted = world
            .admitted::<op::Quote>(&self.alice, None, of_key)
            .unwrap();
        let mut context = world.context();
        let quoted = world.engine.quote(&mut context, &admitted, request).await?;
        Ok(quoted.quote)
    }

    pub(crate) async fn waits(&self, units: i64) -> Movement {
        let quote = self.quote(units, "+999911000001").await.unwrap();
        let of_key = key(self.world.next());
        let submitted = self.world.submit(&self.alice, &quote, of_key, true).await;
        submitted.unwrap()
    }

    /// Somebody who has the number.
    pub(crate) async fn claimant(&self) -> Person {
        let person = self.world.person(0).await;
        self.phones.0.lock().unwrap().insert(person.party);
        person
    }

    /// The claim with an approval of this wallet and this amount, written by the database.
    pub(crate) async fn claim(
        &self,
        who: &Person,
        of: &Movement,
        (wallet, shown): (WalletId, WalletId),
        units: i64,
    ) -> Result<Movement, Fault> {
        let world = &self.world;
        let facts = world.outside.wallets.lock().unwrap()[&shown.to_bytes()].clone();
        let id = uuid(of.movement_id);
        let until = world.number(&format!(
            "SELECT until_ms FROM movement.claim WHERE movement_id = '{id}'"
        ));
        let until = Instant::from_unix_millis(until).unwrap();
        let amount = format!("{} ETB", money(units).to_decimal_text());
        let row = |key: &str, kind: &str, value: &str| {
            let value = value.replace('"', "\\\"");
            format!("{{\"key\":\"{key}\",\"type\":\"{kind}\",\"value\":\"{value}\"}}")
        };
        let rows = [
            row("amount", "amount", &amount),
            row("to_account", "account", &facts.number),
            row("to_name", "name", &facts.name),
            row("name_check", "code", "not_checked"),
            row("charges", "amount", "0.00 ETB"),
            row("total", "amount", &amount),
        ];
        let signed = format!(
            "{{\"act\":\"payment_claim\",\"ref\":\"{}\",\"rows\":[{}],\"until\":\"{until}\",\"v\":\"1\"}}",
            of.movement_id,
            rows.join(",")
        );
        let hash = world.db.ask(&format!(
            "SELECT encode(sha256(convert_to('{signed}', 'UTF8')), 'hex')"
        ));
        let hash = kit_contract::Hash::parse(hash.trim()).unwrap();
        let approval = Some((&hash, "payment_claim"));
        let of_key = key(world.next());
        let admitted = world
            .admitted::<op::DecideApproval>(who, approval, of_key)
            .unwrap();
        let request = DecideApprovalRequest {
            waiting: MovementWaiting::MovementId(of.movement_id),
            decision: MovementDecision::Claim,
            evidence: Vec::new(),
            wallet_id: Some(wallet),
        };
        let mut context = world.context();
        let answer = world
            .engine
            .decide_approval(&mut context, &admitted, request)
            .await?;
        Ok(answer.movement.unwrap())
    }

    pub(crate) async fn take(
        &self,
        who: &Person,
        of: &Movement,
        units: i64,
    ) -> Result<Movement, Fault> {
        self.claim(who, of, (who.wallet, who.wallet), units).await
    }

    pub(crate) async fn cancel(&self, of: &Movement) -> Result<Movement, Fault> {
        crate::cancel::cancel(&self.world, &self.alice, of).await
    }

    pub(crate) fn journals(&self, of: &Movement) -> i64 {
        let id = uuid(of.movement_id);
        let asked = format!("SELECT count(*) FROM ledger.journal WHERE movement_id = '{id}'");
        self.world.number(&asked)
    }
}

// Verifies: MOV-100, TRF-024. Reserved with its journal when it starts to wait; the claimant (I).
// takes the whole amount once.
#[tokio::test(flavor = "multi_thread")]
async fn money_for_a_number_is_reserved_and_claimed_once() {
    let sent = sent().await;
    let world = &sent.world;
    let quote = sent.quote(30_000, "+999911000001").await.unwrap();
    let shown = quote.content.as_ref().unwrap();
    assert_eq!(shown.act.as_str(), "payment_send");
    assert_eq!(shown.rows[1].r#type.as_str(), "phone");
    let named = sent.quote(30_000, "BANKXXAA 1000123456789").await;
    assert!(named.is_err());
    let total = quote.total.minor_units();
    let of_key = key(world.next());
    let waits = world.submit(&sent.alice, &quote, of_key, true).await;
    let waits = waits.unwrap();
    assert_eq!(waits.state, MovementState::AwaitingApproval);
    assert_eq!(world.available(sent.alice.wallet).await, 1_000_000 - total);
    assert_eq!(sent.journals(&waits), 1);
    // The job of the second person leaves it alone, long after the quote.
    world.at("2026-03-12T09:00:00.000Z");
    world.turn_day("2026-03-12").await;
    world.work().await;
    assert_eq!(world.state_of(&waits), "awaiting_approval");
    let bob = sent.claimant().await;
    let taken = sent.take(&bob, &waits, 30_000).await.unwrap();
    assert_eq!(taken.state, MovementState::Completed);
    assert_eq!(taken.total, None);
    assert_eq!(world.available(bob.wallet).await, 30_000);
    assert_eq!(sent.journals(&waits), 2);
    assert!(sent.take(&bob, &waits, 30_000).await.is_err());
    let eve = world.person(0).await;
    let posing = sent
        .claim(&eve, &waits, (bob.wallet, bob.wallet), 30_000)
        .await;
    assert!(matches!(posing, Err(Fault::General(_))), "{posing:?}");
    assert!(sent.cancel(&waits).await.is_err());
    assert_eq!(world.available(bob.wallet).await, 30_000);
    assert_eq!(world.available(sent.alice.wallet).await, 1_000_000 - total);
}

// Verifies: TRF-024, MOV-102. Who may not claim: the sender, another number, a number that has (S).
// changed its owner, other content, another wallet, too late.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_holder_of_the_number_claims_exactly_what_they_approve() {
    let sent = sent().await;
    let world = &sent.world;
    let waits = sent.waits(30_000).await;
    let bob = sent.claimant().await;
    let eve = world.person(0).await;
    sent.phones.0.lock().unwrap().insert(sent.alice.party);
    assert!(sent.take(&sent.alice, &waits, 30_000).await.is_err());
    let stranger = sent.take(&eve, &waits, 30_000).await;
    assert!(matches!(stranger, Err(Fault::General(_))), "{stranger:?}");
    for (wallets, units) in [
        ((bob.wallet, bob.wallet), 30_001),
        ((bob.wallet, eve.wallet), 30_000),
        ((eve.wallet, eve.wallet), 30_000),
    ] {
        assert!(sent.claim(&bob, &waits, wallets, units).await.is_err());
    }
    sent.phones.0.lock().unwrap().remove(&bob.party);
    assert!(sent.take(&bob, &waits, 30_000).await.is_err());
    sent.phones.0.lock().unwrap().insert(bob.party);
    world.at("2026-03-17T09:00:00.000Z");
    world.turn_day("2026-03-17").await;
    let late = sent.take(&bob, &waits, 30_000).await;
    assert!(matches!(
        late,
        Err(Fault::Refused(MovementError::ApprovalInvalid))
    ));
    assert_eq!(world.state_of(&waits), "awaiting_approval");
    assert_eq!(sent.journals(&waits), 1);
    assert_eq!(world.available(bob.wallet).await, 0);
}

// Verifies: MOV-102, TRF-025. The end of the lifetime and a cancellation mirror the journal (I).
#[tokio::test(flavor = "multi_thread")]
async fn an_end_or_a_cancellation_mirrors_the_reservation_once() {
    let sent = sent().await;
    let world = &sent.world;
    let (first, second) = (sent.waits(30_000).await, sent.waits(20_000).await);
    let bob = sent.claimant().await;
    let cancelled = sent.cancel(&first).await.unwrap();
    assert_eq!(cancelled.state, MovementState::Cancelled);
    assert_eq!(
        sent.cancel(&first).await.unwrap().state,
        MovementState::Cancelled
    );
    assert!(sent.take(&bob, &first, 30_000).await.is_err());
    world.at("2026-03-18T09:00:00.000Z");
    world.turn_day("2026-03-18").await;
    world.work().await;
    world.work().await;
    assert_eq!(world.state_of(&second), "expired");
    assert!(sent.take(&bob, &second, 20_000).await.is_err());
    assert!(sent.cancel(&second).await.is_err());
    for of in [&first, &second] {
        assert_eq!(sent.journals(of), 2);
    }
    let kept = world.number(
        "SELECT coalesce(sum(CASE WHEN q.give_back THEN 0 ELSE m.total - m.amount END), 0) \
         FROM movement.movement AS m JOIN movement.claim AS q ON q.movement_id = m.id",
    );
    assert_eq!(world.available(sent.alice.wallet).await, 1_000_000 - kept);
    let held = "SELECT count(*) FROM pricing.reservations WHERE state <> 'released'";
    assert_eq!(world.number(held), 0);
}

// Verifies: MOV-102, TRF-026. Example: MOV-102/a. A claim, a second claimant and a (F).
// cancellation start together: exactly one takes effect.
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_and_a_cancellation_at_once_end_in_exactly_one() {
    let sent = sent().await;
    let world = &sent.world;
    let bob = sent.claimant().await;
    let carol = sent.claimant().await;
    let (mut claimed, mut returned) = (0, 0);
    for round in 0..6 {
        let waits = sent.waits(1_000 + round).await;
        let units = 1_000 + round;
        let before = world.available(sent.alice.wallet).await;
        let (a, b, c) = tokio::join!(
            sent.take(&bob, &waits, units),
            sent.take(&carol, &waits, units),
            async {
                if round % 2 == 0 {
                    sent.cancel(&waits).await
                } else {
                    Err(Fault::General(kit_errors::GeneralError::NotAllowed))
                }
            }
        );
        let won = [a.is_ok(), b.is_ok(), c.is_ok()];
        assert_eq!(
            won.iter().filter(|won| **won).count(),
            1,
            "{a:?} {b:?} {c:?}"
        );
        assert_eq!(sent.journals(&waits), 2);
        if c.is_ok() {
            returned += 1;
            assert!(world.available(sent.alice.wallet).await > before);
        } else {
            claimed += units;
            assert_eq!(world.available(sent.alice.wallet).await, before);
        }
    }
    let got = world.available(bob.wallet).await + world.available(carol.wallet).await;
    assert_eq!(got, claimed, "{returned}");
}

// Verifies: MOV-012, MOV-100. The program ends at each step of the three ways (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_a_claim_ends_in_one_booking() {
    let sent = sent().await;
    let world = &sent.world;
    let bob = sent.claimant().await;
    let mut got = 0;
    for nth in 1..=8 {
        let waits = sent.waits(1_000).await;
        world.engine.stop_at(nth);
        let first = if nth % 2 == 0 {
            sent.take(&bob, &waits, 1_000).await
        } else {
            sent.cancel(&waits).await
        };
        world.engine.stop_at(0);
        if first.is_err() && world.state_of(&waits) == "awaiting_approval" {
            assert_eq!(sent.journals(&waits), 1, "{nth}");
            if nth % 2 == 0 {
                sent.take(&bob, &waits, 1_000).await.unwrap();
            } else {
                sent.cancel(&waits).await.unwrap();
            }
        }
        assert_eq!(sent.journals(&waits), 2, "{nth}");
        got += if nth % 2 == 0 { 1_000 } else { 0 };
    }
    assert_eq!(world.available(bob.wallet).await, got);
}

// Verifies: MOV-016, MOV-102. Plain SQL of the role cannot end a waiting claim or write who (S).
// claimed it.
#[tokio::test(flavor = "multi_thread")]
async fn no_sql_of_the_role_ends_a_claim_without_its_journal() {
    let sent = sent().await;
    let world = &sent.world;
    let waits = sent.waits(30_000).await;
    let id = uuid(waits.movement_id);
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let by_hand = |changes: &[&str]| {
        let mut all = vec!["BEGIN", cause, "SET ROLE movement_write"];
        all.extend_from_slice(changes);
        all.push("COMMIT");
        world.db.psql("engine", &all)
    };
    let step = |from: &str, to: &str, at: i64| {
        format!("SELECT movement.step('{id}', '{from}', '{to}', NULL, {at})")
    };
    for to in ["cancelled", "expired"] {
        let change = step("awaiting_approval", to, i64::MAX);
        assert!(by_hand(&[&change]).is_err(), "{to}");
    }
    let taken = format!(
        "SELECT movement.accept_claim('{id}', 'pty_01jv000000e00800000000000p', \
         gen_random_uuid(), gen_random_uuid(), sha256('x'), 1, gen_random_uuid(), \
         repeat('ab', 32), gen_random_uuid())"
    );
    let (checking, authorised, completed) = (
        step("awaiting_approval", "checking", 1),
        step("checking", "authorised", 1),
        step("authorised", "completed", 1),
    );
    let without = by_hand(&[&taken, &checking, &authorised, &completed]);
    assert!(without.unwrap_err().contains("claim"));
    for table in ["claim_quote", "claim", "claimed"] {
        let change = format!("DELETE FROM movement.{table}");
        let refused = by_hand(&[&change]).unwrap_err();
        assert!(refused.contains("permission"), "{table}: {refused}");
    }
    assert_eq!(world.state_of(&waits), "awaiting_approval");
}

// Verifies: IDN-054. A sender whose access has ended gives nothing away by a claim; the money
// comes back at the end of the lifetime.
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_of_a_sender_who_has_ended_is_refused() {
    let sent = sent().await;
    let world = &sent.world;
    let waits = sent.waits(30_000).await;
    let bob = sent.claimant().await;
    world.outside.end_of(Gone::Person(sent.alice.party));
    let refused = sent.take(&bob, &waits, 30_000).await;
    assert!(matches!(refused, Err(Fault::Ended(_))), "{refused:?}");
    assert_eq!(world.available(bob.wallet).await, 0);
    assert_eq!(sent.journals(&waits), 1);
    world.at("2026-03-18T09:00:00.000Z");
    world.turn_day("2026-03-18").await;
    world.work().await;
    assert_eq!(world.state_of(&waits), "expired");
}

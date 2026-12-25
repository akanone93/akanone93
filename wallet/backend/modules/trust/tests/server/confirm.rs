// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The typed function for `movement`, attacked: who confirms without being trusted, another
//! amount or payee, twice, late, after resigning, while stopped, and past the module by hand.
//! And what a guardian may choose for a ward.

#![allow(clippy::panic)]

use kit_contract::{
    ActingFor, Admitted, Call, Caller, Channel, Code, EntityRef, Halted, Hash, Principal, Refusal,
    Session,
};
use kit_contract::{Assurance, Device};
use kit_ids::{CellId, DeviceId, MovementId, SessionId};
use kit_money::{Currency, Money};
use trust::{Payment, TrustError, TrustFirstPayment, TrustRelation, TrustedRule, op};

use crate::calls::nothing;
use crate::database::assert_refused;
use crate::people::{first, of, scope};
use crate::world::{OTHER, OWNER, PERSON, Who, World, at, halted, key, party, person};

fn payment(number: u32, minor: i64, payee: &str) -> Payment {
    Payment {
        payer: party(PERSON),
        submitted_by: party(PERSON),
        movement: MovementId::parse(&format!("mov_01m8qedc00e00800000000{number:04}")).unwrap(),
        amount: Money::new(Currency::parse("ETB").unwrap(), minor),
        payee: payee.to_owned(),
        also: Vec::new(),
    }
}

fn code(refusal: Refusal<TrustError>) -> String {
    halted(Halted::from(refusal.pass()))
}

fn principal(who: Who) -> Principal {
    let admitted = person::<op::Resign>(who, key()).unwrap();
    admitted.principal().clone()
}

impl World {
    async fn rule(&self, payment: &Payment) -> Result<TrustedRule, String> {
        let mut ctx = self.context();
        let found = self.module.trusted_rule(&mut ctx, payment).await;
        found.map_err(code)
    }

    async fn confirms(&self, who: Who, payment: &Payment) -> Result<(), String> {
        let mut ctx = self.context();
        let principal = principal(who);
        let done = self.module.confirm_payment(&mut ctx, &principal, payment);
        done.await.map_err(code)
    }

    /// The owner with `OTHER` as trusted person from 10.00.
    async fn trusting(&self) -> TrustRelation {
        let made = self
            .invite(OWNER.plus(1), scope(OTHER, 1_000))
            .await
            .unwrap();
        self.answer(of(OTHER).approving(2), &made, true)
            .await
            .unwrap()
    }
}

// Verifies: TRS-032.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_trusted_person_confirms_exactly_this_payment_once() {
    let world = World::new().await;
    let shop = payment(1, 5_000, "account-1");
    assert_eq!(world.rule(&shop).await, Ok(TrustedRule::Free));
    world.trusting().await;
    let small = payment(2, 999, "account-1");
    assert_eq!(world.rule(&small).await, Ok(TrustedRule::Free));
    let mut abroad = payment(3, 1, "account-1");
    abroad.amount = Money::new(Currency::parse("XAF").unwrap(), 1);
    let waits = world.rule(&abroad).await.unwrap();
    assert!(matches!(waits, TrustedRule::Waits { .. }), "{waits:?}");
    let TrustedRule::Waits { trusted, until } = world.rule(&shop).await.unwrap() else {
        panic!("it waits")
    };
    assert_eq!(trusted, [party(OTHER)]);
    // The second question does not start the time anew.
    let again = world.rule(&shop).await;
    assert_eq!(again, Ok(TrustedRule::Waits { trusted, until }));

    let not_found = Err("WLT-0004".to_owned());
    assert_eq!(world.confirms(OWNER.plus(3), &shop).await, not_found);
    let stranger = of(crate::people::THIRD).approving(4);
    assert_eq!(world.confirms(stranger, &shop).await, not_found);
    let mut theirs = shop.clone();
    theirs.submitted_by = party(OTHER);
    let confirmer = of(OTHER).approving(5);
    assert_eq!(world.confirms(confirmer, &theirs).await, not_found);
    let none = Err("WLT-0012".to_owned());
    assert_eq!(world.confirms(of(OTHER), &shop).await, none);
    let more = payment(1, 5_001, "account-1");
    let changed = world.confirms(confirmer, &more).await;
    assert!(changed.is_err() && changed != not_found, "{changed:?}");
    let other_payee = payment(1, 5_000, "account-2");
    assert_eq!(world.confirms(confirmer, &other_payee).await, changed);
    assert_eq!(world.rule(&other_payee).await.map(drop), changed);

    world.confirms(confirmer, &shop).await.unwrap();
    world.confirms(confirmer, &shop).await.unwrap();
    assert_eq!(world.confirms(of(OTHER).approving(6), &shop).await, changed);
    let by = party(OTHER);
    assert_eq!(world.rule(&shop).await, Ok(TrustedRule::Confirmed { by }));
    // One approval confirms one payment.
    let second = payment(4, 5_000, "account-1");
    world.rule(&second).await.unwrap();
    assert_eq!(world.confirms(confirmer, &second).await, none);
}

// Verifies: TRS-032, TRS-035.
#[tokio::test(flavor = "multi_thread")]
async fn late_resigned_and_stopped_persons_confirm_nothing() {
    let world = World::new().await;
    let relation = world.trusting().await;
    let late = payment(1, 5_000, "account-1");
    world.rule(&late).await.unwrap();
    world.force(
        "payment_wait",
        "UPDATE trust.payment_wait SET asked_at = now() - interval '2 h',
             until_at = now() - interval '1 h'",
    );
    assert_eq!(world.rule(&late).await, Ok(TrustedRule::Expired));
    let refused = world.confirms(of(OTHER).approving(3), &late).await;
    assert!(refused.is_err(), "{refused:?}");

    let done = payment(2, 5_000, "account-1");
    let open = payment(3, 5_000, "account-1");
    world.rule(&done).await.unwrap();
    world.rule(&open).await.unwrap();
    world.confirms(of(OTHER).approving(4), &done).await.unwrap();
    world.resign(of(OTHER), &relation).await.unwrap();
    // The scope stays; nobody confirms, the payer waits with `approve+` (`TRS-035`).
    let wait = core::time::Duration::from_hours(4);
    for payment in [&done, &open] {
        assert_eq!(world.rule(payment).await, Ok(TrustedRule::Held { wait }));
    }
    let gone = world.confirms(of(OTHER).approving(5), &open).await;
    assert_eq!(gone, Err("WLT-0004".to_owned()));
}

// Verifies: TRS-032.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_trusted_person_and_a_write_by_hand_confirm_nothing() {
    let world = World::new().await;
    world.trusting().await;
    let shop = payment(1, 5_000, "account-1");
    world.rule(&shop).await.unwrap();
    world.set_as(of(OTHER), nothing()).await.unwrap();
    let stopped = world.confirms(of(OTHER).approving(3), &shop).await;
    assert_eq!(stopped, Err("WLT-0005".to_owned()));

    let confirm = |who: &str| {
        format!(
            "UPDATE trust.payment_wait SET confirmed_by = {who}, confirmed_at = now(),
                 approval_id = gen_random_uuid(),
                 relation_id = (SELECT relation_id FROM trust.trusted_person LIMIT 1)"
        )
    };
    assert_refused(
        &world,
        &confirm("party_id"),
        "WC003",
        "only a trusted person",
    );
    let stranger = confirm("gen_random_uuid()");
    assert_refused(&world, &stranger, "WC003", "only a trusted person");
    let longer = "UPDATE trust.payment_wait SET until_at = until_at + interval '1 h'";
    assert_refused(&world, longer, "WC003", "do not change");
    let born = "INSERT INTO trust.payment_wait (movement_id, party_id, content, until_at,
                    confirmed_by, relation_id, approval_id, confirmed_at)
                SELECT gen_random_uuid(), w.party_id, content, until_at, trusted_party_id,
                    t.relation_id, gen_random_uuid(), now()
                FROM trust.payment_wait AS w JOIN trust.trusted_person AS t ON t.party_id = w.party_id";
    assert_refused(&world, born, "WC003", "begins to wait unconfirmed");
}

/// A guardian of this ward, signed in on the own phone.
fn guardian(ward: &str) -> Admitted<op::SetProtection> {
    let session = SessionId::parse("ses_01m8qedc00e008000000000001").unwrap();
    let digest = Hash::parse(&"ab".repeat(32)).unwrap();
    let session = Session::proven(session, party(OTHER), digest);
    let principal = Principal::person(
        CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
        Channel::App,
        Caller::Customer,
        session,
        None,
    );
    let ward = EntityRef::parse(ward).unwrap();
    let right = ActingFor::proven(ward, [Code::parse("manage").unwrap()]);
    let phone = Device {
        id: DeviceId::parse("dev_01m8qedc00e008000000000002").unwrap(),
        assurance: Assurance::Al3,
    };
    let principal = principal.unwrap().acting(right).on_device(phone);
    let call = Call::new(principal, at("2030-01-01T00:00:00.000Z")).with_key(key());
    Admitted::check(&call).unwrap()
}

// Verifies: TRS-030, TRS-018.
#[tokio::test(flavor = "multi_thread")]
async fn a_guardian_protects_a_ward_more_and_never_less() {
    use trust::TrustApi as _;
    let world = World::new().await;
    for (choice, wanted) in [
        (first(TrustFirstPayment::Off, None), Ok(())),
        (first(TrustFirstPayment::AtOnce, None), Err("WLT-0005")),
        (first(TrustFirstPayment::Wait, Some("1 h")), Err("WLT-0005")),
    ] {
        let mut request = choice;
        request.party_id = Some(party(PERSON));
        let admitted = guardian(PERSON);
        let mut ctx = world.context();
        let done = world.module.set_protection(&mut ctx, &admitted, request);
        let done = done.await.map(drop).map_err(crate::world::halt);
        assert_eq!(done, wanted.map_err(str::to_owned));
    }
    let chosen = world.ask("SELECT first_payment FROM trust.choice");
    assert_eq!(chosen, "off");
}

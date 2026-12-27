// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `network_debit` under a mandate: its payee, its amount and one payment for each debit.

use kit_contract::{Base64, Confirmation, EntityRef, Module, Token};
use kit_ids::{MandateId, OutsideAccountId};
use movement::{
    Fault, MovementAmountMode, MovementEndpoint, MovementEndpointKind, MovementError,
    MovementMandateState, MovementMandateTerms, MovementMandateUse, MovementProof, MovementQuote,
    MovementRhythm, PutMandateRequest, QuoteRequest, SubmitRequest, op,
};

use crate::mandates::module;
use crate::pins::encode;
use crate::world::{Person, World, code, key, money};

fn outside(id: OutsideAccountId) -> MovementEndpoint {
    MovementEndpoint {
        kind: MovementEndpointKind::ExternalAccount,
        reference: Some(EntityRef::parse(&id.to_string()).unwrap()),
        account_id: None,
        account_code: None,
    }
}

/// A mandate of at most 5 000 units in favour of the saved payee, taken by `by`.
async fn mandate(
    world: &World,
    by: Module,
    payer: &Person,
    to: OutsideAccountId,
) -> Result<MandateId, Fault> {
    let id = MandateId::new(&*world.clock, &*world.random);
    let most = money(5_000).to_decimal_text();
    let text = format!(
        "{{\"act\":\"mandate\",\"ref\":\"{id}\",\"rows\":[\
         {{\"key\":\"to_account\",\"type\":\"account\",\"value\":\"BANKXXAA 1000123456789\"}},\
         {{\"key\":\"to_name\",\"type\":\"name\",\"value\":\"Abebe \\\"B\\\"\"}},\
         {{\"key\":\"most\",\"type\":\"amount\",\"value\":\"{most} ETB\"}},\
         {{\"key\":\"schedule\",\"type\":\"schedule\",\"value\":\"weekly;-;-\"}}],\
         \"until\":\"2026-03-10T09:05:00.000Z\",\"v\":\"1\"}}"
    );
    let base64 = |bytes: &[u8]| Base64::parse(&encode(bytes)).unwrap();
    let request = PutMandateRequest {
        mandate_id: id,
        party_id: payer.party,
        acting_for: None,
        terms: MovementMandateTerms {
            destination: outside(to),
            most: money(5_000),
            rhythm: MovementRhythm::Weekly,
            executions: None,
            last_day: None,
        },
        confirmation: Confirmation {
            method: kit_contract::ConfirmationMethod::Signature,
            content: base64(text.as_bytes()),
            shown: base64(b"{}"),
            challenge: base64(&[1; 32]),
            signature: None,
            key: Token::parse("key").unwrap(),
            device: Token::parse("device").unwrap(),
            pin_proof: None,
        },
        further_evidence: Vec::new(),
        second_person: None,
        replaces: None,
    };
    let admitted = module::<op::PutMandate>(world, by, Some((payer, &text)));
    let answer = world
        .engine
        .put_mandate(&mut world.context(), &admitted, request)
        .await?;
    assert_eq!(answer.mandate.state, MovementMandateState::Active);
    Ok(id)
}

fn asked(
    payer: &Person,
    to: OutsideAccountId,
    units: i64,
    reference: &str,
    mandate: Option<MandateId>,
) -> QuoteRequest {
    QuoteRequest {
        movement_type: code("network_debit"),
        source: MovementEndpoint {
            kind: MovementEndpointKind::Wallet,
            reference: Some(EntityRef::parse(&payer.wallet.to_string()).unwrap()),
            account_id: None,
            account_code: None,
        },
        destination: outside(to),
        amount_mode: MovementAmountMode::Send,
        amount: money(units),
        parts: Vec::new(),
        structured_reference: Some(code(reference)),
        second_person: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: mandate.map(|mandate_id| MovementMandateUse {
            mandate_id,
            execution: 1,
        }),
    }
}

async fn quote(world: &World, request: QuoteRequest) -> Result<MovementQuote, Fault> {
    let admitted = module::<op::Quote>(world, Module::Payments, None);
    let mut context = world.context();
    let answer = world.engine.quote(&mut context, &admitted, request).await?;
    Ok(answer.quote)
}

fn refused(answer: Result<impl std::fmt::Debug, Fault>, with: MovementError) {
    let wanted = format!("{:?}", Fault::from(with));
    assert_eq!(format!("{:?}", answer.unwrap_err()), wanted);
}

// Verifies: PMT-081.
// Example: PMT-081/a.
#[tokio::test]
async fn a_debit_pays_once_what_its_mandate_allows() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let (payee, other) = (world.payee(&alice), world.payee(&alice));
    let id = mandate(&world, Module::Payments, &alice, payee)
        .await
        .unwrap();
    let foreign = mandate(&world, Module::Transfers, &alice, payee).await;
    refused(foreign, MovementError::DestinationNotUsable);

    let too_much = quote(&world, asked(&alice, payee, 5_001, "d-1", Some(id))).await;
    refused(too_much, MovementError::MandateNotValid);
    let elsewhere = quote(&world, asked(&alice, other, 100, "d-1", Some(id))).await;
    refused(elsewhere, MovementError::MandateNotValid);
    let of_key = key(world.next());
    let person = world.admitted::<op::Quote>(&alice, None, of_key).unwrap();
    let request = asked(&alice, payee, 100, "d-1", None);
    let alone = world
        .engine
        .quote(&mut world.context(), &person, request)
        .await;
    refused(alone, MovementError::TypeNotAvailable);

    let quoted = quote(&world, asked(&alice, payee, 5_000, "d-1", Some(id)))
        .await
        .unwrap();
    let request = SubmitRequest {
        quote_id: quoted.quote_id,
        proofs: vec![MovementProof::Mandate(MovementMandateUse {
            mandate_id: id,
            execution: 1,
        })],
        confirm_duplicate: true,
        note_ref: None,
    };
    let admitted = module::<op::Submit>(&world, Module::Payments, None);
    let engine = &world.engine;
    let first = engine
        .submit(&mut world.context(), &admitted, request.clone())
        .await
        .unwrap();
    let again = engine
        .submit(&mut world.context(), &admitted, request)
        .await
        .unwrap();
    assert_eq!(first.movement.movement_id, again.movement.movement_id);
    let used = "SELECT count(*) FROM movement.debit_used WHERE reference = 'd-1'";
    assert_eq!(world.db.ask(used).trim(), "1");

    // A second mandate of the same payee does not pay the same debit again.
    let second = mandate(&world, Module::Payments, &alice, payee)
        .await
        .unwrap();
    let twice = quote(&world, asked(&alice, payee, 100, "d-1", Some(second))).await;
    refused(twice, MovementError::MandateNotValid);

    let forged = "INSERT INTO movement.debit_used (reference, movement_id, cause_id) \
        SELECT 'd-2', id, cause_id FROM movement.movement LIMIT 1";
    let answer = world
        .db
        .psql("engine", &["SET ROLE movement_write", forged]);
    assert!(answer.unwrap_err().contains("permission denied"));
}

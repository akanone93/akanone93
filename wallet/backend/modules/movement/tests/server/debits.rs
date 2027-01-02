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

pub(crate) fn outside(id: OutsideAccountId) -> MovementEndpoint {
    MovementEndpoint {
        kind: MovementEndpointKind::ExternalAccount,
        reference: Some(EntityRef::parse(&id.to_string()).unwrap()),
        account_id: None,
        account_code: None,
    }
}

/// A mandate of at most 5 000 units in favour of the saved payee, taken by `by`.
pub(crate) async fn mandate(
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
            program: None,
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

pub(crate) fn asked(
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
            order: None,
        }),
        counter: None,
        counter_receiver: None,
    }
}

pub(crate) async fn quote(world: &World, request: QuoteRequest) -> Result<MovementQuote, Fault> {
    let admitted = module::<op::Quote>(world, Module::Payments, None);
    let mut context = world.context();
    let answer = world.engine.quote(&mut context, &admitted, request).await?;
    Ok(answer.quote)
}

pub(crate) fn refused(answer: Result<impl std::fmt::Debug, Fault>, with: MovementError) {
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
    let foreign = mandate(&world, Module::Lending, &alice, payee).await;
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
            order: None,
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

/// The statements of the module's own role in one transaction that has a cause.
pub(crate) fn by_hand(world: &World, statements: &[&str]) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    // The cause is opened by the program; everything after it is the role of the module.
    let mut all = vec!["BEGIN", cause, "SET LOCAL ROLE movement_write"];
    all.extend_from_slice(statements);
    all.push("COMMIT");
    world.db.psql("engine", &all)
}

/// The quote that was made for the debit of this reference.
fn quoted_for(reference: &str) -> String {
    format!("(SELECT quote_id FROM movement.quote_debit WHERE reference = '{reference}')")
}

/// A debit written with plain SQL by the role of the module, up to `authorised`: the quote is a
/// copy of the one for `like`, with its own type, mandate and reference.
pub(crate) fn forged(
    world: &World,
    n: u8,
    like: &str,
    kind: &str,
    mandate_of: Option<&str>,
    reference: Option<&str>,
) -> Result<String, String> {
    let quote = format!("00000000-0000-4000-8000-0000000001{n:02}");
    let movement = format!("00000000-0000-4000-8000-0000000002{n:02}");
    let like = quoted_for(like);
    let mut statements = vec![format!(
        "SELECT movement.put_quote(ARRAY['{quote}', q.session_id, q.source, q.destination], \
             ARRAY['{kind}', q.party, q.device, q.channel, q.destination_party, q.currency, \
             q.approval_level, 'x'], ARRAY[q.definition_version, q.amount, q.received, q.total, \
             q.fee, q.tax, q.created_ms, q.expires_ms], q.charge_codes, q.charge_amounts, \
             q.charge_payers) FROM movement.quote AS q WHERE q.id = {like}"
    )];
    if let Some(of) = mandate_of {
        let of = quoted_for(of);
        statements.push(format!(
            "SELECT movement.bind_mandate('{quote}', (SELECT mandate_id FROM \
             movement.quote_mandate WHERE quote_id = {of}), 1)"
        ));
    }
    if let Some(reference) = reference {
        statements.push(format!(
            "INSERT INTO movement.quote_debit (quote_id, reference) \
             VALUES ('{quote}', '{reference}')"
        ));
    }
    statements.push(format!(
        "SELECT movement.receive('{movement}', 'forged-{n}', 'forger', gen_random_uuid(), q.id, \
         true, NULL, q.party, q.session_id, q.device, q.channel, gen_random_uuid(), \
         q.content_hash, true, q.created_ms, 0) FROM movement.quote AS q WHERE q.id = '{quote}'"
    ));
    statements.push(format!(
        "SELECT movement.step('{movement}', 'received', 'checking', NULL, 1)"
    ));
    statements.push(format!(
        "SELECT movement.use_mandate('{movement}', created_ms) FROM movement.quote \
         WHERE id = '{quote}'"
    ));
    statements.push(format!(
        "SELECT movement.step('{movement}', 'checking', 'authorised', NULL, 1)"
    ));
    let statements: Vec<&str> = statements.iter().map(String::as_str).collect();
    by_hand(world, &statements)
}

#[track_caller]
pub(crate) fn denied(answer: Result<String, String>, with: &str) {
    let said = answer.expect_err(with);
    assert!(said.contains(with), "{said}");
}

// Verifies: PMT-081.
#[tokio::test]
async fn the_database_refuses_a_forged_debit_and_a_forged_payee() {
    let world = World::new().await;
    let alice = world.person(1_000_000).await;
    let (payee, other) = (world.payee(&alice), world.payee(&alice));
    for (reference, to) in [
        ("g-0", payee),
        ("g-a", payee),
        ("g-b", other),
        ("g-c", payee),
    ] {
        let id = mandate(&world, Module::Payments, &alice, to).await.unwrap();
        let quoted = quote(&world, asked(&alice, to, 100, reference, Some(id)))
            .await
            .unwrap();
        if reference != "g-0" {
            continue;
        }
        // One debit is really paid, so that its reference is used.
        let request = SubmitRequest {
            quote_id: quoted.quote_id,
            proofs: vec![MovementProof::Mandate(MovementMandateUse {
                mandate_id: id,
                execution: 1,
                order: None,
            })],
            confirm_duplicate: true,
            note_ref: None,
        };
        let admitted = module::<op::Submit>(&world, Module::Payments, None);
        let engine = &world.engine;
        engine
            .submit(&mut world.context(), &admitted, request)
            .await
            .unwrap();
    }
    let debit = "network_debit";
    // The way itself is open, so each refusal below is of the one thing that differs.
    // The forgery passes every guard of a debit and stops only at commit, for want of money.
    let open = forged(&world, 1, "g-a", debit, Some("g-a"), Some("f-1"));
    denied(open, "the money is not reserved");

    let no_mandate = forged(&world, 2, "g-a", debit, None, Some("f-2"));
    denied(no_mandate, "a debit needs the mandate of its payee");
    let other_payee = forged(&world, 3, "g-a", debit, Some("g-b"), Some("f-3"));
    denied(other_payee, "the execution is not counted");
    let twice = forged(&world, 4, "g-a", debit, Some("g-a"), Some("g-0"));
    denied(twice, "debit_used_pkey");
    let unnamed = forged(&world, 5, "g-c", debit, Some("g-c"), None);
    denied(unnamed, "null value in column \"reference\"");
    let other_type = forged(&world, 6, "g-b", "bank_transfer_out", Some("g-b"), None);
    denied(other_type, "a debit needs the mandate of its payee");

    let as_module = |statement: &str| by_hand(&world, &[statement]);
    for write in [
        "UPDATE movement.debit_used SET reference = 'f-9'",
        "DELETE FROM movement.debit_used",
        "TRUNCATE movement.debit_used",
    ] {
        denied(as_module(write), "permission denied");
    }

    let put = |id: u8, owner: &str| {
        as_module(&format!(
            "SELECT movement.put_mandate(ARRAY['00000000-0000-4000-8000-0000000003{id:02}', \
             destination, gen_random_uuid(), NULL], ARRAY[party, '{owner}', destination_party, \
             currency, 'weekly', NULL], 5000, NULL, content_hash, 1) FROM movement.mandate LIMIT 1"
        ))
        .unwrap();
        as_module(&format!(
            "INSERT INTO movement.mandate_payee (mandate_id) VALUES \
             ('00000000-0000-4000-8000-0000000003{id:02}')"
        ))
    };
    put(1, "payments").unwrap();
    denied(put(2, "lending"), "not a mandate for a payee outside");
    let live = as_module(
        "INSERT INTO movement.mandate_payee (mandate_id) \
         SELECT id FROM movement.mandate WHERE state = 'active' LIMIT 1",
    );
    denied(live, "not a mandate for a payee outside");
}

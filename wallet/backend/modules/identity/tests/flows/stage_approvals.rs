// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of questions, approvals and payer codes for the checks of the interface.

use identity::{
    CreatePayerCodeRequest, IdentityPayerCodePurpose, IdentityPlanned, IdentityPlannedChange,
    PrepareApprovalRequest, RiskMoment, ScanWebCodeRequest, VerifyApprovalRequest, op,
};
use kit_contract::{Code, EntityRef, Token, Value};
use kit_money::{Currency, Money};

use crate::passkeys::base64 as standard;
use crate::phone::{row_id, unbase64};
use crate::stage::{
    APPROVAL, OLD_PHONE, PHONE, SESSION, Staged, add_phone, admitted_module, behind, binary,
    caller, encoded, object, real_evidence, real_sealed, sample_evidence, sample_id, sample_sealed,
    text,
};
use crate::stage_signin::name;
use crate::world::{PARTY, PhoneKey};

const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";

/// The situations of an approval.
pub(crate) async fn approvals(mut staged: Staged, given: &str, operation: &str) -> Staged {
    match given {
        "a new phone asks this one" => {
            asked(&staged);
            signed(&staged);
        }
        "a new phone asks this one and only the session is given" => asked(&staged),
        "a browser asks this phone" => browser_asks(&mut staged).await,
        "the phone has allowed the question of the browser" => {
            question(&staged, &["open", "granted"]);
        }
        "one of two proofs is there" => {
            question(&staged, &["open", "partial"]);
            let keys = (PhoneKey::new(), PhoneKey::new());
            let pass = keys.0.thumbprint();
            add_phone(
                &staged.world,
                OLD_PHONE,
                "Old phone",
                (&pass, &keys.0, &keys.1),
            );
        }
        "the content of a change is prepared"
        | "the confirmation was used by another request"
        | "the lifetime of the approval is over"
        | "the movement has not left yet"
        | "the movement is completed" => prepared(&mut staged, given).await,
        "the person has an active payer code" => payer_code(&mut staged).await,
        "the risk check holds the change" => {
            *staged.world.answers.question.lock().unwrap() = Some(RiskMoment::LimitChange);
            *staged.world.answers.risk.lock().unwrap() = Some("hold");
        }
        _ => {}
    }
    if operation == "PrepareApproval" {
        planned(&mut staged);
    }
    if operation == "RedeemPayerCode" {
        *staged.world.answers.evidence.lock().unwrap() =
            Some(b"evidence of the class code".to_vec());
    }
    staged
}

/// The change of the samples is one that the declarations of the tests know. The wallet of
/// somebody else is one that no part declares: that refusal is the declaring part's.
fn planned(staged: &mut Staged) {
    let other =
        encoded(br#"{"walletId":"wal_01m8qedc00e008000000000009","etag":"1","reasonCode":"wish"}"#);
    let change = |operation: &str, request: Value| {
        let fields = [("operation", text(operation)), ("request", request)];
        object(fields.map(|(name, value)| (name.to_owned(), value)))
    };
    staged.swaps.push((
        change("wallet.Close", other.clone()),
        change("wallet.Unknown", other),
    ));
    staged
        .swaps
        .push((text("wallet.Close"), text("agents.Submit")));
}

/// The question of a new phone, written by statements: no operation asks the old phone yet.
fn asked(staged: &Staged) {
    let id = sample_id("apr", 2);
    let (row, party) = (row_id(&id), row_id(PARTY));
    let session = row_id(&sample_id("ses", 2));
    staged.world.write(&format!(
        "INSERT INTO identity.session (id, channel, path, state, expires_at)
         VALUES ('{session}', 'app', 'new_device', 'starting', now() + interval '30 minutes');
         INSERT INTO identity.approval (id, reference, kind, subject, party_id, level,
             content, content_hash, session_id, expires_at)
         VALUES ('{row}', '{id}', 'change', 'identity.RegisterDevice', '{party}', 'approve',
             'content phone_add', sha256('content phone_add'), '{session}',
             now() + interval '2 minutes');
         INSERT INTO identity.approval_state (approval_id, state) VALUES ('{row}', 'open');
         INSERT INTO identity.question (approval_id, channel) VALUES ('{row}', 'app')"
    ));
}

/// This phone has signed the question, as `VerifyApproval` keeps it.
fn signed(staged: &Staged) {
    let (row, phone) = (row_id(&sample_id("apr", 2)), row_id(PHONE));
    staged.world.write(&format!(
        "INSERT INTO identity.approval_proof (approval_id, device_id, sealed)
         VALUES ('{row}', '{phone}', decode(repeat('01', 64), 'hex'))"
    ));
}

/// A browser whose code this phone has scanned.
async fn browser_asks(staged: &mut Staged) {
    let key = PhoneKey::new();
    let start = identity::IdentitySignInStart::Browser(identity::IdentityBrowserStart {
        public_key: standard(&key.public()),
    });
    let begun = staged.world.start(start).await;
    let request = ScanWebCodeRequest {
        code: begun.web_code.unwrap(),
    };
    let admitted = caller::<op::ScanWebCode>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let scanned = sign_in
        .scan_web_code(&mut context, &admitted, request)
        .await;
    let approval = scanned.unwrap().approval_id.to_string();
    name(staged, &sample_id("apr", 2), &approval);
    let real = staged
        .world
        .db
        .ask("SELECT number FROM identity.web_sign_in");
    let wrong = if real.trim() == "12" { "13" } else { "12" };
    staged.swaps.push((text("12"), text(wrong)));
}

/// A question of this session with these states, written by statements.
fn question(staged: &Staged, states: &[&str]) {
    let id = sample_id("apr", 1);
    let (row, party, session) = (row_id(&id), row_id(PARTY), row_id(SESSION));
    staged.world.write(&format!(
        "INSERT INTO identity.approval (id, reference, kind, subject, party_id, level,
             content, content_hash, session_id, expires_at)
         VALUES ('{row}', '{id}', 'change', 'wallet.Close', '{party}', 'approve',
             'content', sha256('content'), '{session}', now() + interval '2 minutes')"
    ));
    for state in states {
        staged.world.write(&format!(
            "INSERT INTO identity.approval_state (approval_id, state) VALUES ('{row}', '{state}')"
        ));
    }
}

/// A change whose content the person has been shown, and what follows from it.
async fn prepared(staged: &mut Staged, given: &str) {
    *staged.world.answers.evidence.lock().unwrap() = Some(b"evidence payment_send".to_vec());
    let request = PrepareApprovalRequest {
        planned: IdentityPlanned::Change(IdentityPlannedChange {
            operation: Code::parse("agents.Submit").unwrap(),
            request: binary(b"{}"),
        }),
    };
    let admitted = caller::<op::PrepareApproval>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let answer = sign_in
        .prepare_approval(&mut context, &admitted, request)
        .await;
    let answer = answer.unwrap();
    name(
        staged,
        &sample_id("apr", 1),
        &answer.approval_id.to_string(),
    );
    let asked_for = unbase64(answer.content.as_str());
    staged
        .swaps
        .push((encoded(b"content change"), text(answer.content.as_str())));
    let finger = real_evidence(&staged.approval_key, &asked_for);
    staged
        .swaps
        .push((sample_evidence("change"), finger.clone()));
    let sealed = real_sealed(&staged.phone_key, "change", &asked_for);
    staged.swaps.push((sample_sealed("change"), sealed));
    staged
        .swaps
        .push((text("wallet.Close"), text("agents.Submit")));
    match given {
        "the confirmation was used by another request" | "the movement has not left yet" => {
            verify(staged, &asked_for, &finger).await;
        }
        "the lifetime of the approval is over" => behind(
            &staged.world,
            "approval",
            "UPDATE identity.approval SET created_at = now() - interval '4 minutes',
             expires_at = now() - interval '1 minute'",
        ),
        "the movement is completed" => {
            verify(staged, &asked_for, &finger).await;
            let movement = kit_ids::MovementId::parse(MOVEMENT).unwrap();
            let mut context = staged.world.context();
            let closed = staged.world.sign_in.movement_closed(&mut context, movement);
            closed.await.unwrap();
        }
        _ => {}
    }
}

/// The approval is used by one request of the acting part.
async fn verify(staged: &Staged, asked_for: &[u8], evidence: &Value) {
    let request = VerifyApprovalRequest {
        operation: Code::parse("agents.Submit").unwrap(),
        action_key: kit_contract::UuidText::parse("00000000-0000-4000-8000-000000000101").unwrap(),
        party_id: kit_ids::PartyId::parse(PARTY).unwrap(),
        content: binary(asked_for),
        level: identity::IdentityLevel::Approve,
        confirmations: vec![identity::IdentityConfirmation::Evidence(binary(&unbase64(
            evidence.as_str().unwrap(),
        )))],
        approval_id: None,
        movement_id: Some(kit_ids::MovementId::parse(MOVEMENT).unwrap()),
    };
    let admitted = admitted_module::<op::VerifyApproval>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let done = sign_in
        .verify_approval(&mut context, &admitted, request)
        .await;
    done.unwrap();
}

/// A payer code that the person has made.
async fn payer_code(staged: &mut Staged) {
    let request = CreatePayerCodeRequest {
        purpose: IdentityPayerCodePurpose::CashOut,
        ceiling: Some(Money::new(Currency::parse("XAF").unwrap(), 1000)),
        receiver_id: Some(EntityRef::parse("agt_01m8qedc00e008000000000001").unwrap()),
    };
    let admitted = caller::<op::CreatePayerCode>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let made = sign_in
        .create_payer_code(&mut context, &admitted, request)
        .await;
    let digits: Token = made.unwrap().digits;
    name(staged, &sample_id("apr", 4), APPROVAL);
    staged.swaps.push((text("730194"), text(digits.as_str())));
    let other = if digits.as_str() == "000000" {
        "000001"
    } else {
        "000000"
    };
    staged.swaps.push((text("000000"), text(other)));
}

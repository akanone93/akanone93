// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the double of the PIN service answers to a new PIN: its statement over the second
//! entry, as the service would make it.

use kit_contract::Halt;
use kit_errors::{GeneralError, RecordId, UnknownCode, Unresolved};
use kit_ids::Clock as _;
use pin::{CheckPinRequest, CheckPinResponse, PinError, PinMaker, PinWay};
use pin::{SetPinRequest, SetPinResponse};
use proofs::{Algorithm, Common, Draft, Env, PinChannel, PinProof, PinPurpose, SignedBytes, Word};

use crate::phone::unbase64;
use crate::pin::text;
use crate::recovery_pin::{SetAnswer, Told};
use crate::world::{PhoneKey, cell};

fn statement(key: &PhoneKey, request: &CheckPinRequest, at_millis: u64) -> String {
    let PinMaker::Phone(maker) = &request.maker else {
        panic!("a phone made the entry");
    };
    let content = unbase64(request.envelope.content.as_str());
    let shown = unbase64(request.envelope.shown.as_str());
    let signed = SignedBytes::new(&cell(), &content, &shown);
    let at = |millis| proofs::Instant::from_millis(millis).unwrap();
    let common = Common {
        iss: Word::read("pin").unwrap(),
        aud: vec![Word::read("identity").unwrap()],
        cell: cell(),
        env: Env::Test,
        iat: at(at_millis),
        exp: at(at_millis + 300_000),
        jti: Word::read("proof-1").unwrap(),
    };
    let body = PinProof {
        subject: Word::read(&request.party_id.to_string()).unwrap(),
        purpose: PinPurpose::Approve,
        signed_hash: signed.hash(),
        channel: PinChannel::App,
        device: Word::read(&maker.device_id.to_string()).unwrap(),
        set_at: at(at_millis),
        set_by: proofs::PinWay::Recovered,
    };
    let header = Word::read("pin-1").unwrap();
    let draft = Draft::new(Algorithm::Es256, &header, &common, &body).unwrap();
    let signature = key.sign(draft.bytes());
    draft.sign(&signature).unwrap().as_str().to_owned()
}

/// The new PIN of the two entries.
pub(crate) fn set(told: &Told, request: SetPinRequest) -> Result<SetPinResponse, Halt<PinError>> {
    let answer = *told.set_answer.lock().unwrap();
    // A first PIN names no recovery.
    let first = request.approval_id.is_none();
    told.set.lock().unwrap().push(request);
    ended(answer)?;
    Ok(SetPinResponse {
        pin_set_at: kit_ids::Instant::from_unix_millis(1_800_000_000_000).unwrap(),
        pin_way: if first {
            PinWay::First
        } else {
            PinWay::Recovered
        },
        pin_proof: None,
    })
}

/// The confirmation of the keys of a new phone with the new PIN.
pub(crate) fn checked(
    told: &Told,
    key: &PhoneKey,
    request: CheckPinRequest,
) -> Result<CheckPinResponse, Halt<PinError>> {
    let answer = *told.check_answer.lock().unwrap();
    // A minute back: the clock of the program stands still in these tests.
    let millis = u64::try_from(kit_ids::SystemClock.now().unix_millis() - 60_000).unwrap();
    let proof = statement(key, &request, millis);
    told.checked.lock().unwrap().push(request);
    ended(answer)?;
    Ok(CheckPinResponse {
        pin_proof: text(proof.as_bytes()),
    })
}

fn ended(answer: SetAnswer) -> Result<(), Halt<PinError>> {
    match answer {
        SetAnswer::Done => Ok(()),
        SetAnswer::Refused => Err(GeneralError::ChangedMeanwhile.into()),
        SetAnswer::BadProof => Err(PinError::ProofInvalid.into()),
        SetAnswer::Unknown => {
            let record = RecordId::parse("crd_01kd2ta000ephs4d2pf28aqkff");
            let record = record.unwrap();
            Err(Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, record).into())
        }
    }
}

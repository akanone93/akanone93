// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sealed PIN as `identity` brings it to the PIN service, here the fake of that service.

use kit_contract::{Admitted, Base64, Call, Module, Principal, Refused, Token, UuidText};
use kit_errors::GeneralError;
use kit_ids::{CellId, Instant};
use movement::SealedPin;
use pin::{CheckPinRequest, PinApi, PinEnvelope, PinMaker, PinPhone, PinPurpose, op};

use crate::outside::Outside;
use crate::world::CELL;

/// The request that reaches the PIN service for this envelope. The test builds its script from
/// the same function, so the fake answers only for exactly this content.
pub(crate) fn request(sealed: &SealedPin<'_>) -> CheckPinRequest {
    let base64 = |text: &str| Base64::parse(&encode(text.as_bytes())).unwrap();
    CheckPinRequest {
        party_id: sealed.party,
        purpose: PinPurpose::Approve,
        maker: PinMaker::Phone(PinPhone {
            device_id: sealed.device,
            phone_key: Token::parse(sealed.phone_key).unwrap(),
        }),
        envelope: PinEnvelope {
            envelope: Base64::parse(sealed.envelope).unwrap(),
            content: base64(sealed.content),
            shown: base64(sealed.shown),
        },
        approval_id: None,
        proofs: Vec::new(),
    }
}

pub(crate) fn encode(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0; 4];
        word[1..=chunk.len()].copy_from_slice(chunk);
        let word = u32::from_be_bytes(word);
        for (place, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if place <= chunk.len() {
                let sign = usize::try_from((word >> shift) & 63).unwrap();
                out.push(char::from(SIGNS[sign]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub(crate) async fn check(outside: &Outside, sealed: SealedPin<'_>) -> Result<(), Refused> {
    let principal = Principal::module(
        CellId::parse(CELL).unwrap(),
        Module::Identity,
        Module::Identity.purposes()[0],
    )
    .unwrap();
    let key = UuidText::parse("0192f0c1-0000-4000-8000-0000000000ff").unwrap();
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline).with_key(key);
    let admitted: Admitted<op::CheckPin> = Admitted::check(&call)?;
    let request = request(&sealed);
    // No script: the service does not answer.
    let service = outside.pin_service.lock().unwrap().take();
    let Some(service) = service else {
        return Err(GeneralError::FeatureDisabled.into());
    };
    let answer = service.check_pin(&mut (), &admitted, request).await;
    *outside.pin_service.lock().unwrap() = Some(service);
    answer
        .map(|_| ())
        .map_err(|_| GeneralError::FeatureDisabled.into())
}

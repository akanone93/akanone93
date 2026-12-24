// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the double of the PIN service answers to a new PIN.

use kit_contract::Halt;
use kit_errors::GeneralError;
use pin::{PinError, PinWay, SetPinRequest, SetPinResponse};

use crate::recovery_pin::{SetAnswer, Told};
use crate::world::PhoneKey;

pub(crate) fn answered(
    told: &Told,
    _: &PhoneKey,
    request: SetPinRequest,
) -> Result<SetPinResponse, Halt<PinError>> {
    told.set.lock().unwrap().push(request);
    if *told.set_answer.lock().unwrap() != SetAnswer::Done {
        return Err(GeneralError::StoppedForSafety.into());
    }
    Ok(SetPinResponse {
        pin_set_at: kit_ids::Clock::now(&kit_ids::SystemClock),
        pin_way: PinWay::Recovered,
        pin_proof: None,
    })
}

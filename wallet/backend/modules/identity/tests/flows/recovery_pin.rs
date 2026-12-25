// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A double of the PIN service for recoveries: it notes what it is told and answers as set.

use std::sync::{Arc, Mutex};

use identity::Settings;
use kit_contract::{Admitted, Halt, NoStore, Refusal};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, Instant, PartyId};
use pin::{PinApi, PinError, SetPinRequest, SetPinResponse};

use crate::pin::pin_service;
use crate::world::{PhoneKey, World};

/// What `SetPin` answers.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SetAnswer {
    #[default]
    Done,
    Refused,
    Unknown,
    /// The proofs do not hold.
    BadProof,
}

/// What the service was told.
#[derive(Default)]
pub(crate) struct Told {
    pub(crate) opened: Mutex<Vec<ApprovalId>>,
    pub(crate) stopped: Mutex<Vec<ApprovalId>>,
    pub(crate) set: Mutex<Vec<SetPinRequest>>,
    pub(crate) expected: Mutex<Vec<(PartyId, Option<PartyId>)>>,
    pub(crate) set_answer: Mutex<SetAnswer>,
    pub(crate) checked: Mutex<Vec<pin::CheckPinRequest>>,
    pub(crate) check_answer: Mutex<SetAnswer>,
    /// While set, the service says nothing.
    pub(crate) silent: Mutex<bool>,
}

pub(crate) struct PinDouble {
    told: Arc<Told>,
    key: Arc<PhoneKey>,
}

/// A world with this double, its records and the key under which it signs.
pub(crate) struct Recovering {
    pub(crate) world: World<PinDouble>,
    pub(crate) told: Arc<Told>,
}

pub(crate) async fn recovering(settings: Settings) -> Recovering {
    let (key, keys) = pin_service();
    let (key, told) = (Arc::new(key), Arc::new(Told::default()));
    let double = || PinDouble {
        told: told.clone(),
        key: key.clone(),
    };
    let world = World::over(double(), keys.clone()).await;
    let world = world.rebuilt(double(), keys, settings);
    Recovering { world, told }
}

fn silence<E>() -> Refusal<E> {
    GeneralError::StoppedForSafety.into()
}

impl PinDouble {
    fn heard<E>(&self) -> Result<(), Refusal<E>> {
        if *self.told.silent.lock().unwrap() {
            return Err(silence());
        }
        Ok(())
    }
}

impl PinApi for PinDouble {
    type Store = NoStore;

    async fn get_number(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Transaction<'_>,
        _: &Admitted<pin::op::GetNumber>,
        _: pin::GetNumberRequest,
    ) -> Result<pin::GetNumberResponse, Refusal<PinError>> {
        Err(silence())
    }

    async fn check_pin(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Context,
        _: &Admitted<pin::op::CheckPin>,
        request: pin::CheckPinRequest,
    ) -> Result<pin::CheckPinResponse, Halt<PinError>> {
        crate::recovery_set::checked(&self.told, &self.key, request)
    }

    async fn set_pin(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Context,
        _: &Admitted<pin::op::SetPin>,
        request: SetPinRequest,
    ) -> Result<SetPinResponse, Halt<PinError>> {
        crate::recovery_set::set(&self.told, request)
    }

    async fn open_recovery(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Transaction<'_>,
        _: &Admitted<pin::op::OpenRecovery>,
        request: pin::OpenRecoveryRequest,
    ) -> Result<pin::OpenRecoveryResponse, Refusal<PinError>> {
        self.heard()?;
        self.told.opened.lock().unwrap().push(request.approval_id);
        let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
        Ok(pin::OpenRecoveryResponse {
            wait_until: Instant::from_unix_millis(now + 3_600_000).unwrap(),
        })
    }

    async fn stop_recovery(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Transaction<'_>,
        _: &Admitted<pin::op::StopRecovery>,
        request: pin::StopRecoveryRequest,
    ) -> Result<pin::StopRecoveryResponse, Refusal<PinError>> {
        self.heard()?;
        self.told.stopped.lock().unwrap().push(request.approval_id);
        Ok(pin::StopRecoveryResponse {
            approval_id: request.approval_id,
        })
    }

    async fn expect_person(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Transaction<'_>,
        _: &Admitted<pin::op::ExpectPerson>,
        request: pin::ExpectPersonRequest,
    ) -> Result<pin::ExpectPersonResponse, Refusal<PinError>> {
        self.heard()?;
        let noted = (request.party_id, request.guardian_id);
        self.told.expected.lock().unwrap().push(noted);
        Ok(pin::ExpectPersonResponse {
            party_id: request.party_id,
        })
    }

    async fn apply_entries(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Transaction<'_>,
        _: &Admitted<pin::op::ApplyEntries>,
        _: pin::ApplyEntriesRequest,
    ) -> Result<pin::ApplyEntriesResponse, Refusal<PinError>> {
        Err(silence())
    }

    async fn get_state(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Context,
        _: &Admitted<pin::op::GetState>,
        _: pin::GetStateRequest,
    ) -> Result<pin::GetStateResponse, Refusal<PinError>> {
        Err(silence())
    }

    async fn end_pin(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Transaction<'_>,
        _: &Admitted<pin::op::EndPin>,
        _: pin::EndPinRequest,
    ) -> Result<pin::EndPinResponse, Refusal<PinError>> {
        Err(silence())
    }

    async fn end_phone(
        &self,
        (): &mut <NoStore as kit_contract::Store>::Transaction<'_>,
        _: &Admitted<pin::op::EndPhone>,
        _: pin::EndPhoneRequest,
    ) -> Result<pin::EndPhoneResponse, Refusal<PinError>> {
        Err(silence())
    }
}

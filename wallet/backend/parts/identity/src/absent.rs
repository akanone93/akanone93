// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The parts that the sign-in asks and that are not reachable yet. Every port answers that it
//! does not know, so whatever needs one of them is refused.

use identity::{
    Declaration, IdentityPinState, IdentityRole, Outside, RiskQuestion, ServiceLevel, Sim,
    StopState, TokenClaims,
};
use kit_contract::{
    Admitted, EntityRef, Halt, NoStore, PersonalText, Refusal, SessionToken, Store,
};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, DeviceId, Instant, PartyId, StaffId};
use kit_program::orders::Orders;
use kit_program::signing::TokenKeys;
use pin::{PinApi, PinError};
use proofs::{Scope, Word as _};
use std::sync::Arc;

use crate::tokens;

pub(crate) struct NoPin;

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl PinApi for NoPin {
    type Store = NoStore;

    async fn get_number(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<pin::op::GetNumber>,
        _: pin::GetNumberRequest,
    ) -> Result<pin::GetNumberResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn check_pin(
        &self,
        (): &mut <NoStore as Store>::Context,
        _: &Admitted<pin::op::CheckPin>,
        _: pin::CheckPinRequest,
    ) -> Result<pin::CheckPinResponse, Halt<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn set_pin(
        &self,
        (): &mut <NoStore as Store>::Context,
        _: &Admitted<pin::op::SetPin>,
        _: pin::SetPinRequest,
    ) -> Result<pin::SetPinResponse, Halt<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn open_recovery(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<pin::op::OpenRecovery>,
        _: pin::OpenRecoveryRequest,
    ) -> Result<pin::OpenRecoveryResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn stop_recovery(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<pin::op::StopRecovery>,
        _: pin::StopRecoveryRequest,
    ) -> Result<pin::StopRecoveryResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn expect_person(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<pin::op::ExpectPerson>,
        _: pin::ExpectPersonRequest,
    ) -> Result<pin::ExpectPersonResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn apply_entries(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<pin::op::ApplyEntries>,
        _: pin::ApplyEntriesRequest,
    ) -> Result<pin::ApplyEntriesResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn get_state(
        &self,
        (): &mut <NoStore as Store>::Context,
        _: &Admitted<pin::op::GetState>,
        _: pin::GetStateRequest,
    ) -> Result<pin::GetStateResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn end_pin(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<pin::op::EndPin>,
        _: pin::EndPinRequest,
    ) -> Result<pin::EndPinResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }

    async fn end_phone(
        &self,
        (): &mut <NoStore as Store>::Transaction<'_>,
        _: &Admitted<pin::op::EndPhone>,
        _: pin::EndPhoneRequest,
    ) -> Result<pin::EndPhoneResponse, Refusal<PinError>> {
        Err(GeneralError::StoppedForSafety.into())
    }
}

/// Everything but the signing of tokens, which has its key.
pub(crate) struct NoOutside {
    /// Signs the session tokens.
    pub(crate) tokens: TokenKeys,
    /// The stop orders of the watch.
    pub(crate) orders: Arc<Orders>,
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Outside for NoOutside {
    async fn stops(&self, party: Option<PartyId>, key: Option<&str>) -> Option<StopState> {
        let level = match self.orders.level()? {
            proofs::ServiceLevel::Normal => ServiceLevel::Normal,
            proofs::ServiceLevel::Tightened => ServiceLevel::Tightened,
            proofs::ServiceLevel::Safe => ServiceLevel::Safe,
            proofs::ServiceLevel::ReadOnly => ServiceLevel::ReadOnly,
            proofs::ServiceLevel::Closed => ServiceLevel::Closed,
        };
        let mut scopes = vec!["module:identity".to_owned()];
        scopes.extend(party.map(|party| format!("party:{party}")));
        scopes.extend(key.map(|key| format!("key:{key}")));
        let mut stopped = false;
        for scope in scopes {
            // A scope that cannot be written is not known to be free.
            stopped |= self.orders.stopped(&Scope::read(&scope).ok()?)?;
        }
        Some(StopState { stopped, level })
    }

    async fn person_of(&self, _: &PersonalText) -> Option<PartyId> {
        None
    }

    async fn attested(&self, _: &[u8], _: &[u8]) -> Option<bool> {
        None
    }

    async fn face(&self, _: &PersonalText, _: &str) -> Option<Vec<u8>> {
        None
    }

    async fn pin_state(&self, _: PartyId) -> Option<IdentityPinState> {
        None
    }

    async fn sim(&self, _: &PersonalText) -> Option<Sim> {
        None
    }

    async fn send_code(&self, _: &PersonalText, _: &str) -> Option<()> {
        None
    }

    async fn decide(&self, _: &RiskQuestion) -> Option<String> {
        None
    }

    async fn token(&self, claims: &TokenClaims, signer: &str) -> Option<SessionToken> {
        tokens::token(&self.tokens, claims, signer)
    }

    async fn register_key(&self, _: PartyId, _: DeviceId, _: &[u8]) -> Option<bool> {
        None
    }

    async fn declared(&self, _: &str, _: &[u8], _: &proofs::Binding) -> Option<Declaration> {
        None
    }

    async fn end_key(&self, _: PartyId, _: DeviceId, _: &str) -> Option<bool> {
        None
    }

    async fn platform_device(&self, _: &[u8]) -> Option<String> {
        None
    }

    async fn check_right(&self, _: PartyId, _: IdentityRole, _: &EntityRef) -> Option<bool> {
        None
    }

    async fn receives(&self, _: &EntityRef) -> Option<bool> {
        None
    }

    async fn change_phone(&self, _: PartyId, _: &PersonalText, _: &str) -> Option<Instant> {
        None
    }

    async fn related_to(&self, _: StaffId, _: PartyId) -> Option<bool> {
        None
    }

    async fn masked_name(&self, _: PartyId) -> Option<PersonalText> {
        None
    }

    async fn approval_evidence(&self, _: ApprovalId) -> Option<Vec<u8>> {
        None
    }
}

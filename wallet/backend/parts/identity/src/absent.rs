// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ports of the sign-in. One that no program serves yet answers that it does not know, so
//! whatever needs it is refused.

use std::sync::Arc;

use identity::{
    Declaration, IdentityCodePurpose, IdentityPinState, IdentityRole, KeyEnrolment, Outside,
    RiskQuestion, ServiceLevel, Sim, StopState, Stopped, TokenClaims,
};
use kit_contract::{EntityRef, PersonalText, SessionToken};
use kit_ids::{ApprovalId, Clock as _, DeviceId, Instant, PartyId, StaffId, SystemClock};
use kit_program::orders::{Held, Orders};
use kit_program::signing::TokenKeys;
use proofs::{Scope, Word as _};

use crate::remote::Peers;
use crate::sim::{self, SimCheck};
use crate::sms::SendKeys;
use crate::tokens;

/// What the watch has ordered for this person and key; nothing while that is not known, also
/// for a key whose scope cannot be written. The wider scopes of this program are asked at its
/// door.
fn stops(orders: &Orders, party: Option<PartyId>, key: Option<&str>) -> Option<StopState> {
    let level = match orders.level()? {
        proofs::ServiceLevel::Normal => ServiceLevel::Normal,
        proofs::ServiceLevel::Tightened => ServiceLevel::Tightened,
        proofs::ServiceLevel::Safe => ServiceLevel::Safe,
        proofs::ServiceLevel::ReadOnly => ServiceLevel::ReadOnly,
        proofs::ServiceLevel::Closed => ServiceLevel::Closed,
    };
    let mut stopped = Stopped::No;
    if let Some(party) = party {
        stopped = match orders.held(&Scope::read(&format!("party:{party}")).ok()?)? {
            Held::No => Stopped::No,
            Held::Own => Stopped::Own,
            Held::Full => Stopped::Full,
        };
    }
    // A stopped key is held in full, whatever the reason.
    if let Some(key) = key
        && orders.stopped(&Scope::read(&format!("key:{key}")).ok()?)?
    {
        stopped = Stopped::Full;
    }
    Some(StopState { stopped, level })
}

/// The signing of tokens, which has its key, the stop orders of the watch and the other
/// programs; what no program serves yet is absent.
pub(crate) struct Ports(
    pub(crate) TokenKeys,
    pub(crate) Arc<Orders>,
    pub(crate) Peers,
    pub(crate) SendKeys,
    pub(crate) Option<SimCheck>,
);

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a refusing port awaits nothing"
)]
impl Outside for Ports {
    async fn stops(&self, party: Option<PartyId>, key: Option<&str>) -> Option<StopState> {
        stops(&self.1, party, key)
    }

    async fn person_of(&self, phone: &PersonalText) -> Option<PartyId> {
        self.2.person_of(phone).await
    }

    async fn attested(&self, _: &[u8], _: &[u8]) -> Option<bool> {
        None
    }

    async fn face(&self, _: &PersonalText, _: &str) -> Option<Vec<u8>> {
        None
    }

    async fn pin_state(&self, party: PartyId) -> Option<IdentityPinState> {
        Some(match self.2.pin_state(party).await? {
            pin::PinState::NotSet => IdentityPinState::NotSet,
            pin::PinState::Active => IdentityPinState::Active,
            pin::PinState::Waiting => IdentityPinState::Waiting,
            pin::PinState::Locked => IdentityPinState::Locked,
            pin::PinState::Ended => return None,
        })
    }

    async fn sim(&self, phone: &PersonalText) -> Option<Sim> {
        let (body, key) = self.4.as_ref()?.request(phone)?;
        let answer = self.2.call_direct(&body, &key).await?;
        sim::read(&answer, SystemClock.now())
    }

    async fn send_code(
        &self,
        phone: &PersonalText,
        code: &str,
        purpose: IdentityCodePurpose,
    ) -> Option<()> {
        let (body, key) = self.3.request(phone, code, purpose)?;
        self.2.send_code(&body, &key).await
    }

    async fn decide(&self, _: &RiskQuestion) -> Option<String> {
        None
    }

    async fn token(&self, claims: &TokenClaims, signer: &str) -> Option<SessionToken> {
        tokens::token(&self.0, claims, signer)
    }

    async fn register_key(
        &self,
        party: PartyId,
        _: DeviceId,
        enrolment: &KeyEnrolment,
    ) -> Option<bool> {
        self.2.register_key(party, enrolment).await
    }

    async fn declared(&self, _: &str, _: &[u8], _: &proofs::Binding) -> Option<Declaration> {
        None
    }

    async fn end_key(&self, _: PartyId, _: DeviceId, thumbprint: &str) -> Option<bool> {
        self.2.end_key(thumbprint).await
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

    async fn change_phone(
        &self,
        party: PartyId,
        number: &PersonalText,
        key: &str,
    ) -> Option<Instant> {
        self.2.change_phone(party, number, key).await
    }

    async fn related_to(&self, _: StaffId, _: PartyId) -> Option<bool> {
        None
    }

    async fn masked_name(&self, party: PartyId) -> Option<PersonalText> {
        self.2.masked_name(party).await
    }

    async fn approval_evidence(&self, _: ApprovalId) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: IDN-124.
    #[test]
    fn before_the_watch_has_answered_the_stops_are_not_known() {
        let home = kit_request::Home {
            cell: kit_ids::CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
            env: proofs::Env::Test,
            part: kit_request::Part::Shared("pin"),
        };
        let orders = Orders::new(home, std::path::Path::new("/nonexistent"));
        assert!(stops(&orders, None, Some("abc")).is_none());
    }
}

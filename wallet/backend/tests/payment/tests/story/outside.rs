// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stand-ins. Allowed by the order: the hardware of the phone and the sender of messages.
//! Beyond those, for parts that are not built or not part of this story: the SIM check of the
//! operator, the face check (its statement is real and checked by the PIN service), `risk`, the
//! `guard`, the signing of tokens, stop orders and the events of ledger and wallets.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use identity::{
    Declaration, IdentityCodePurpose, IdentityPinState, IdentityRole, KeyEnrolment, Outside,
    RiskQuestion, ServiceLevel, Sim, StopState, TokenClaims,
};
use kit_contract::testing::admitted;
use kit_contract::{Caller, Code, Confirmation, EntityRef, PersonalText, Refused, SessionToken};
use kit_db::{Database, DbError, Tx, Work};
use kit_ids::{ApprovalId, DeviceId, Instant, MandateId, PartyId, StaffId};
use kit_money::Money;
use ledger::LedgerEvent;
use movement::{MandateGuard, Screened, Screening};
use parties::{FindByValueRequest, Parties, PartyApi, PartyState, PartyValueKind};
use proofs::Word;
use wallet_pin::PinState;

use crate::pinside::PinSide;

/// What the identity module asks of the parts around it.
pub(crate) struct Around {
    pub(crate) parties: Parties,
    pub(crate) people: Database,
    pub(crate) pin: Arc<PinSide>,
    /// The messages that were sent: the codes.
    pub(crate) sent: Arc<Mutex<Vec<String>>>,
    /// The face checks that phones have started: the person and what they confirm.
    pub(crate) faces: Arc<Mutex<BTreeMap<String, (PartyId, Vec<u8>)>>>,
}

impl Outside for Around {
    /// Nobody of the staff stands in this story.
    async fn related_to(&self, _: StaffId, _: PartyId) -> Option<bool> {
        None
    }

    async fn masked_name(&self, _: PartyId) -> Option<PersonalText> {
        None
    }

    /// Real: `party.FindByValue`.
    async fn person_of(&self, phone: &PersonalText) -> Option<PartyId> {
        let request = FindByValueRequest {
            kind: PartyValueKind::Phone,
            value: phone.clone(),
            register: None,
            document_type: None,
            issuing_country: None,
            reason_code: Code::parse("sign_in").ok()?,
        };
        let asked = admitted::<parties::op::FindByValue>(Caller::System)?;
        let mut ctx = payment::context(&self.people, "identity")?;
        let found = self.parties.find_by_value(&mut ctx, &asked, request).await;
        let found = found.ok()?.matches;
        match found.as_slice() {
            [one] if one.state == PartyState::Active => Some(one.party_id),
            _ => None,
        }
    }

    async fn attested(&self, _: &[u8], _: &[u8]) -> Option<bool> {
        Some(true)
    }

    async fn face(&self, _: &PersonalText, check: &str) -> Option<Vec<u8>> {
        let (party, content) = self.faces.lock().unwrap().get(check).cloned()?;
        let party = proofs::PartyId::read(&party.to_string()).ok()?;
        Some(self.pin.face(party, &content))
    }

    /// Real: `pin.GetState`.
    async fn pin_state(&self, party: PartyId) -> Option<IdentityPinState> {
        let party = proofs::PartyId::read(&party.to_string()).ok()?;
        let state = self.pin.service.get_state(&party).await.ok()?;
        Some(match state.state {
            PinState::NotSet => IdentityPinState::NotSet,
            PinState::Active => IdentityPinState::Active,
            PinState::Waiting => IdentityPinState::Waiting,
            PinState::Locked => IdentityPinState::Locked,
            PinState::Ended => IdentityPinState::Ended,
        })
    }

    async fn sim(&self, _: &PersonalText) -> Option<Sim> {
        Some(Sim { changed_at: None })
    }

    async fn send_code(&self, _: &PersonalText, code: &str, _: IdentityCodePurpose) -> Option<()> {
        self.sent.lock().unwrap().push(code.to_owned());
        Some(())
    }

    async fn stops(&self, _: Option<PartyId>, _: Option<&str>) -> Option<StopState> {
        Some(StopState {
            stopped: identity::Stopped::No,
            level: ServiceLevel::Normal,
        })
    }

    async fn decide(&self, _: &RiskQuestion) -> Option<String> {
        Some("allow".to_owned())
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

    async fn token(&self, _: &TokenClaims, _: &str) -> Option<SessionToken> {
        SessionToken::parse("eyJhbGciOiJFUzI1NiJ9.eyJzIjoxfQ.c2ln").ok()
    }

    async fn register_key(&self, _: PartyId, _: DeviceId, _: &KeyEnrolment) -> Option<bool> {
        Some(true)
    }

    async fn declared(&self, _: &str, _: &[u8], _: &proofs::Binding) -> Option<Declaration> {
        None
    }

    async fn end_key(&self, _: PartyId, _: DeviceId, _: &str) -> Option<bool> {
        Some(true)
    }

    async fn platform_device(&self, _: &[u8]) -> Option<String> {
        None
    }

    async fn approval_evidence(&self, _: ApprovalId) -> Option<Vec<u8>> {
        None
    }
}

/// Events of modules that have no way of delivery yet and `risk`.
pub(crate) struct Silent;

impl ledger::Outbox for Silent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: LedgerEvent) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

impl parties::Outbox for Silent {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: String,
        _: parties::PartyEvent,
    ) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

impl wallets::Outbox for Silent {
    fn write<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: String,
        _: wallets::WalletEvent,
    ) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

impl wallets::Stops for Silent {
    fn holds<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: &'t wallets::About,
    ) -> Work<'t, Option<bool>, DbError> {
        Box::pin(async { Ok(Some(false)) })
    }
}

impl Screening for Silent {
    fn screen<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
        _: Money,
    ) -> Work<'t, Screened, DbError> {
        Box::pin(async { Ok(Screened::Clear) })
    }

    fn risk_hint<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
    ) -> Work<'t, Option<String>, DbError> {
        Box::pin(async { Ok(None) })
    }
}

/// The guard, which is not built yet: it takes every mandate, and ends it. What it checks
/// itself is not told by any story.
pub(crate) struct Taking;

impl MandateGuard for Taking {
    fn register<'a>(&'a self, _: MandateId, _: &'a Confirmation) -> Work<'a, (), Refused> {
        Box::pin(async { Ok(()) })
    }

    fn end(&self, _: MandateId) -> Work<'_, (), Refused> {
        Box::pin(async { Ok(()) })
    }
}

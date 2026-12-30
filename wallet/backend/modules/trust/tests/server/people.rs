// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The calls of the protections and trusted persons.

use kit_money::{Currency, Money};
use trust::{
    AnswerInvitationRequest, GetProtectionRequest, GetProtectionResponse,
    InviteTrustedPersonRequest, RemoveTrustedPersonRequest, ResignRequest, SetProtectionRequest,
    TrustApi, TrustFirstPayment, TrustRelation, op,
};

use crate::world::{OTHER, OWNER, PHONE_2, Who, World, halt, halted, key, party, person};

pub(crate) const THIRD: &str = "pty_01jv000000e00800000000000c";
pub(crate) const FOURTH: &str = "pty_01jv000000e00800000000000d";

/// The person of this party on a phone of its own.
pub(crate) fn of(whom: &'static str) -> Who {
    Who {
        party: Some(whom),
        phone: Some(PHONE_2),
        ..OWNER
    }
}

pub(crate) fn scope(trusted: &str, above: i64) -> InviteTrustedPersonRequest {
    InviteTrustedPersonRequest {
        trusted_party_id: party(trusted),
        above: Money::new(Currency::parse("ETB").unwrap(), above),
        also: Vec::new(),
        relation_id: None,
    }
}

pub(crate) fn first(choice: TrustFirstPayment, wait: Option<&str>) -> SetProtectionRequest {
    SetProtectionRequest {
        party_id: None,
        first_payment: choice,
        first_payment_wait: wait.map(|w| kit_contract::Duration::parse(w).unwrap()),
    }
}

impl World {
    pub(crate) async fn invite(
        &self,
        who: Who,
        request: InviteTrustedPersonRequest,
    ) -> Result<TrustRelation, String> {
        let admitted = person::<op::InviteTrustedPerson>(who, key())?;
        let mut ctx = self.context();
        let done = self
            .module
            .invite_trusted_person(&mut ctx, &admitted, request)
            .await;
        done.map(|a| a.relation).map_err(halt)
    }

    pub(crate) async fn answer(
        &self,
        who: Who,
        of: &TrustRelation,
        accept: bool,
    ) -> Result<TrustRelation, String> {
        let admitted = person::<op::AnswerInvitation>(who, key())?;
        let request = AnswerInvitationRequest {
            relation_id: of.relation_id,
            accept,
        };
        let mut ctx = self.context();
        let done = self
            .module
            .answer_invitation(&mut ctx, &admitted, request)
            .await;
        done.map(|a| a.relation).map_err(halt)
    }

    pub(crate) async fn remove(
        &self,
        who: Who,
        of: &TrustRelation,
        withdraw: bool,
    ) -> Result<TrustRelation, String> {
        let admitted = person::<op::RemoveTrustedPerson>(who, key())?;
        let request = RemoveTrustedPersonRequest {
            relation_id: of.relation_id,
            withdraw,
        };
        let mut ctx = self.context();
        let done = self
            .module
            .remove_trusted_person(&mut ctx, &admitted, request)
            .await;
        done.map(|a| a.relation).map_err(halt)
    }

    pub(crate) async fn resign(
        &self,
        who: Who,
        of: &TrustRelation,
    ) -> Result<TrustRelation, String> {
        let admitted = person::<op::Resign>(who, key())?;
        let request = ResignRequest {
            relation_id: of.relation_id,
        };
        let mut ctx = self.context();
        let done = self.module.resign(&mut ctx, &admitted, request).await;
        done.map(|a| a.relation).map_err(halt)
    }

    pub(crate) async fn choose(
        &self,
        who: Who,
        request: SetProtectionRequest,
    ) -> Result<bool, String> {
        let admitted = person::<op::SetProtection>(who, key())?;
        let mut ctx = self.context();
        let done = self
            .module
            .set_protection(&mut ctx, &admitted, request)
            .await;
        done.map(|a| a.pending_from.is_some()).map_err(halt)
    }

    pub(crate) async fn protections(&self) -> GetProtectionResponse {
        let admitted = person::<op::GetProtection>(OWNER, key()).unwrap();
        let mut ctx = self.context();
        let request = GetProtectionRequest { party_id: None };
        let done = self
            .module
            .get_protection(&mut ctx, &admitted, request)
            .await;
        done.map_err(|r| halted(r.pass().into())).unwrap()
    }

    /// An invitation of the owner that the other person has accepted.
    pub(crate) async fn trusted(&self) -> TrustRelation {
        let invited = self.invite(OWNER.plus(1), scope(OTHER, 500)).await.unwrap();
        self.answer(of(OTHER).approving(2), &invited, true)
            .await
            .unwrap()
    }

    /// Every waiting time of a looser choice has passed.
    pub(crate) fn loosen_time(&self) {
        self.force(
            "trusted_person",
            "UPDATE trust.trusted_person SET ends_at = now() - interval '1 s'
                 WHERE state = 'leaving';
             UPDATE trust.trusted_person SET released_at = now() - interval '1 s'
                 WHERE released_at IS NOT NULL",
        );
        self.force(
            "choice",
            "UPDATE trust.choice SET pending_from = now() - interval '1 s'
             WHERE pending_from IS NOT NULL",
        );
    }

    pub(crate) fn last_order(&self) -> trust::ProtectionOrder {
        self.stub.state().protections.last().cloned().unwrap()
    }
}

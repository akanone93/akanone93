// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Trusted persons (`TRS-031`, `TRS-035`): invited and removed by the person, accepted and
//! left by the trusted person. The person who pays is never the one who confirms.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Declared};
use kit_db::{Cause, Context};
use kit_ids::{PartyId, RelationId};

use crate::change::spend;
use crate::fault::Fault;
use crate::lift::permits_loosening;
use crate::module::{TrustModule, party_of, row};
use crate::once::Once;
use crate::ports::{Ports, Protective};
use crate::queries::{EndRelation, Relation};
use crate::relations::{Scope, accept, found, invite, one, remove, rescope, stay, told};
use crate::stop::hold;
use crate::{
    AnswerInvitationRequest, AnswerInvitationResponse, InviteTrustedPersonRequest,
    InviteTrustedPersonResponse, RemoveTrustedPersonRequest, RemoveTrustedPersonResponse,
    ResignRequest, ResignResponse, TrustError, TrustRelationState, op,
};

impl<P: Ports> TrustModule<P> {
    async fn protective_settings(&self) -> Result<Protective, Fault> {
        let settings = self.ask(self.ports.protective()).await;
        settings.ok_or_else(Fault::unanswered)
    }

    /// Whether this party can be a trusted person: a verified adult of the level (`TRS-031`).
    async fn eligible(&self, party: PartyId, settings: &Protective) -> Result<(), Fault> {
        let standing = self.ask(self.ports.party_standing(party)).await;
        let standing = standing.ok_or_else(Fault::unanswered)?;
        let fit = standing.person
            && !standing.minor
            && !standing.restricted
            && standing.level >= settings.trusted_min_level;
        fit.then_some(())
            .ok_or(TrustError::TrustedNotPossible.into())
    }

    /// The relation, seen by the person it protects or by the trusted person; anybody else's
    /// does not exist.
    async fn relation_of_caller<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        relation: RelationId,
        trusted: bool,
    ) -> Result<(PartyId, PartyId), Fault> {
        let own = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let id = row(relation.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<Relation>((id,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?
            .ok_or_else(Fault::not_found)?;
        let whose = if trusted { found.2 } else { found.1 };
        if whose != row(own.to_bytes()) {
            return Err(Fault::not_found());
        }
        Ok((own, party_of(found.1)?))
    }

    async fn scope_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::InviteTrustedPerson>,
        request: &InviteTrustedPersonRequest,
        settings: &Protective,
    ) -> Result<Scope, Fault> {
        let party = admitted.principal().party().ok_or_else(Fault::not_found)?;
        if let Some(relation) = request.relation_id {
            self.relation_of_caller(ctx, admitted, relation, false)
                .await?;
        }
        if request.trusted_party_id == party {
            return Err(TrustError::TrustedNotPossible.into());
        }
        let above = request.above;
        if above.minor_units() < 0 || above.currency() != settings.currency {
            return Err(Fault::invalid("above"));
        }
        let mut also: Vec<String> = request.also.iter().map(|k| k.code().to_owned()).collect();
        also.sort_unstable();
        also.dedup();
        Ok(Scope {
            party,
            trusted: request.trusted_party_id,
            above: above.minor_units(),
            also,
            relation: request.relation_id,
        })
    }

    async fn apply_invitation(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::InviteTrustedPerson>,
        request: &InviteTrustedPersonRequest,
        once: &Once,
    ) -> Result<InviteTrustedPersonResponse, Fault> {
        let settings = self.protective_settings().await?;
        let scope = self.scope_of(ctx, admitted, request, &settings).await?;
        self.eligible(scope.trusted, &settings).await?;
        // A changed scope may remove protection, so it asks for the standing of the phone.
        if scope.relation.is_some() {
            self.may_loosen(ctx, admitted, scope.party).await?;
        }
        let given = self.confirmation(admitted, request).await?;
        let level = self.ask(self.ports.service_level()).await;
        let (scope, settings, given) = (&scope, &settings, &given);
        self.boundaries.step_boundary(Boundary::new(
            "trust.trusted",
            "apply_invitation 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("trust.InviteTrustedPerson"), |tx| {
            Box::pin(async move {
                hold(tx, row(scope.party.to_bytes())).await?;
                let relation = match scope.relation {
                    Some(relation) => {
                        rescope(tx, scope, relation, (settings, level), given).await?;
                        relation
                    }
                    None => invite(tx, scope, settings, given).await?,
                };
                let relation = told(tx, relation).await?;
                let answer = InviteTrustedPersonResponse { relation };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// The relation, and the party whose stricter scope `risk` has yet to learn.
    pub(crate) async fn invite_trusted(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::InviteTrustedPerson>,
        request: InviteTrustedPersonRequest,
    ) -> Result<(InviteTrustedPersonResponse, Option<PartyId>), Fault> {
        let party = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let (once, first) = self.keyed(ctx, admitted, &request, party).await?;
        let answer = if let Some(first) = first {
            first
        } else {
            let done = self.apply_invitation(ctx, admitted, &request, &once).await;
            self.free_refused(ctx, &once, "trust.InviteTrustedPerson", done)
                .await?
        };
        let tighter =
            request.relation_id.is_some() && answer.relation.state == TrustRelationState::Active;
        let unsent = tighter && !self.push(ctx, party).await?;
        Ok((answer, unsent.then_some(party)))
    }

    async fn apply_removal(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveTrustedPerson>,
        request: &RemoveTrustedPersonRequest,
        once: &Once,
    ) -> Result<RemoveTrustedPersonResponse, Fault> {
        let relation = request.relation_id;
        let (party, _) = self
            .relation_of_caller(ctx, admitted, relation, false)
            .await?;
        let wait = if request.withdraw {
            Duration::ZERO
        } else {
            permits_loosening(self.ask(self.ports.service_level()).await)?;
            self.may_loosen(ctx, admitted, party).await?;
            self.protective_settings().await?.loosen_wait
        };
        let given = self.confirmation(admitted, request).await?;
        let (given, withdraw) = (&given, request.withdraw);
        self.boundaries.step_boundary(Boundary::new(
            "trust.trusted",
            "apply_removal 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("trust.RemoveTrustedPerson"), |tx| {
            Box::pin(async move {
                hold(tx, row(party.to_bytes())).await?;
                if withdraw {
                    stay(tx, relation, given).await?;
                } else {
                    remove(tx, party, relation, wait, given).await?;
                }
                let relation = told(tx, relation).await?;
                let answer = RemoveTrustedPersonResponse { relation };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    pub(crate) async fn remove_trusted(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveTrustedPerson>,
        request: RemoveTrustedPersonRequest,
    ) -> Result<RemoveTrustedPersonResponse, Fault> {
        let party = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let (once, first) = self.keyed(ctx, admitted, &request, party).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let done = self.apply_removal(ctx, admitted, &request, &once).await;
        self.free_refused(ctx, &once, "trust.RemoveTrustedPerson", done)
            .await
    }

    async fn apply_answer(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerInvitation>,
        request: &AnswerInvitationRequest,
        once: &Once,
    ) -> Result<(AnswerInvitationResponse, PartyId), Fault> {
        let relation = request.relation_id;
        let (own, party) = self
            .relation_of_caller(ctx, admitted, relation, true)
            .await?;
        let settings = self.protective_settings().await?;
        if request.accept {
            self.eligible(own, &settings).await?;
            // Accepted on the own phone, which `identity` knows.
            let device = admitted.principal().device();
            let device = device.ok_or(TrustError::DeviceTooNew)?.id;
            let standing = self.ask(self.ports.phone_standing(own, device)).await;
            standing.ok_or_else(Fault::unanswered)?;
        }
        let given = self.confirmation(admitted, request).await?;
        let (given, settings, yes) = (&given, &settings, request.accept);
        self.boundaries.step_boundary(Boundary::new(
            "trust.trusted",
            "apply_answer 1",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("trust.AnswerInvitation"), |tx| {
                Box::pin(async move {
                    hold(tx, row(party.to_bytes())).await?;
                    if yes {
                        accept(tx, relation, settings, given).await?;
                    } else {
                        spend(tx, given, "invitation").await?;
                        let id = row(relation.to_bytes());
                        let ended = tx.run::<EndRelation>((id, "invited", "declined")).await?;
                        if ended != 1 {
                            return Err(TrustError::TrustedNotPossible.into());
                        }
                    }
                    let relation = told(tx, relation).await?;
                    let answer = AnswerInvitationResponse { relation };
                    once.keep(tx, &answer).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await?;
        Ok((answer, party))
    }

    pub(crate) async fn answer_invite(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerInvitation>,
        request: AnswerInvitationRequest,
    ) -> Result<AnswerInvitationResponse, Fault> {
        let own = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let (once, first) = self.keyed(ctx, admitted, &request, own).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        match self.apply_answer(ctx, admitted, &request, &once).await {
            Ok((answer, party)) => {
                // The sweep repeats what `risk` does not take now.
                self.push(ctx, party).await?;
                Ok(answer)
            }
            Err(refused) => {
                self.free_refused(ctx, &once, "trust.AnswerInvitation", Err(refused))
                    .await
            }
        }
    }

    async fn apply_resignation(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Resign>,
        request: &ResignRequest,
        once: &Once,
    ) -> Result<ResignResponse, Fault> {
        let relation = request.relation_id;
        let (_, party) = self
            .relation_of_caller(ctx, admitted, relation, true)
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "trust.trusted",
            "apply_resignation 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("trust.Resign"), |tx| {
            Box::pin(async move {
                hold(tx, row(party.to_bytes())).await?;
                let id = row(relation.to_bytes());
                let old = found(tx, relation).await?;
                let why = match old.6.as_str() {
                    "invited" => "declined",
                    "active" | "leaving" => "resigned",
                    _ => return Err(TrustError::TrustedNotPossible.into()),
                };
                one(tx.run::<EndRelation>((id, &old.6, why)).await?)?;
                let relation = told(tx, relation).await?;
                let answer = ResignResponse { relation };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    /// The scope stays with `risk`: a resignation opens nothing.
    pub(crate) async fn resign_trusted(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Resign>,
        request: ResignRequest,
    ) -> Result<ResignResponse, Fault> {
        let own = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let (once, first) = self.keyed(ctx, admitted, &request, own).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let done = self.apply_resignation(ctx, admitted, &request, &once).await;
        self.free_refused(ctx, &once, "trust.Resign", done).await
    }
}

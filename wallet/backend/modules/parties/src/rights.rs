// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ending relations in time, listing them and answering who may act for another.

use crate::relations::{is_own, is_person, relation_id, relation_of};
use kit_contract::{Principal, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId, RelationId};

use crate::module::{party_of, row};
use crate::queries::{CheckRightRow, EndDue, EndForParty, GuardianNotices, ListRelationRows};
use crate::{
    CheckRightRequest, CheckRightResponse, Fault, ListRelationsRequest, ListRelationsResponse,
    Parties, PartyError, PartyEvent, PartyGuardianshipEnding, PartyRelation,
    PartyRelationState as State,
};

impl Parties {
    /// Ends every relation of a party and tells each.
    pub(crate) async fn end_all(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        reason: &'static str,
        keep_nominees: bool,
    ) -> Result<(), Fault> {
        let params = (row(party), reason, keep_nominees);
        for (id, kind, from, to, reason) in tx.all::<EndForParty>(params).await? {
            self.tell_ended(tx, (id, &kind, &from, &to, &reason))
                .await?;
        }
        Ok(())
    }

    /// Ends what has run out and gives the notice before majority, once (PTY-065).
    pub(crate) async fn advance_relations(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let now = self.clock.now().to_string();
        let days = i32::from(self.settings.majority_notice_days);
        for (id, ward) in tx.all::<GuardianNotices>((&now, days)).await? {
            let ward_id = party_of(ward)?;
            let event = PartyGuardianshipEnding {
                relation_id: relation_id(id)?,
                ward_id,
            };
            self.tell(tx, ward_id, PartyEvent::GuardianshipEnding(event))
                .await?;
        }
        let lifetime = self.settings.relation_proposal_lifetime.as_secs();
        let lifetime = i64::try_from(lifetime).map_err(|_| Fault::Damaged("lifetime"))?;
        for (id, kind, from, to, reason) in tx.all::<EndDue>((&now, lifetime)).await? {
            self.tell_ended(tx, (id, &kind, &from, &to, &reason))
                .await?;
        }
        Ok(())
    }

    /// Relations of a party or an outlet.
    ///
    /// # Errors
    /// `WLT-1300` for a person who asks for those of others.
    pub(crate) async fn list_relations_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &ListRelationsRequest,
    ) -> Result<ListRelationsResponse, Fault> {
        let entity = request.entity_ref.as_str();
        if is_person(caller) && !is_own(caller, entity) {
            return Err(PartyError::PartyNotFound.into());
        }
        let size =
            usize::try_from(request.page_size.clamp(1, 100)).map_err(|_| Fault::Damaged("size"))?;
        let after = match &request.page_token {
            Some(token) => {
                let id = RelationId::parse(token.as_str());
                RowId::new(id.map_err(|_| Fault::field("page_token"))?.to_bytes())
            }
            None => RowId::new([0; 16]),
        };
        let state = request.state.map(State::code);
        let limit = i64::try_from(size).map_err(|_| Fault::Damaged("size"))?;
        let boundary = Boundary::new("party.ListRelationsIn", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let rows = ctx
            .transaction_boxed(Cause::operation("party.ListRelations"), |tx| {
                Box::pin(async move {
                    let params = (entity, state, after, limit);
                    Ok::<_, Fault>(tx.all::<ListRelationRows>(params).await?)
                })
            })
            .await?;
        let full = rows.len() == size;
        let relations: Vec<PartyRelation> =
            rows.iter().map(relation_of).collect::<Result<_, _>>()?;
        let next = relations.last().filter(|_| full);
        let next = next
            .map(|r| Token::parse(&r.relation_id.to_string()))
            .transpose()
            .map_err(|_| Fault::Damaged("token"))?;
        Ok(ListRelationsResponse {
            relations,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }

    /// Whether a party may act for another: an active relation within its validity between
    /// parties that are active, read now (PTY-060, PTY-061).
    ///
    /// # Errors
    /// `WLT-1300` for an unknown party, else `WLT-1318`.
    pub(crate) async fn check_right_in(
        &self,
        ctx: &mut Context,
        request: &CheckRightRequest,
    ) -> Result<CheckRightResponse, Fault> {
        let now = self.clock.now().to_string();
        let boundary = Boundary::new("party.CheckRightIn", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("party.CheckRight"), |tx| {
            let now = &now;
            Box::pin(async move {
                let party = self.survivor(tx, request.party_id).await?;
                self.head(tx, party).await?;
                let whom = match PartyId::parse(request.for_ref.as_str()) {
                    Ok(whom) => self.survivor(tx, whom).await?.to_string(),
                    Err(_) => request.for_ref.as_str().to_owned(),
                };
                let params = (row(party), &*whom, request.right.as_str(), &**now);
                let found = tx.optional::<CheckRightRow>(params).await?;
                let found = found.ok_or(PartyError::NoRightToAct)?;
                let (id, valid_to, kind, currency, most, payees) = found;
                let kind = crate::PartyRelationKind::of(&kind).ok_or(Fault::Damaged("kind"))?;
                let help = crate::helpers::read(kind, (currency, most, &payees))?;
                let valid_to = valid_to
                    .map(|t| Instant::parse(&t).map_err(|_| Fault::Damaged("time")))
                    .transpose()?;
                Ok(CheckRightResponse {
                    relation_id: relation_id(id)?,
                    valid_to,
                    help,
                })
            })
        })
        .await
    }
}

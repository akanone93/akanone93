// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module as a `ClosureParticipant` (`MKT-122`): what a person still has here, and the
//! end of it. Points are offered for redemption in the list; closing forfeits the rest.

use kit_contract::shared::closure::{
    CloseRequest, CloseResponse, ListObligationsRequest, ListObligationsResponse, Obligation,
};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, MandateId, MovementId, PartnerId, PartyId};

use crate::queries::{
    ActiveMandates, ClosureObligations, EndMandateOf, ForfeitPoints, SharingPartners,
};
use crate::{
    Fault, MarketEvent, MarketMandateChanged, MarketMandateState, MarketModule,
    MarketPointsExpiring, MarketScope,
};

/// Lots of one call.
const BATCH: usize = 1000;

impl MarketModule {
    pub(crate) async fn obligations(
        &self,
        ctx: &mut Context,
        request: &ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Fault> {
        let party = request.party_id.to_string();
        let rows = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move { rx.all::<ClosureObligations>((party,)).await })
            })
            .await?;
        let mut obligations = Vec::new();
        for (reference, action) in rows {
            let mut json = serde_json::json!({ "kind": "OBLIGATION_KIND_OTHER",
                "action": action });
            if let (Some(reference), Some(map)) = (reference, json.as_object_mut()) {
                map.insert("reference".to_owned(), reference.into());
            }
            let text = json.to_string();
            obligations.push(crate::module::read_answer::<Obligation>(&text)?);
        }
        Ok(ListObligationsResponse { obligations })
    }

    /// Ends mandates and access and forfeits the open points with notice. A repeat finds
    /// nothing left.
    pub(crate) async fn end_person(
        &self,
        ctx: &mut Context,
        request: &CloseRequest,
    ) -> Result<CloseResponse, Fault> {
        let person = request.party_id;
        self.end_mandates(ctx, person).await?;
        let party = person.to_string();
        let partners = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move { rx.all::<SharingPartners>((party,)).await })
            })
            .await?;
        for (partner,) in partners {
            let id = PartnerId::parse(&partner).map_err(|_| Fault::Damaged("partner"))?;
            self.consent_withdrawn(ctx, person, id, MarketScope::ALL)
                .await?;
        }
        self.forfeit(ctx, person).await?;
        Ok(CloseResponse {})
    }

    async fn end_mandates(&self, ctx: &mut Context, person: PartyId) -> Result<(), Fault> {
        let party = person.to_string();
        let rows = ctx
            .read_boxed(|rx| {
                let party = &party;
                Box::pin(async move { rx.all::<ActiveMandates>((party,)).await })
            })
            .await?;
        for (mandate, partner) in rows {
            self.end_one_mandate(ctx, "market.Close", person, &mandate, &partner)
                .await?;
        }
        Ok(())
    }

    /// Ends a mandate at the engine and here, and tells the customer by the event.
    pub(crate) async fn end_one_mandate(
        &self,
        ctx: &mut Context,
        operation: &'static str,
        person: PartyId,
        mandate: &str,
        partner: &str,
    ) -> Result<(), Fault> {
        let id = MandateId::parse(mandate).map_err(|_| Fault::Damaged("mandate"))?;
        // The engine first: a repeat after a stop finds the mandate still here.
        self.boundaries
            .step_boundary(Boundary::new(operation, "engine", Moment::BeforeSending));
        self.outside.end_mandate(id).await?;
        self.boundaries.step_boundary(Boundary::new(
            operation,
            "end_mandate",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                if tx.run::<EndMandateOf>((mandate,)).await? > 0 {
                    let event = MarketEvent::MandateChanged(MarketMandateChanged {
                        party_id: person,
                        partner_id: PartnerId::parse(partner)
                            .map_err(|_| Fault::Damaged("partner"))?,
                        state: MarketMandateState::Ended,
                    });
                    kit_events::write(tx, mandate, &event).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn forfeit(&self, ctx: &mut Context, person: PartyId) -> Result<(), Fault> {
        let ids: Vec<String> = (0..BATCH)
            .map(|_| MovementId::new(&*self.clock, &*self.random).to_string())
            .collect();
        let party = person.to_string();
        let day = self.clock.now().to_string();
        let day: String = day.chars().take(10).collect();
        let date = CalendarDate::parse(&day).map_err(|_| Fault::Damaged("day"))?;
        self.boundaries.step_boundary(Boundary::new(
            "market.Close",
            "forfeit",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.Close"), |tx| {
            let (ids, party) = (&ids, &party);
            Box::pin(async move {
                let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
                let row = tx.optional::<ForfeitPoints>((party, &*ids)).await?;
                let points = row.ok_or(Fault::Damaged("points"))?.0;
                if points > 0 {
                    let event = MarketEvent::PointsExpiring(MarketPointsExpiring {
                        party_id: person,
                        points,
                        date,
                    });
                    kit_events::write(tx, party, &event).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

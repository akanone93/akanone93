// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Commission for a registration at an outlet (AGT-080). The registration itself is
//! `onboarding.StartAssisted`; the commission is one `commission_credit` of `movement`.

use kit_db::{At, Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, OutletId, PartyId};

use crate::application::class_of;
use crate::core::{money, read_id};
use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::queries::{Offers, OutletPeople, Registered, RegistrationCredited, RegistrationsDue};
use crate::{AgentModule, Answer, Kind, Outside, Unanswered, Values};

impl<O: Outside> AgentModule<O> {
    /// `onboarding.firstUsed`: notes the registration once for the application and books its
    /// commission. A customer of the own numbers of the outlet earns nothing.
    ///
    /// # Errors
    /// Where an answer does not come; the event is delivered again.
    pub async fn first_used(
        &self,
        ctx: &mut Context,
        application: ApplicationId,
        customer: PartyId,
        outlet: OutletId,
    ) -> Answer<()> {
        let done = self.registered(ctx, application, customer, outlet).await;
        done.map_err(|_| Unanswered)
    }

    /// Whether the registration earns: an outlet that offers it, and a customer who is none of
    /// the persons of the outlet, no relative of one and has none of their numbers.
    async fn earns(
        &self,
        ctx: &mut Context,
        customer: PartyId,
        outlet: OutletId,
    ) -> Result<bool, Fault> {
        let (found, _) = self.outlet(ctx, outlet, "").await?;
        let values = self.values().await?;
        let id = outlet.to_string();
        let (offered, people) = ctx
            .read_boxed(|tx| {
                let id = &id;
                Box::pin(async move {
                    let kind = Kind::Registration.code();
                    let offered = tx.optional::<Offers>((id, kind)).await?;
                    Ok::<_, Fault>((offered, tx.all::<OutletPeople>((id,)).await?))
                })
            })
            .await?;
        let class = class_of(&values, &found.class)?;
        let serves = matches!(found.agent_state.as_str(), "active" | "suspended");
        if offered != Some((true,)) || !class.services.contains(&Kind::Registration) || !serves {
            return Ok(false);
        }
        let mut persons = Vec::with_capacity(people.len());
        for (person,) in people {
            let person: PartyId = read_id(&person)?;
            if person == customer || self.outside.related(person, customer).await? {
                return Ok(false);
            }
            persons.push(person);
        }
        Ok(!self.outside.shares_number(customer, &persons).await?)
    }

    async fn registered(
        &self,
        ctx: &mut Context,
        application: ApplicationId,
        customer: PartyId,
        outlet: OutletId,
    ) -> Result<(), Fault> {
        let earns = match self.earns(ctx, customer, outlet).await {
            Ok(earns) => earns,
            // No outlet of this module: nothing to earn.
            Err(Fault::General(kit_errors::GeneralError::NotFound)) => return Ok(()),
            Err(fault) => return Err(fault),
        };
        let (application, customer, outlet) = (
            application.to_string(),
            customer.to_string(),
            outlet.to_string(),
        );
        self.boundaries.step_boundary(Boundary::new(
            "agent.FirstUsed",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.FirstUsed"), |tx| {
            let (application, customer, outlet) = (&application, &customer, &outlet);
            Box::pin(async move {
                let params = (&**application, &**customer, &**outlet, earns);
                Ok::<_, Fault>(tx.run::<Registered>(params).await.map(|_| ())?)
            })
        })
        .await?;
        let values = self.values().await?;
        self.credit_registrations(ctx, &values, 100).await
    }

    /// Asks `movement` for the credit of each registration that waits for one.
    pub(crate) async fn credit_registrations(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        let due = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<RegistrationsDue>((page,)).await?) })
            })
            .await?;
        for (application, agent, outlet) in due {
            self.boundaries.step_boundary(Boundary::new(
                "agent.FirstUsed",
                "credit",
                Moment::BeforeSending,
            ));
            let credit = self
                .outside
                .credit_commission(read_id(&application)?, read_id(&agent)?, read_id(&outlet)?)
                .await?;
            // Nothing where `movement` refuses; the registration waits and is asked again.
            let Some(credit) = credit else {
                continue;
            };
            if credit.gross_minor <= 0 || !(0..=credit.gross_minor).contains(&credit.tax_minor) {
                return Err(DAMAGED);
            }
            let currency = money(&values.currency, credit.gross_minor)?;
            let currency = currency.currency().code().to_owned();
            let movement = credit.movement.to_string();
            let (now, offset) = (At(self.clock.now()), values.utc_offset_seconds);
            self.boundaries.step_boundary(Boundary::new(
                "agent.FirstUsed",
                "credited",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("agent.FirstUsed"), |tx| {
                let (application, movement, currency) = (&application, &movement, &currency);
                Box::pin(async move {
                    let params = (
                        &**application,
                        &**movement,
                        &**currency,
                        credit.gross_minor,
                        credit.tax_minor,
                        now,
                        offset,
                    );
                    let done = tx.optional::<RegistrationCredited>(params).await?;
                    done.ok_or(NOT_FOUND).map(|_| ())
                })
            })
            .await?;
        }
        Ok(())
    }
}

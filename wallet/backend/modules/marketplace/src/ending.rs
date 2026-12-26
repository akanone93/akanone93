// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a partnership (`MKT-123`, `MKT-124`): mandates, access, open requests and
//! offers end, customers are told, refunds stay possible for `market.endRefundDays`, and the
//! keys end after that and only when no money is open.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartnerId, PartyId};

use crate::payments::finished;
use crate::queries::{
    AccountClosable, EndKeysDue, EndsDue, PartnerMandates, SharedPersons, WindDown,
};
use crate::rewards::party_of;
use crate::{Alert, Fault, MarketModule, MarketPaymentState, MarketScope};

impl MarketModule {
    /// Carries the ended partnerships to their end; every step can be repeated. Returns how
    /// many partnerships it worked on.
    ///
    /// # Errors
    /// Those of the database, and when `movement` does not answer.
    pub async fn wind_down(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let partners = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<EndsDue>((10,)).await }))
            .await?;
        let count = partners.len();
        for (partner,) in partners {
            self.wind_down_one(ctx, &partner).await?;
        }
        self.end_keys(ctx).await?;
        Ok(count)
    }

    async fn wind_down_one(&self, ctx: &mut Context, partner: &str) -> Result<(), Fault> {
        let id = PartnerId::parse(partner).map_err(|_| Fault::Damaged("partner"))?;
        let mandates = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<PartnerMandates>((partner,)).await }))
            .await?;
        for (mandate, party) in mandates {
            self.end_one_mandate(ctx, "market.windDown", party_of(&party)?, &mandate, partner)
                .await?;
        }
        let persons = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<SharedPersons>((partner,)).await }))
            .await?;
        for (party,) in persons {
            let person: PartyId = party_of(&party)?;
            self.consent_withdrawn(ctx, person, id, MarketScope::ALL)
                .await?;
        }
        self.boundaries.step_boundary(Boundary::new(
            "market.windDown",
            "requests",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.windDown"), |tx| {
            Box::pin(async move {
                for (request,) in tx.all::<WindDown>((partner,)).await? {
                    finished(tx, &request, partner, None, MarketPaymentState::Cancelled).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn end_keys(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.windDown",
            "keys",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.windDown"), |tx| {
            Box::pin(async move {
                for (partner,) in tx.all::<EndKeysDue>((100,)).await? {
                    let alert = Alert {
                        reason: "ending_partner_open_money",
                        subject: partner,
                    };
                    self.company.alert(tx, alert).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Whether `merchants` may close the account of an ended partner: the time for refunds
    /// has passed and no payment or refund is open (`MKT-124`).
    ///
    /// # Errors
    /// Those of the database.
    pub async fn account_closable(
        &self,
        ctx: &mut Context,
        partner: PartnerId,
    ) -> Result<bool, Fault> {
        let partner = partner.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let partner = &partner;
                Box::pin(async move { rx.optional::<AccountClosable>((partner,)).await })
            })
            .await?;
        Ok(row.is_some_and(|row| row.0))
    }
}

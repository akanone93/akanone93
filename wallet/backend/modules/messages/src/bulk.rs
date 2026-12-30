// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of campaigns: the audience of a draft, and messages for those whose turn it is.
//! Other parts are asked outside of transactions.

use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::fault::Fault;
use crate::intake::{Made, Wish};
use crate::queries::{CampaignAudience, CampaignMade, CampaignTake, DraftCampaign, Person};
use crate::{MessageError, MessageModule, MessageTopic};

impl MessageModule {
    /// Works on campaigns once: estimates one draft and makes the messages of those whose turn
    /// it is, never faster than the rate. Returns how many recipients were dealt with.
    ///
    /// # Errors
    /// A database error.
    pub async fn work_campaigns(
        &self,
        ctx: &mut Context,
    ) -> Result<usize, kit_contract::Refusal<MessageError>> {
        self.estimate(ctx).await?;
        Ok(self.advance(ctx).await?)
    }

    async fn estimate(&self, ctx: &mut Context) -> Result<(), Fault> {
        let draft = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<DraftCampaign>(()).await?) })
            })
            .await?;
        let Some((id, criteria)) = draft else {
            return Ok(());
        };
        let criteria: Vec<(String, String)> =
            serde_json::from_str(&criteria).map_err(|_| Fault::Damaged("criteria"))?;
        let audience = match &self.audience {
            Some(audience) => audience.select(&criteria).await,
            None => None,
        };
        let parties: Option<Vec<RowId>> =
            audience.map(|all| all.iter().map(|p| RowId::new(p.to_bytes())).collect());
        let boundary = Boundary::new("message.Estimate", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            let parties = &parties;
            Box::pin(async move {
                if let Some(parties) = parties {
                    tx.optional::<CampaignAudience>((id, &parties[..])).await?;
                } else {
                    let what = crate::content::hex(id.as_bytes());
                    crate::intake::alert(tx, "audience", &what, "audience_unknown").await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Whether the budget lets no further bulk SMS out.
    async fn bulk_budget_used(&self, ctx: &mut Context) -> Result<bool, Fault> {
        let nobody = RowId::new([0; 16]);
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let topic = MessageTopic::Offers.code();
                    Ok::<_, Fault>(tx.optional::<Person>((nobody, topic)).await?)
                })
            })
            .await?;
        let spent = found.map(|row| row.6).ok_or(Fault::Damaged("spend"))?;
        let timing = self.book.timing();
        Ok(timing
            .sms_budget
            .is_some_and(|budget| timing.sms_part_cost.is_none() || spent >= budget.minor_units()))
    }

    async fn advance(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let used = self.bulk_budget_used(ctx).await?;
        let boundary = Boundary::new("message.Advance", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let taken = ctx
            .transaction_boxed(Cause::operation("message.Send"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<CampaignTake>((used,)).await?) })
            })
            .await?;
        let count = taken.len();
        // At most the rate of one second, each stored on its own.
        for (campaign, party, key, release) in taken {
            let id = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::Damaged("party"))?;
            let made = match self.book.rule_of(&key) {
                Some(rule) => {
                    let origin = format!("campaign:{}", crate::content::hex(campaign.as_bytes()));
                    let wish = Wish {
                        content: self.keys.hash("campaign", &[&origin]),
                        origin,
                        party: id,
                        subject: "",
                        happened: self.clock.now().unix_millis(),
                        values: &[],
                        documents: &[],
                        campaign: Some((campaign, &release)),
                    };
                    match self.make(ctx, &rule, wish).await? {
                        Made::Message(message) => Some(RowId::new(message.to_bytes())),
                        Made::Withheld(_) => None,
                    }
                }
                None => None,
            };
            let boundary = Boundary::new("message.Advance", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
                Box::pin(async move {
                    tx.optional::<CampaignMade>((campaign, party, made)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(count)
    }
}

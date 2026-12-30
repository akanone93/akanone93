// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What other modules tell this one, and what `movement` and `settlement` ask it. Whoever repeats
//! a piece of news changes nothing.

use kit_contract::Principal;
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{ApplicationId, Instant, MerchantId, MovementId, PartyId, WalletId};
use serde_json::{Value, json};

use crate::core::{Work, read_id, text};
use crate::fault::Fault;
use crate::ports::{Moved, Sale, Stand};
use crate::queries::OfParty;
use crate::selling::after;
use crate::{MerchantError, MerchantModule, MerchantState, Outside};

type Told<T> = Result<T, kit_contract::Refusal<MerchantError>>;

/// What a settlement or a payment needs to know of a merchant (MER-006, MER-070).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terms {
    /// The party behind it.
    pub party: PartyId,
    /// Its state: only `active` and `restricted` take payments.
    pub state: String,
    /// `immediate`, `standard` or `delayed`.
    pub timing: String,
    /// The wallet, once it is open.
    pub wallet: Option<WalletId>,
}

/// A dispute at `support` or at the processor (MER-080).
#[derive(Clone, Debug)]
pub struct Disputed {
    /// The dispute there.
    pub dispute: String,
    /// The payment.
    pub movement: MovementId,
    /// Why, a code.
    pub reason: String,
    /// The disputed amount in minor units.
    pub amount: i64,
    /// Until when the merchant may answer; absent: the period of the institution.
    pub deadline: Option<Instant>,
}

fn sale_json(movement: &str, sale: &Sale) -> Value {
    let mut told = json!({
        "movementId": movement, "merchantId": sale.merchant.to_string(), "shopId": sale.shop,
        "amount": sale.amount, "tip": sale.tip, "fee": sale.fee, "tax": sale.tax,
        "currency": sale.currency, "startedAt": sale.started_at.to_string(),
        "state": match sale.stand {
            Stand::Asking => "asking",
            Stand::Running => "started",
            Stand::Completed => "completed",
            Stand::NotPaid => "not_paid",
        },
    });
    let payer = sale.payer.map(|payer| payer.to_string());
    let more = [
        ("tillId", sale.till.as_deref()),
        ("codeId", sale.code.as_deref()),
        ("method", sale.method),
        ("paymentId", sale.key.as_deref()),
        ("reference", sale.reference.as_deref()),
        ("payer", payer.as_deref()),
    ];
    if let Some(fields) = told.as_object_mut() {
        for (name, value) in more {
            if let Some(value) = value {
                fields.insert(name.to_owned(), json!(value));
            }
        }
    }
    told
}

impl<O: Outside> MerchantModule<O> {
    async fn told(
        &self,
        ctx: &mut Context,
        cause: &'static str,
        name: &'static str,
        (request, given): (Value, Value),
    ) -> Result<Option<Value>, Fault> {
        let who = &self.itself();
        let work = Work {
            name,
            who,
            request: &request,
            given: &given,
        };
        self.note(ctx, cause, work).await
    }

    /// `onboarding.ApplicationCompleted` or its end without success (MER-003).
    ///
    /// # Errors
    /// Where an answer does not come; the news is told again.
    pub async fn application_ended(
        &self,
        ctx: &mut Context,
        application: ApplicationId,
        completed: bool,
    ) -> Told<()> {
        let news = json!({"applicationId": application.to_string(), "completed": completed});
        let done = self.told(
            ctx,
            "merchants.Identified",
            "identified",
            (news, Value::Null),
        );
        if let Some(done) = done.await? {
            let merchant = text(&done, "merchantId")?;
            self.open_shop(ctx, merchant).await?;
        }
        Ok(())
    }

    /// Asked by `movement` before it takes money for a shop: a code that is paid once is taken
    /// here for this one movement, so that no second one can pay it (MER-041).
    ///
    /// # Errors
    /// `WLT-2105` or `WLT-2106` while the merchant or the code takes no payment.
    pub async fn claim(&self, ctx: &mut Context, movement: MovementId, sale: &Sale) -> Told<()> {
        let mut asked = sale.clone();
        asked.stand = Stand::Asking;
        self.sale(ctx, &movement.to_string(), &asked).await?;
        Ok(())
    }

    async fn sale(&self, ctx: &mut Context, movement: &str, sale: &Sale) -> Result<(), Fault> {
        let given = json!({"receipt": self.receipt()});
        let told = (sale_json(movement, sale), given);
        self.told(ctx, "merchants.NotePayment", "note_payment", told)
            .await?;
        Ok(())
    }

    /// `movement.Completed`, `movement.Failed` and the like. Amount, place and state are asked at
    /// `movement` and never taken from the news (MER-050).
    ///
    /// # Errors
    /// Where an answer does not come; the news is told again.
    pub async fn movement_ended(&self, ctx: &mut Context, movement: MovementId) -> Told<()> {
        Ok(self.movement_news(ctx, movement).await?)
    }

    pub(crate) async fn movement_news(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), Fault> {
        let id = movement.to_string();
        match self.outside.moved(movement).await? {
            None => Ok(()),
            Some(Moved::Sale(sale)) => {
                self.sale(ctx, &id, &sale).await?;
                self.watch(ctx, &sale).await
            }
            Some(Moved::Refund {
                quote,
                refund,
                stand,
            }) => {
                let mut news = Self::quoted(quote, refund);
                if let Some(fields) = news.as_object_mut() {
                    let state = match stand {
                        Stand::Asking | Stand::Running => "sent",
                        Stand::Completed => "completed",
                        Stand::NotPaid => "not_paid",
                    };
                    fields.insert("state".to_owned(), json!(state));
                    fields.insert("movementId".to_owned(), json!(id));
                }
                self.refund_news(ctx, news).await
            }
        }
    }

    /// Reports payments between relatives to `risk` (MER-083).
    async fn watch(&self, ctx: &mut Context, sale: &Sale) -> Result<(), Fault> {
        let (Some(payer), Stand::Completed) = (sale.payer, sale.stand) else {
            return Ok(());
        };
        let merchant = sale.merchant.to_string();
        let party = read_id(text(&self.facts(ctx, &merchant).await?, "partyId")?)?;
        if payer == party || self.outside.related(payer, party).await? {
            self.watch_day(ctx, &merchant, true).await?;
        }
        Ok(())
    }

    /// The day of a merchant against the days before it (MER-083).
    pub(crate) async fn watch_day(
        &self,
        ctx: &mut Context,
        merchant: &str,
        related: bool,
    ) -> Result<(), Fault> {
        let risk = self.values().await?.risk;
        let given = json!({
            "growthFloor": risk.growth_floor, "growthTimes": risk.growth_times,
            "refundFloor": risk.refund_floor, "refundShare": risk.refund_share_ppm,
        });
        let asked = json!({"merchantId": merchant, "related": related});
        self.told(ctx, "merchants.WatchRisk", "watch_risk", (asked, given))
            .await?;
        Ok(())
    }

    /// A dispute was opened (MER-080). The merchant is told and may answer until the deadline.
    ///
    /// # Errors
    /// Where an answer does not come; the news is told again.
    pub async fn dispute_opened(&self, ctx: &mut Context, dispute: &Disputed) -> Told<()> {
        let values = self.values().await?;
        let own = after(self.clock.now(), values.evidence_seconds)?;
        let given = json!({
            "deadline": dispute.deadline.unwrap_or(own).to_string(),
            "least": values.dispute_least, "ratio": values.dispute_ratio_ppm,
        });
        let news = json!({
            "disputeId": dispute.dispute, "movementId": dispute.movement.to_string(),
            "reasonCode": dispute.reason, "amount": dispute.amount,
        });
        self.told(ctx, "merchants.OpenDispute", "open_dispute", (news, given))
            .await?;
        Ok(())
    }

    /// The end of a dispute, for or against the merchant.
    ///
    /// # Errors
    /// Where an answer does not come; the news is told again.
    pub async fn dispute_decided(&self, ctx: &mut Context, dispute: &str, won: bool) -> Told<()> {
        let news = (json!({"disputeId": dispute, "won": won}), Value::Null);
        self.told(ctx, "merchants.DecideDispute", "decide_dispute", news)
            .await?;
        Ok(())
    }

    /// `risk` or `parties` has restricted or suspended the party behind a merchant (MER-084). It
    /// can only make a merchant worse; back it goes by the staff.
    ///
    /// # Errors
    /// Where an answer does not come; the news is told again.
    pub async fn party_restricted(
        &self,
        ctx: &mut Context,
        party: PartyId,
        state: MerchantState,
        reason: &kit_contract::Code,
    ) -> Told<()> {
        use kit_contract::Wire;
        if !matches!(state, MerchantState::Restricted | MerchantState::Suspended) {
            return Err(
                Fault::from(kit_errors::GeneralError::InvalidRequest { field: "status" }).into(),
            );
        }
        if let Some(merchant) = self.merchant_of(ctx, party).await? {
            let news = json!({
                "merchantId": merchant, "status": state.write(), "reasonCode": reason.as_str(),
            });
            let told = (news, json!({"rule": true}));
            self.told(ctx, "merchants.Restrict", "set_status", told)
                .await?;
        }
        Ok(())
    }

    /// The merchant of whoever asks without naming one: the one signed in for, or the open one of
    /// the party. It says nothing about rights; those are asked for this merchant afterwards.
    pub(crate) async fn own_merchant(
        &self,
        ctx: &mut Context,
        principal: &Principal,
    ) -> Result<MerchantId, Fault> {
        let missing = GeneralError::InvalidRequest {
            field: "merchantId",
        };
        let whom = principal.acting_for().map(|acting| acting.whom().as_str());
        if let Some(found) = whom.and_then(|whom| whom.parse().ok()) {
            return Ok(found);
        }
        let party = match whom {
            // Acting for somebody else never falls back to an own merchant.
            Some(whom) => whom.parse().map_err(|_| missing)?,
            None => principal.party().ok_or(missing)?,
        };
        let found = self.merchant_of(ctx, party).await?;
        found
            .and_then(|id| id.parse().ok())
            .ok_or(GeneralError::NotFound.into())
    }

    async fn merchant_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Option<String>, Fault> {
        let party = &*party.to_string();
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<OfParty>((party,)).await?) })
            })
            .await?;
        Ok(found.and_then(|(merchant,)| merchant))
    }

    /// `parties` has ended the work of a person in a shop, or in every shop; the devices and
    /// shifts end with it (MER-015).
    ///
    /// # Errors
    /// Where an answer does not come; the news is told again.
    pub async fn person_ended(
        &self,
        ctx: &mut Context,
        person: PartyId,
        shop: Option<&str>,
    ) -> Told<()> {
        let news = match shop {
            Some(shop) => json!({"partyId": person.to_string(), "shopId": shop}),
            None => json!({"partyId": person.to_string()}),
        };
        self.told(
            ctx,
            "merchants.PersonLeft",
            "person_left",
            (news, Value::Null),
        )
        .await?;
        Ok(())
    }

    /// `identity` has removed a device: its till stays without one, and its shift ends (MER-015).
    ///
    /// # Errors
    /// Where an answer does not come; the news is told again.
    pub async fn device_removed(&self, ctx: &mut Context, device: &str) -> Told<()> {
        let news = (json!({"deviceId": device}), Value::Null);
        self.told(ctx, "merchants.DeviceLeft", "person_left", news)
            .await?;
        Ok(())
    }

    /// The terms of a merchant now, for `movement` and `settlement`.
    ///
    /// # Errors
    /// `WLT-0004` for a merchant that does not exist.
    pub async fn terms(&self, ctx: &mut Context, merchant: MerchantId) -> Told<Terms> {
        let facts = self.facts(ctx, &merchant.to_string()).await?;
        let wallet = facts.get("walletId").and_then(Value::as_str);
        Ok(Terms {
            party: read_id(text(&facts, "partyId")?)?,
            state: text(&facts, "state")?.to_owned(),
            timing: text(&facts, "timing")?.to_owned(),
            wallet: wallet.map(read_id).transpose()?,
        })
    }
}

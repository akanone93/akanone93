// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Float: balance, warning, prediction and the two preparations (AGT-030..036). This module
//! moves no money: it only asks `movement` for a quote.

use kit_contract::{Admitted, Principal};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, OutletId, WalletId};

use crate::change::change;
use crate::core::{Need, Outlet, code, money, person, read_id, tell};
use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::queries::{
    Bound, HourFlow, InsertFlow, KeepQuote, PayoutRef, RebalanceQuoted, SetWarned, Spent, Warned,
};
use crate::{
    AgentError, AgentEvent, AgentFix, AgentFloatLevel, AgentFloatLow, AgentFloatWay,
    AgentLocationSource, AgentModule, AgentQuote, Answer, Counter, GetFloatRequest,
    GetFloatResponse, Outside, PrepareFloatTransferRequest, PrepareFloatTransferResponse,
    PrepareFloatWithdrawalRequest, PrepareFloatWithdrawalResponse, QuoteAsk, Unanswered, Values,
    op,
};

/// Where the money of a preparation goes.
enum Target {
    Float(WalletId, Counter),
    Account(String),
}

impl<O: Outside> AgentModule<O> {
    /// The average daily net float spent times `floatLowDays`, at least the minimum (AGT-031).
    async fn threshold(
        &self,
        ctx: &mut Context,
        outlet: &str,
        values: &Values,
    ) -> Result<i64, Fault> {
        let days = i64::from(values.float_history_days);
        let (spent, history) = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Spent>((outlet, days)).await?) })
            })
            .await?
            .ok_or(DAMAGED)?;
        let minimum = values.float_low_minimum;
        if history < 7 {
            return Ok(minimum);
        }
        let tenths = i128::from(spent).checked_mul(i128::from(values.float_low_tenths));
        let over = i128::from(history.min(days)).checked_mul(10);
        let wanted = tenths.zip(over).and_then(|(a, b)| a.checked_div(b));
        let wanted = wanted.and_then(|w| i64::try_from(w).ok()).ok_or(DAMAGED)?;
        Ok(wanted.max(minimum))
    }

    pub(crate) async fn level(
        &self,
        ctx: &mut Context,
        outlet: &str,
        wallet: WalletId,
    ) -> Result<AgentFloatLevel, Fault> {
        let values = self.values().await?;
        let threshold = self.threshold(ctx, outlet, &values).await?;
        Ok(match self.outside.balance(wallet).await {
            Ok(b) if b.stale => AgentFloatLevel::Unknown,
            Ok(b) if b.available_minor < threshold => AgentFloatLevel::Low,
            Ok(_) => AgentFloatLevel::Ok,
            Err(Unanswered) => AgentFloatLevel::Unknown,
        })
    }

    pub(crate) async fn float_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetFloat>,
        request: GetFloatRequest,
    ) -> Result<GetFloatResponse, Fault> {
        let principal = admitted.principal();
        let outlet = match principal.party() {
            Some(_) => {
                self.outlet_for(ctx, principal, request.outlet_id, Need::Right("view"))
                    .await?
            }
            None => {
                self.outlet_for_staff(ctx, principal, request.outlet_id)
                    .await?
            }
        };
        let wallet = outlet.float.ok_or(NOT_FOUND)?;
        let values = self.values().await?;
        let id = request.outlet_id.to_string();
        let threshold = self.threshold(ctx, &id, &values).await?;
        let balance = self.outside.balance(wallet).await?;
        let days = i64::from(values.float_history_days);
        let hours = ctx
            .read_boxed(|tx| {
                let id = &id;
                Box::pin(async move { Ok::<_, Fault>(tx.all::<HourFlow>((id, days)).await?) })
            })
            .await?;
        let mut left = balance.available_minor;
        let mut empty_at = None;
        for (hour, flow) in &hours {
            left = left.saturating_add(*flow);
            if left <= 0 {
                empty_at = Some(hour.0);
                break;
            }
        }
        let known = !hours.is_empty() && !balance.stale;
        Ok(GetFloatResponse {
            outlet_id: request.outlet_id,
            balance: Some(money(&values.currency, balance.available_minor)?),
            as_of: balance.as_of,
            stale: balance.stale,
            threshold: money(&values.currency, threshold)?,
            empty_at: empty_at.filter(|_| known),
            lasts_the_day: known && empty_at.is_none(),
            prediction_known: known,
            ways: [AgentFloatWay::BankTransfer, AgentFloatWay::AgentTransfer]
                .into_iter()
                .chain(values.float_loans.then_some(AgentFloatWay::Loan))
                .collect(),
            // An ID after a `:` is a code whatever digits it holds.
            float_reference: code(&format!("float:{}", request.outlet_id))?,
        })
    }

    /// Records what a completed movement did to a float, once for each movement.
    ///
    /// # Errors
    /// Where the database does not answer or does not know the outlet.
    pub async fn float_moved(
        &self,
        ctx: &mut Context,
        outlet: OutletId,
        movement: MovementId,
        at: Instant,
        net_minor: i64,
    ) -> Answer<()> {
        let (outlet, movement) = (outlet.to_string(), movement.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "agent.FloatMoved",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.FloatMoved"), |tx| {
            let (outlet, movement) = (&outlet, &movement);
            Box::pin(async move {
                let params = (movement.as_str(), outlet.as_str(), At(at), net_minor);
                Ok::<_, Fault>(tx.run::<InsertFlow>(params).await.map(|_| ())?)
            })
        })
        .await
        .map_err(|_| Unanswered)
    }

    /// Tells once that a float is low, and again only after it was well above (AGT-031).
    ///
    /// # Errors
    /// Where an answer does not come; an unknown balance changes nothing.
    pub async fn watch_float(&self, ctx: &mut Context, outlet: OutletId) -> Answer<()> {
        self.watch(ctx, outlet).await.map_err(|_| Unanswered)
    }

    async fn watch(&self, ctx: &mut Context, outlet_id: OutletId) -> Result<(), Fault> {
        let values = self.values().await?;
        let id = outlet_id.to_string();
        let found = ctx
            .read_boxed(|tx| {
                let id = &id;
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Warned>((id,)).await?) })
            })
            .await?;
        let Some((warned, Some(wallet))) = found else {
            return Ok(());
        };
        let balance = self.outside.balance(read_id(&wallet)?).await?;
        let threshold = self.threshold(ctx, &id, &values).await?;
        let margin = i128::from(threshold)
            .saturating_mul(i128::from(values.float_rearm_percent))
            .checked_div(100)
            .unwrap_or(i128::MAX);
        let rearm = i128::from(threshold).saturating_add(margin);
        let low = balance.available_minor < threshold;
        let high = i128::from(balance.available_minor) > rearm;
        if balance.stale || !(low && !warned || high && warned) {
            return Ok(());
        }
        let held = money(&values.currency, balance.available_minor)?;
        let limit = money(&values.currency, threshold)?;
        self.boundaries.step_boundary(Boundary::new(
            "agent.WatchFloat",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.WatchFloat"), |tx| {
            let id = &id;
            Box::pin(async move {
                // Only the run that changes the mark tells.
                if let Some((agent,)) = tx.optional::<SetWarned>((id, low)).await?
                    && low
                {
                    let agent_id = read_id(&agent)?;
                    let event = AgentFloatLow {
                        agent_id,
                        outlet_id,
                        balance: held,
                        threshold: limit,
                    };
                    tell(tx, id, AgentEvent::FloatLow(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The place of a money service of the app: a fresh, exact position near the outlet
    /// (AGT-021..023). On USSD there is no distance check (AGT-025).
    fn at_premises(
        &self,
        principal: &Principal,
        outlet: &Outlet,
        fix: &AgentFix,
        values: &Values,
    ) -> Result<(), Fault> {
        if principal.channel() == kit_contract::Channel::Ussd {
            return Ok(());
        }
        let now = self.clock.now();
        let age = now
            .unix_millis()
            .saturating_sub(fix.measured_at.unix_millis());
        let oldest = values.max_location_age_seconds.saturating_mul(1000);
        let latitude = crate::place::degrees(fix.latitude.reveal_for(&crate::core::Use), 90);
        let longitude = crate::place::degrees(fix.longitude.reveal_for(&crate::core::Use), 180);
        let usable = fix.source == AgentLocationSource::Device
            && (-60_000..=oldest).contains(&age)
            && (1..=values.max_accuracy_metres).contains(&fix.accuracy_metres);
        let place = latitude.zip(longitude).filter(|_| usable);
        let place = place.ok_or(AgentError::LocationNotUsable)?;
        let area = crate::application::class_of(values, &outlet.class)?
            .area
            .as_deref();
        let near = if let Some(corners) = area {
            crate::place::inside(place, corners)
        } else {
            let limit = values
                .max_distance_metres
                .saturating_add(fix.accuracy_metres);
            crate::place::within(place, outlet.place()?, limit)
        };
        if near {
            Ok(())
        } else {
            Err(AgentError::OutsidePremises.into())
        }
    }

    /// The request comes from the outlet: a bound device in the app, or on USSD the registered
    /// number after the PIN check, where the setting allows it (AGT-020, AGT-025).
    pub(crate) async fn at_the_outlet(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        outlet: &Outlet,
        values: &Values,
    ) -> Result<(), Fault> {
        if principal.channel() == kit_contract::Channel::Ussd {
            let actor = person(principal)?;
            let number = outlet.ussd.as_deref().filter(|_| values.ussd_cash_services);
            return match number {
                Some(n) if self.outside.registered_number(actor, n).await? => Ok(()),
                _ => Err(AgentError::DeviceNotBound.into()),
            };
        }
        let device = principal
            .device()
            .ok_or(AgentError::DeviceNotBound)?
            .id
            .to_string();
        let id = outlet.id.to_string();
        let bound = ctx
            .read_boxed(|tx| {
                let (device, id) = (&device, &id);
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Bound>((device, id)).await?) })
            })
            .await?;
        if bound == Some((true,)) {
            Ok(())
        } else {
            Err(AgentError::DeviceNotBound.into())
        }
    }

    pub(crate) async fn serving(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        outlet: &Outlet,
        fix: &AgentFix,
        values: &Values,
    ) -> Result<(), Fault> {
        if outlet.agent_state != "active" || outlet.state != "open" {
            return Err(AgentError::OutletNotAvailable.into());
        }
        self.at_the_outlet(ctx, principal, outlet, values).await?;
        let near = self.at_premises(principal, outlet, fix, values);
        if matches!(near, Err(Fault::Own(AgentError::OutsidePremises))) {
            self.signal(ctx, "distance", &outlet.id.to_string()).await?;
        }
        near
    }

    /// Asks `movement` for a quote and refuses what the float does not cover (AGT-036).
    async fn quoted(
        &self,
        ctx: &mut Context,
        outlet: &Outlet,
        principal: &Principal,
        amount: kit_money::Money,
        to: Target,
        values: &Values,
    ) -> Result<AgentQuote, Fault> {
        let minor = amount.minor_units();
        if amount.currency().code() != values.currency || minor <= 0 {
            return Err(GeneralError::InvalidRequest { field: "amount" }.into());
        }
        let from = outlet.float.ok_or(AgentError::FloatTooLow)?;
        let (to, there, account) = match to {
            Target::Float(wallet, outlet) => (Some(wallet), Some(outlet), None),
            Target::Account(account) => (None, None, Some(account)),
        };
        self.boundaries.step_boundary(Boundary::new(
            "agent.PrepareFloat",
            "quote",
            Moment::BeforeSending,
        ));
        let ask = QuoteAsk {
            service: crate::Service::Float,
            here: self.named(ctx, outlet).await?,
            there,
            customer: None,
            payer_code: None,
            from,
            to,
            account,
            amount_minor: minor,
            actor: person(principal)?,
            channel: principal.channel(),
        };
        let quote = self
            .outside
            .quote(ask)
            .await?
            .ok_or(GeneralError::NotAllowed)?;
        if quote.fee_minor < 0 || quote.tax_minor < 0 {
            return Err(DAMAGED);
        }
        let total = minor
            .checked_add(quote.fee_minor)
            .and_then(|t| t.checked_add(quote.tax_minor));
        let total = total.ok_or(DAMAGED)?;
        let balance = self.outside.balance(from).await?;
        if balance.stale || balance.available_minor < total {
            return Err(AgentError::FloatTooLow.into());
        }
        let shown = |m| money(&values.currency, m);
        Ok(AgentQuote {
            quote_id: kit_ids::QuoteId::parse(&quote.id).map_err(|_| DAMAGED)?,
            amount,
            fee: shown(quote.fee_minor)?,
            tax: shown(quote.tax_minor)?,
            total: shown(total)?,
            commission: None,
        })
    }

    pub(crate) async fn float_transfer(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareFloatTransfer>,
        r: PrepareFloatTransferRequest,
    ) -> Result<PrepareFloatTransferResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("float"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        self.serving(ctx, principal, &outlet, &r.fix, &values)
            .await?;
        if outlet.lapsed {
            return Err(AgentError::TrainingRequired.into());
        }
        // The receiver is named by the sender; nothing of it is shown.
        let (receiver, _) = self.outlet(ctx, r.to_outlet_id, "").await?;
        if receiver.agent_state != "active"
            || receiver.state == "suspended"
            || receiver.id == outlet.id
        {
            return Err(AgentError::OutletNotAvailable.into());
        }
        let float = receiver.float.ok_or(AgentError::OutletNotAvailable)?;
        let to = Target::Float(float, self.named(ctx, &receiver).await?);
        let quote = self
            .quoted(ctx, &outlet, principal, r.amount, to, &values)
            .await?;
        let quote = &quote;
        let (from, into) = (outlet.id.to_string(), receiver.id.to_string());
        let minor = r.amount.minor_units();
        let (from, into) = (&*from, &*into);
        change!(self, ctx, once, "agent.PrepareFloatTransfer", tx => {
            let id = quote.quote_id.to_string();
            let linked = (from, into, minor, id.as_str());
            tx.optional::<RebalanceQuoted>(linked).await?;
            tx.run::<KeepQuote>((id.as_str(), from)).await?;
            PrepareFloatTransferResponse { quote: quote.clone() }
        })
    }

    /// Only to the verified payout account, for the agent or an assistant with `manage`.
    pub(crate) async fn float_withdrawal(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareFloatWithdrawal>,
        r: PrepareFloatWithdrawalRequest,
    ) -> Result<PrepareFloatWithdrawalResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("manage"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        self.serving(ctx, principal, &outlet, &r.fix, &values)
            .await?;
        let row = outlet.row;
        let account = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<PayoutRef>((row,)).await?) })
            })
            .await?
            .and_then(|(account,)| account)
            .ok_or(NOT_FOUND)?;
        if !self
            .outside
            .verified_account(outlet.agent, &account)
            .await?
        {
            return Err(GeneralError::NotAllowed.into());
        }
        let quote = self
            .quoted(
                ctx,
                &outlet,
                principal,
                r.amount,
                Target::Account(account),
                &values,
            )
            .await?;
        let quote = &quote;
        let from = outlet.id.to_string();
        let from = &*from;
        change!(self, ctx, once, "agent.PrepareFloatWithdrawal", tx => {
            let id = quote.quote_id.to_string();
            tx.run::<KeepQuote>((id.as_str(), from)).await?;
            PrepareFloatWithdrawalResponse { quote: quote.clone() }
        })
    }
}

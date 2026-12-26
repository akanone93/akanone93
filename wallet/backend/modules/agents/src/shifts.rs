// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Shifts, the cash book and the daily closing (AGT-090..095). The rules stand in the database.

use kit_contract::{Admitted, Principal, Token};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_ids::OutletId;
use kit_money::Money;

use crate::change::change;
use crate::core::{Need, Outlet, person, read, read_id};
use crate::fault::{DAMAGED, Fault, NOT_FOUND, settled};
use crate::once::Once;
use crate::queries::{
    CashBook, CloseDayOf, CloseShiftOf, OnDuty, OpenShiftOf, RecordEntry, ShiftOf,
};
use crate::{
    AgentCashEntryKind, AgentError, AgentModule, CloseDayRequest, CloseDayResponse,
    CloseShiftRequest, CloseShiftResponse, GetCashBookRequest, GetCashBookResponse,
    OpenShiftRequest, OpenShiftResponse, Outside, RecordCashEntryRequest, RecordCashEntryResponse,
    op,
};

/// The one count of a drawer, in the currency of the float.
fn counted(counts: &[Money], currency: &str) -> Result<i64, Fault> {
    match counts {
        [one] if one.currency().code() == currency && one.minor_units() >= 0 => {
            Ok(one.minor_units())
        }
        _ => Err(GeneralError::InvalidRequest { field: "count" }.into()),
    }
}

impl<O: Outside> AgentModule<O> {
    /// Refuses an assistant outside the own hours (AGT-090).
    pub(crate) async fn on_duty(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        outlet: &Outlet,
    ) -> Result<(), Fault> {
        let offset = self.values().await?.utc_offset_seconds;
        let (id, actor) = (outlet.id.to_string(), person(principal)?.to_string());
        let now = At(self.clock.now());
        let duty = ctx
            .read_boxed(|tx| {
                let (id, actor) = (&id, &actor);
                Box::pin(async move {
                    Ok::<_, Fault>(tx.optional::<OnDuty>((id, actor, now, offset)).await?)
                })
            })
            .await?;
        if duty == Some((true,)) {
            Ok(())
        } else {
            Err(AgentError::AssistantLimit.into())
        }
    }

    pub(crate) async fn open_shift_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::OpenShift>,
        r: OpenShiftRequest,
    ) -> Result<OpenShiftResponse, Fault> {
        let principal = admitted.principal();
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("cash"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        self.on_duty(ctx, principal, &outlet).await?;
        self.serving(ctx, principal, &outlet, &r.fix, &values)
            .await?;
        if outlet.lapsed {
            return Err(crate::AgentError::TrainingRequired.into());
        }
        let device = principal.device().ok_or(AgentError::DeviceNotBound)?;
        let device = device.id.to_string();
        let minor = counted(&r.opening_count, &values.currency)?;
        let actor = person(principal)?.to_string();
        let (id, now) = (r.outlet_id.to_string(), At(self.clock.now()));
        let (id, actor, device, values) = (&*id, &*actor, &*device, &values);
        change!(self, ctx, once, "agent.OpenShift", tx => {
            let params = (id, actor, device, minor, &*values.currency, now,
                values.utc_offset_seconds);
            let (outcome, answer) = tx.optional::<OpenShiftOf>(params).await?.ok_or(DAMAGED)?;
            settled(&outcome)?;
            read::<OpenShiftResponse>(answer.as_deref().ok_or(DAMAGED)?)?
        })
    }

    /// The outlet of the own shift, for a person who still holds the right there.
    async fn own_shift(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        shift: &str,
    ) -> Result<Outlet, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<ShiftOf>((shift,)).await?) })
            })
            .await?;
        let (outlet, party) = found.ok_or(NOT_FOUND)?;
        if party != person(principal)?.to_string() {
            return Err(NOT_FOUND);
        }
        let outlet: OutletId = read_id(&outlet)?;
        self.outlet_for(ctx, principal, outlet, Need::Right("cash"))
            .await
    }

    pub(crate) async fn close_shift_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CloseShift>,
        r: CloseShiftRequest,
    ) -> Result<CloseShiftResponse, Fault> {
        let principal = admitted.principal();
        self.own_shift(ctx, principal, r.shift_id.as_str()).await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        let minor = counted(&r.closing_count, &values.currency)?;
        let actor = person(principal)?.to_string();
        let note = r.note_ref.as_ref().map(ToString::to_string);
        let now = At(self.clock.now());
        let (shift, actor, note) = (r.shift_id.as_str(), &*actor, note.as_deref());
        let values = &values;
        change!(self, ctx, once, "agent.CloseShift", tx => {
            let params = (shift, actor, minor, &*values.currency, note, values.difference_alert, now);
            let (outcome, answer) = tx.optional::<CloseShiftOf>(params).await?.ok_or(DAMAGED)?;
            settled(&outcome)?;
            read::<CloseShiftResponse>(answer.as_deref().ok_or(DAMAGED)?)?
        })
    }

    pub(crate) async fn record_entry_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RecordCashEntry>,
        r: RecordCashEntryRequest,
    ) -> Result<RecordCashEntryResponse, Fault> {
        use AgentCashEntryKind as Kind;
        let principal = admitted.principal();
        self.own_shift(ctx, principal, r.shift_id.as_str()).await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        let amount = r.amount.minor_units();
        // The entries of services follow from completed movements only.
        let (kind, sign) = match r.kind {
            Kind::FloatIn => ("float_in", 1),
            Kind::BankWithdrawal => ("bank_withdrawal", 1),
            Kind::OwnerAdd => ("owner_add", 1),
            Kind::FloatOut => ("float_out", -1),
            Kind::BankDeposit => ("bank_deposit", -1),
            Kind::OwnerTake => ("owner_take", -1),
            Kind::Correction => ("correction", 0),
            _ => return Err(GeneralError::InvalidRequest { field: "kind" }.into()),
        };
        let signed = match sign {
            0 if amount != 0 => Some(amount),
            0 => None,
            sign => amount.checked_mul(sign).filter(|_| amount > 0),
        };
        let signed = signed.ok_or(GeneralError::InvalidRequest { field: "amount" })?;
        if r.amount.currency().code() != values.currency {
            return Err(GeneralError::InvalidRequest { field: "amount" }.into());
        }
        let actor = person(principal)?.to_string();
        let movement = r.movement_id.as_ref().map(ToString::to_string);
        let now = At(self.clock.now());
        let (shift, actor, movement) = (r.shift_id.as_str(), &*actor, movement.as_deref());
        let values = &values;
        change!(self, ctx, once, "agent.RecordCashEntry", tx => {
            let params = (shift, actor, kind, signed, &*values.currency, movement, now,
                values.utc_offset_seconds);
            let (outcome, answer) = tx.optional::<RecordEntry>(params).await?.ok_or(DAMAGED)?;
            settled(&outcome)?;
            read::<RecordCashEntryResponse>(answer.as_deref().ok_or(DAMAGED)?)?
        })
    }

    pub(crate) async fn close_day_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CloseDay>,
        r: CloseDayRequest,
    ) -> Result<CloseDayResponse, Fault> {
        let principal = admitted.principal();
        self.outlet_for(ctx, principal, r.outlet_id, Need::Right("manage"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let offset = self.values().await?.utc_offset_seconds;
        let (id, date) = (r.outlet_id.to_string(), r.business_date.to_string());
        let (id, date, now) = (&*id, &*date, At(self.clock.now()));
        change!(self, ctx, once, "agent.CloseDay", tx => {
            let (outcome, answer) = tx.optional::<CloseDayOf>((id, date, now, offset)).await?
                .ok_or(DAMAGED)?;
            settled(&outcome)?;
            read::<CloseDayResponse>(answer.as_deref().ok_or(DAMAGED)?)?
        })
    }

    pub(crate) async fn cash_book_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCashBook>,
        r: GetCashBookRequest,
    ) -> Result<GetCashBookResponse, Fault> {
        let principal = admitted.principal();
        // An assistant sees the own shifts only (AGT-090).
        let only = if let Some(actor) = principal.party() {
            let need = Need::Right("cash");
            let outlet = self.outlet_for(ctx, principal, r.outlet_id, need).await?;
            (outlet.agent != actor).then(|| actor.to_string())
        } else {
            self.outlet_for_staff(ctx, principal, r.outlet_id).await?;
            None
        };
        let id = r.outlet_id.to_string();
        let from = r.from_date.map(|d| d.to_string());
        let to = r.to_date.map(|d| d.to_string());
        let after = r.page_token.as_ref().map(Token::as_str);
        if after.is_some_and(|t| kit_contract::UuidText::parse(t).is_err()) {
            return Err(GeneralError::InvalidRequest { field: "pageToken" }.into());
        }
        let found = ctx
            .read_boxed(|tx| {
                let params = (&*id, only.as_deref(), from.as_deref(), to.as_deref(), after);
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<CashBook>(params).await?) })
            })
            .await?;
        read(&found.ok_or(DAMAGED)?.0)
    }
}

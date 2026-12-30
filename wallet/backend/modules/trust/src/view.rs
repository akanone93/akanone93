// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a stop looks like to whoever reads it.

use kit_contract::{Admitted, Base64, Code};
use kit_db::{At, RowId};
use kit_ids::{DeviceId, PartyId, StopOrderId};

use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::ports::Ports;
use crate::{
    GetEmergencyStopRequest, GetEmergencyStopResponse, TrustStep, TrustStepState, TrustStop,
    TrustStopBy, TrustStopReason, TrustStopState, TrustStopStep, op,
};

/// The columns of `queries/stop_row.sql`.
pub(crate) type Protection = (
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<RowId>,
    Option<RowId>,
    Option<At>,
    Option<At>,
    bool,
    Option<RowId>,
    Option<Vec<u8>>,
    i64,
    Option<At>,
    Option<RowId>,
);

/// The row of a protection with names.
pub(crate) struct Stop {
    pub(crate) state: TrustStopState,
    pub(crate) no: i64,
    pub(crate) by: Option<TrustStopBy>,
    channel: Option<String>,
    reason: Option<TrustStopReason>,
    pub(crate) device: Option<RowId>,
    pub(crate) stopped_at: Option<At>,
    undo_until: Option<At>,
    pub(crate) undo_open: bool,
    pub(crate) order_id: Option<RowId>,
    order: Option<Vec<u8>>,
    pub(crate) lift_no: i64,
    lift_at: Option<At>,
    lift_device: Option<RowId>,
}

/// The value of a list of codes that the database holds.
pub(crate) fn coded<T: Copy>(
    all: &[T],
    code: fn(T) -> &'static str,
    word: &str,
) -> Result<T, Fault> {
    let found = all.iter().copied().find(|value| code(*value) == word);
    found.ok_or(Fault::Damaged("code"))
}

pub(crate) fn stop(found: Option<Protection>) -> Result<Option<Stop>, Fault> {
    let Some(found) = found else {
        return Ok(None);
    };
    let by = found.2.as_deref();
    let by = by.map(|w| coded(TrustStopBy::ALL, TrustStopBy::code, w));
    let reason = found.4.as_deref();
    let reason = reason.map(|w| coded(TrustStopReason::ALL, TrustStopReason::code, w));
    Ok(Some(Stop {
        state: coded(TrustStopState::ALL, TrustStopState::code, &found.0)?,
        no: found.1,
        by: by.transpose()?,
        channel: found.3,
        reason: reason.transpose()?,
        device: found.5,
        stopped_at: found.7,
        undo_until: found.8,
        undo_open: found.9,
        order_id: found.10,
        order: found.11,
        lift_no: found.12,
        lift_at: found.13,
        lift_device: found.14,
    }))
}

fn device(id: RowId) -> Result<DeviceId, Fault> {
    DeviceId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("device"))
}

/// The answer for a party: `steps` are those of its present stop, `asking` is the phone that
/// reads, which alone learns until when it can take the stop back.
pub(crate) fn view(
    party: PartyId,
    stop: Option<Stop>,
    steps: Vec<(String, String, Option<At>, i32)>,
    asking: Option<DeviceId>,
) -> Result<TrustStop, Fault> {
    let none = TrustStop {
        party_id: party,
        state: TrustStopState::None,
        stop_by: None,
        channel: None,
        stopped_at: None,
        reason: None,
        order_id: None,
        order: None,
        lift_at: None,
        lift_device_id: None,
        steps: Vec::new(),
        undo_until: None,
    };
    let Some(stop) = stop.filter(|stop| stop.state != TrustStopState::None) else {
        return Ok(none);
    };
    let one_step = |(step, state, done, count): (String, String, Option<At>, i32)| {
        Ok::<_, Fault>(TrustStopStep {
            step: coded(TrustStep::ALL, TrustStep::code, &step)?,
            state: coded(TrustStepState::ALL, TrustStepState::code, &state)?,
            done_at: done.map(|at| at.0),
            count: u32::try_from(count).map_err(|_| Fault::Damaged("count"))?,
        })
    };
    let order = stop.order.map(|bytes| {
        let text = String::from_utf8(bytes).map_err(|_| Fault::Damaged("order"))?;
        Base64::parse(&text).map_err(|_| Fault::Damaged("order"))
    });
    let order_id = stop
        .order_id
        .map(|id| StopOrderId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("order")));
    let own = asking.is_some() && stop.device.map(device).transpose()? == asking;
    let undo = own && stop.undo_open && stop.state == TrustStopState::Active;
    let channel = stop.channel.as_deref().map(Code::parse).transpose();
    Ok(TrustStop {
        state: stop.state,
        stop_by: stop.by,
        channel: channel.map_err(|_| Fault::Damaged("channel"))?,
        stopped_at: stop.stopped_at.map(|at| at.0),
        reason: stop.reason,
        order_id: order_id.transpose()?,
        order: order.transpose()?,
        lift_at: stop.lift_at.map(|at| at.0),
        lift_device_id: stop.lift_device.map(device).transpose()?,
        steps: steps.into_iter().map(one_step).collect::<Result<_, _>>()?,
        undo_until: stop.undo_until.filter(|_| undo).map(|at| at.0),
        ..none
    })
}

/// Reads the answer for a party inside a reading or a changing transaction.
macro_rules! load {
    ($transaction:expr, $party:expr, $asking:expr) => {{
        let party: kit_ids::PartyId = $party;
        let id = crate::module::row(party.to_bytes());
        let found = $transaction
            .optional::<crate::queries::StopRow>((id,))
            .await?;
        let found = crate::view::stop(found)?;
        let steps = match &found {
            Some(stop) => {
                $transaction
                    .all::<crate::queries::Steps>((id, stop.no))
                    .await?
            }
            None => Vec::new(),
        };
        crate::view::view(party, found, steps, $asking)?
    }};
}

impl<P: Ports> TrustModule<P> {
    /// The present stop of a party, read in a transaction of its own.
    pub(crate) async fn present(
        &self,
        ctx: &mut kit_db::Context,
        party: PartyId,
        asking: Option<DeviceId>,
    ) -> Result<TrustStop, Fault> {
        ctx.read_boxed(|rx| Box::pin(async move { Ok::<_, Fault>(load!(rx, party, asking)) }))
            .await
    }

    /// The row of a protection, if the party has one.
    pub(crate) async fn protection(
        &self,
        ctx: &mut kit_db::Context,
        party: PartyId,
    ) -> Result<Option<Stop>, Fault> {
        let id = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<crate::queries::StopRow>((id,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        stop(found)
    }

    pub(crate) async fn get_stop(
        &self,
        ctx: &mut kit_db::Context,
        admitted: &Admitted<op::GetEmergencyStop>,
        request: GetEmergencyStopRequest,
    ) -> Result<GetEmergencyStopResponse, Fault> {
        let principal = admitted.principal();
        let (party, _) = self.whose(principal, request.party_id).await?;
        let asking = principal.device().map(|device| device.id);
        let stop = self.present(ctx, party, asking).await?;
        Ok(GetEmergencyStopResponse { stop })
    }
}

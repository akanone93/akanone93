// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The finder, the genuine check and reports of closed outlets (AGT-100, AGT-102, AGT-103).
//! What is asked here comes from anybody: the answers carry no amount and no ID of a person.

use kit_contract::Admitted;
use kit_db::{At, Cause, Context, DbError};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};

use crate::core::{Use, read};
use crate::fault::{DAMAGED, Fault};
use crate::once::Once;
use crate::queries::{CheckNumber, FindOutletsNear, RefreshLevels, ReportClosed, ReportsDue};
use crate::{
    AgentError, AgentModule, CheckOutletRequest, CheckOutletResponse, FindOutletsRequest,
    FindOutletsResponse, Outside, ReportOutletRequest, ReportOutletResponse, Values, op,
};

const DAY_MILLIS: i64 = 86_400_000;

impl<O: Outside> AgentModule<O> {
    /// The start of the day in which reports count.
    fn day_ago(&self) -> Result<At, Fault> {
        let millis = self.clock.now().unix_millis().saturating_sub(DAY_MILLIS);
        kit_ids::Instant::from_unix_millis(millis)
            .map(At)
            .map_err(|_| DAMAGED)
    }

    pub(crate) async fn find_outlets_of(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::FindOutlets>,
        r: FindOutletsRequest,
    ) -> Result<FindOutletsResponse, Fault> {
        let wrong = |field| Fault::General(GeneralError::InvalidRequest { field });
        let latitude = crate::place::degrees(r.latitude.reveal_for(&Use), 90)
            .ok_or_else(|| wrong("latitude"))?;
        let longitude = crate::place::degrees(r.longitude.reveal_for(&Use), 180)
            .ok_or_else(|| wrong("longitude"))?;
        let cosine = crate::place::cosine_millionths(latitude).ok_or(DAMAGED)?;
        let values = self.values().await?;
        let service = r.service.map(crate::Kind::code);
        let (since, most) = (self.day_ago()?, i64::from(values.finder_max));
        let needed = i64::from(values.closed_reports);
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let params = (latitude, longitude, cosine, service, most, since, needed);
                    Ok::<_, Fault>(tx.optional::<FindOutletsNear>(params).await?)
                })
            })
            .await?;
        read(&found.ok_or(DAMAGED)?.0)
    }

    pub(crate) async fn check_outlet_of(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::CheckOutlet>,
        r: CheckOutletRequest,
    ) -> Result<CheckOutletResponse, Fault> {
        let number = r.outlet_number.as_ref().map(kit_contract::Token::as_str);
        let code = r.code_id.as_ref().map(ToString::to_string);
        if number.is_none() && code.is_none() {
            let field = "outletNumber";
            return Err(GeneralError::InvalidRequest { field }.into());
        }
        let needed = i64::from(self.values().await?.closed_reports);
        let since = self.day_ago()?;
        let found = ctx
            .read_boxed(|tx| {
                let code = code.as_deref();
                Box::pin(async move {
                    let params = (number, code, since, needed);
                    Ok::<_, Fault>(tx.optional::<CheckNumber>(params).await?)
                })
            })
            .await?;
        let (outcome, answer) = found.ok_or(DAMAGED)?;
        match outcome.as_str() {
            "OK" => read(answer.as_deref().ok_or(DAMAGED)?),
            "WLT-2065" => Err(AgentError::OutletCodeVoid.into()),
            _ => Err(AgentError::OutletUnknown.into()),
        }
    }

    pub(crate) async fn report_outlet_of(
        &self,
        tx: &mut kit_db::Tx<'_>,
        admitted: &Admitted<op::ReportOutlet>,
        r: ReportOutletRequest,
    ) -> Result<ReportOutletResponse, Fault> {
        // Reports are counted by person, or by the device that the platform asserts.
        let principal = admitted.principal();
        let party = principal
            .party()
            .map(|party| party.to_string())
            .or_else(|| principal.device().map(|device| device.id.to_string()))
            .ok_or(GeneralError::NotAuthenticated)?;
        let once = Once::of(admitted, &r)?;
        if let Some(first) = once.take(tx).await? {
            return Ok(first);
        }
        let now = At(self.clock.now());
        let params = (
            r.outlet_number.as_str(),
            &*party,
            r.reason_code.as_str(),
            now,
        );
        let found = tx.optional::<ReportClosed>(params).await?;
        let counted = match found.ok_or(DAMAGED)?.0.as_str() {
            "COUNTED" => true,
            "NOT_COUNTED" => false,
            _ => return Err(AgentError::OutletUnknown.into()),
        };
        let answer = ReportOutletResponse { counted };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Renews the level of cash of open outlets and sends reported ones to review.
    pub(crate) async fn public_figures(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        let now = At(self.clock.now());
        let (low, high) = values.cash_class_thresholds;
        let needed = i64::from(values.closed_reports);
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "public", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            Box::pin(async move {
                tx.optional::<RefreshLevels>((now, low, high, page)).await?;
                tx.optional::<ReportsDue>((now, needed)).await?;
                Ok::<_, DbError>(())
            })
        })
        .await?;
        Ok(())
    }
}

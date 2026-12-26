// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Paid places of the list (`MKT-060`), set and ended by two of the staff. The database holds
//! the rules; no price and no money is booked here.

use kit_contract::Admitted;
use kit_db::Tx;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::module::two_staff;
use crate::once::Once;
use crate::queries::PutPaidPlaceRow;
use crate::{Fault, MarketError, MarketModule, PutPaidPlaceRequest, PutPaidPlaceResponse, op};

impl MarketModule {
    pub(crate) async fn paid_place(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutPaidPlace>,
        request: &PutPaidPlaceRequest,
    ) -> Result<PutPaidPlaceResponse, Fault> {
        let (staff, second) = two_staff(admitted)?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let app = request.mini_app_id.to_string();
        let category = request.category.as_ref().map_or("", |c| c.as_str());
        let starts = request.starts_at.map(|at| at.to_string());
        let ends = request.ends_at.map(|at| at.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "market.PutPaidPlace",
            "put_paid_place",
            Moment::BeforeChange,
        ));
        let values = (
            &*app,
            category,
            starts.as_deref(),
            ends.as_deref(),
            request.end_now,
            i64::from(request.etag),
            &*staff,
            &*second,
            request.reason_code.as_str(),
        );
        let row = tx.optional::<PutPaidPlaceRow>(values).await?;
        let (outcome, etag, starts, ends) = row.ok_or(Fault::Damaged("place"))?;
        match outcome.as_str() {
            "DONE" => {}
            "NO_APP" => return Err(MarketError::PartnerNotFound.into()),
            "CHANGED" => return Err(Fault::changed()),
            "BAD_START" => return Err(Fault::invalid("starts_at")),
            "BAD_END" => return Err(Fault::invalid("ends_at")),
            "BAD_CATEGORY" => return Err(Fault::invalid("category")),
            "STOPPED" => return Err(MarketError::ServiceStopped.into()),
            "NOT_LIVE" => return Err(MarketError::VersionNotApproved.into()),
            _ => return Err(Fault::Damaged("outcome")),
        }
        let time = |text: Option<String>| {
            let at = text.and_then(|text| Instant::parse(&text).ok());
            at.ok_or(Fault::Damaged("time"))
        };
        let answer = PutPaidPlaceResponse {
            etag: etag
                .and_then(|etag| u32::try_from(etag).ok())
                .ok_or(Fault::Damaged("etag"))?,
            starts_at: time(starts)?,
            ends_at: time(ends)?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}

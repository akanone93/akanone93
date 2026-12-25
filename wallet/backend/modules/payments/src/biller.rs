// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A biller as it is stored: what customers see, and the rules that a payment has to keep.

use kit_contract::Wire;
use kit_ids::BillerId;

use crate::fault::Fault;
use crate::queries::BillerById;
use crate::{PaymentBiller, PaymentBillerSource, PaymentBillerState, PaymentError};

/// A stored biller.
#[expect(dead_code, reason = "used by the next part")]
pub(crate) struct Biller {
    pub(crate) shown: PaymentBiller,
    pub(crate) external_code: String,
    pub(crate) version: i32,
    pub(crate) set_by: Option<String>,
    pub(crate) currency: String,
    pub(crate) minimum: Option<i64>,
    pub(crate) maximum: Option<i64>,
    pub(crate) partial: bool,
    pub(crate) overpay: bool,
}

pub(crate) fn source_word(source: PaymentBillerSource) -> &'static str {
    source.code()
}

/// The stored view with the ID, source and state that count.
pub(crate) fn view(
    id: &str,
    details: &str,
    source: &str,
    state: &str,
) -> Result<PaymentBiller, Fault> {
    let damaged = || Fault::Damaged("biller");
    let value = serde_json::from_str(details).map_err(|_| damaged())?;
    let mut shown = PaymentBiller::accept(value).map_err(|_| damaged())?;
    shown.biller_id = BillerId::parse(id).map_err(|_| damaged())?;
    shown.source = PaymentBillerSource::of(source).ok_or_else(damaged)?;
    shown.state = PaymentBillerState::of(state).ok_or_else(damaged)?;
    Ok(shown)
}

/// The biller with this ID; an unknown one is not available.
pub(crate) async fn load(rx: &mut impl Reader, id: &str) -> Result<Biller, Fault> {
    let row = rx.biller(id).await?;
    let row = row.ok_or(Fault::Own(PaymentError::BillerNotAvailable))?;
    let (details, source, state, external_code, version, set_by, _fee, currency) =
        (row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7);
    Ok(Biller {
        shown: view(id, &details, &source, &state)?,
        external_code,
        version,
        set_by,
        currency,
        minimum: row.8,
        maximum: row.9,
        partial: row.10,
        overpay: row.11,
    })
}

type Row = <BillerById as kit_db::Query>::Row;

/// A read or a transaction.
pub(crate) trait Reader: Send {
    fn biller<'a>(
        &'a mut self,
        id: &'a str,
    ) -> impl Future<Output = Result<Option<Row>, Fault>> + Send;
}

impl Reader for kit_db::Rx<'_> {
    async fn biller<'a>(&'a mut self, id: &'a str) -> Result<Option<Row>, Fault> {
        Ok(self.optional::<BillerById>((id,)).await?)
    }
}

impl Reader for kit_db::Tx<'_> {
    async fn biller<'a>(&'a mut self, id: &'a str) -> Result<Option<Row>, Fault> {
        Ok(self.all::<BillerById>((id,)).await?.into_iter().next())
    }
}

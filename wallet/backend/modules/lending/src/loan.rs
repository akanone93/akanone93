// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored loan.

use kit_db::{Context, Tx};
use kit_ids::{LoanId, PartyId};
use kit_money::{Currency, Money};
use serde::Deserialize;

use crate::LendingModule;
use crate::fault::Fault;
use crate::offer::Line;
use crate::queries::ReadLoan;

#[derive(Clone, Deserialize)]
pub(crate) struct Loan {
    pub(crate) id: String,
    pub(crate) borrower: String,
    pub(crate) product_code: String,
    pub(crate) product_version: u32,
    pub(crate) currency: String,
    pub(crate) principal: i64,
    pub(crate) paid_out: i64,
    pub(crate) total_cost: i64,
    pub(crate) payout_target: String,
    pub(crate) term: u32,
    pub(crate) planned_payout: String,
    pub(crate) cancellation_days: u32,
    pub(crate) first_due_days: u16,
    pub(crate) schedule: Vec<Line>,
    pub(crate) state: String,
    pub(crate) outstanding: i64,
    pub(crate) interest_due: i64,
    pub(crate) penalty_due: i64,
    pub(crate) costs_due: i64,
    pub(crate) accrued_to: Option<String>,
    pub(crate) period_fraction: String,
    pub(crate) period_posted: i64,
    pub(crate) disbursed_on: Option<String>,
    pub(crate) auto_state: String,
    pub(crate) auto_source: Option<String>,
    pub(crate) auto_partial: bool,
    pub(crate) mandate_ref: Option<String>,
    pub(crate) version: i64,
    pub(crate) party_id: String,
    pub(crate) frozen: bool,
    pub(crate) penalty_stopped: bool,
    pub(crate) paused_until: Option<String>,
    pub(crate) day_done: Option<String>,
    pub(crate) days_late: u32,
    pub(crate) arrears_class: Option<String>,
    pub(crate) penalty_to: Option<String>,
    pub(crate) penalty_fraction: Option<String>,
    #[serde(default)]
    pub(crate) penalty_total: i64,
}

impl Loan {
    pub(crate) fn id(&self) -> Result<LoanId, Fault> {
        LoanId::parse(&self.id).map_err(|_| Fault::Damaged)
    }

    pub(crate) fn borrower(&self) -> Result<PartyId, Fault> {
        PartyId::parse(&self.borrower).map_err(|_| Fault::Damaged)
    }

    pub(crate) fn money(&self, amount: i64) -> Result<Money, Fault> {
        let currency = Currency::parse(&self.currency).map_err(|_| Fault::Damaged)?;
        Ok(Money::new(currency, amount))
    }
}

pub(crate) async fn read_loan(tx: &mut Tx<'_>, id: &str) -> Result<Loan, Fault> {
    let found = tx.optional::<ReadLoan>((&[id],)).await?;
    let (text,) = found.ok_or_else(Fault::not_found)?;
    serde_json::from_str(&text).map_err(|_| Fault::Damaged)
}

impl LendingModule {
    pub(crate) async fn loan(&self, ctx: &mut Context, id: LoanId) -> Result<Loan, Fault> {
        let id = id.to_string();
        let found = ctx
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadLoan>((&[&*id],)).await?) })
            })
            .await?;
        let (text,) = found.ok_or_else(Fault::not_found)?;
        serde_json::from_str(&text).map_err(|_| Fault::Damaged)
    }
}

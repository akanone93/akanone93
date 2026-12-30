// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An offer (LND-030, LND-031): its figures, its content and how it is shown.

use jiff::Span;
use jiff::civil::Date;
use kit_contract::{Code, Hash, Token};
use kit_ids::{CalendarDate, Instant};
use kit_money::{Currency, Money, Ppm};
use serde::{Deserialize, Serialize};

use crate::cost::{self, CostMethod};
use crate::fault::Fault;
use crate::product::{GuarantorNeed, Product, Terms};
use crate::schedule::{Schedule, schedule};
use crate::{LendingCostMethod, LendingInstalment, LendingOffer};

/// The days to the first due date of an offer where the settings allow it.
const USUAL_FIRST_DUE: u16 = 30;

/// One instalment as it is stored.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Line {
    pub(crate) n: u32,
    pub(crate) due: String,
    pub(crate) pay: String,
    pub(crate) principal: i64,
    pub(crate) interest: i64,
    pub(crate) fees: i64,
    pub(crate) outstanding: i64,
    /// Whether the interest was cut to keep the total cost of the offer (LND-043).
    #[serde(default)]
    pub(crate) capped: bool,
}

pub(crate) fn lines(made: &Schedule) -> Vec<Line> {
    let one = |row: &crate::schedule::Row| Line {
        n: row.number.into(),
        due: row.due.to_string(),
        pay: row.pay.to_string(),
        principal: row.principal,
        interest: row.interest,
        fees: row.fees,
        outstanding: row.outstanding,
        capped: false,
    };
    made.rows.iter().map(one).collect()
}

pub(crate) fn date(text: &str) -> Result<Date, Fault> {
    text.parse().map_err(|_| Fault::Damaged)
}

pub(crate) fn first_due_days(terms: &Terms) -> u16 {
    USUAL_FIRST_DUE.clamp(
        terms.first_due_min,
        terms.first_due_max.max(terms.first_due_min),
    )
}

const fn method_word(method: CostMethod) -> &'static str {
    match method {
        CostMethod::Effective => "effective",
        CostMethod::Nominal => "nominal",
    }
}

/// The figures of an offer before its documents are made.
#[derive(Clone, Serialize)]
pub(crate) struct Draft {
    pub(crate) application_id: String,
    pub(crate) currency: String,
    pub(crate) amount: i64,
    pub(crate) paid_out: i64,
    pub(crate) term: u32,
    pub(crate) total_cost: i64,
    pub(crate) yearly_cost: i32,
    pub(crate) cost_method: &'static str,
    pub(crate) penalty_text_code: &'static str,
    pub(crate) cancellation_days: u32,
    pub(crate) schedule: Vec<Line>,
    pub(crate) planned_payout: String,
    pub(crate) first_due_days: u16,
    pub(crate) validity_days: u16,
    pub(crate) needs_guarantor: bool,
}

/// What an offer is asked for.
pub(crate) struct Ask<'a> {
    pub(crate) application: &'a str,
    pub(crate) amount: i64,
    pub(crate) term: u32,
    pub(crate) payout: Date,
}

/// The offer of a product for an amount and a term; nothing where it has no figures.
pub(crate) fn draft(
    product: &Product,
    terms: &Terms,
    ask: &Ask<'_>,
    business: impl Fn(Date) -> bool,
) -> Option<Draft> {
    let days = first_due_days(terms);
    let first_due = ask
        .payout
        .checked_add(Span::new().days(i64::from(days)))
        .ok()?;
    let plan = product.plan(ask.amount, ask.term, ask.payout, first_due)?;
    let made = schedule(&plan, business).ok()?;
    let yearly = cost::of_schedule(&made, ask.payout, plan.rhythm, terms.cost_method).ok()?;
    Some(Draft {
        application_id: ask.application.to_owned(),
        currency: product.currency.code().to_owned(),
        amount: ask.amount,
        paid_out: made.paid_out,
        term: ask.term,
        total_cost: made.total_cost,
        yearly_cost: yearly.parts(),
        cost_method: method_word(terms.cost_method),
        penalty_text_code: "penalty_by_day",
        cancellation_days: product.cancellation_days,
        schedule: lines(&made),
        planned_payout: ask.payout.to_string(),
        first_due_days: days,
        validity_days: terms.offer_days,
        needs_guarantor: product.guarantor == GuarantorNeed::Required,
    })
}

/// The offer as it is stored.
#[derive(Clone, Deserialize)]
pub(crate) struct Offer {
    pub(crate) version: u32,
    pub(crate) currency: String,
    pub(crate) amount: i64,
    pub(crate) term: u32,
    pub(crate) planned_payout: String,
    pub(crate) first_due_days: u16,
    pub(crate) void: bool,
    pub(crate) paid_out: i64,
    pub(crate) total_cost: i64,
    pub(crate) yearly_cost: i32,
    pub(crate) cost_method: String,
    pub(crate) penalty_text_code: String,
    pub(crate) cancellation_days: u32,
    pub(crate) schedule: Vec<Line>,
    pub(crate) contract_hash: String,
    pub(crate) fact_sheet_ref: String,
    pub(crate) contract_ref: String,
    pub(crate) valid_until: String,
    pub(crate) opened_at: Option<String>,
    pub(crate) accepted_at: Option<String>,
    pub(crate) needs_guarantor: bool,
    /// Whether its validity has passed, by the time of the database.
    #[serde(skip)]
    pub(crate) lapsed: bool,
}

fn instant(text: &str) -> Result<Instant, Fault> {
    Instant::parse(text).map_err(|_| Fault::Damaged)
}

fn day(text: &str) -> Result<CalendarDate, Fault> {
    CalendarDate::parse(text).map_err(|_| Fault::Damaged)
}

impl Offer {
    pub(crate) fn read(text: &str, lapsed: bool) -> Result<Self, Fault> {
        let mut offer: Self = serde_json::from_str(text).map_err(|_| Fault::Damaged)?;
        offer.lapsed = lapsed;
        Ok(offer)
    }

    pub(crate) fn shown(&self) -> Result<LendingOffer, Fault> {
        let currency = Currency::parse(&self.currency).map_err(|_| Fault::Damaged)?;
        let money = |amount| Money::new(currency, amount);
        let line = |line: &Line| {
            Ok::<_, Fault>(LendingInstalment {
                number: line.n,
                due_date: day(&line.due)?,
                pay_date: day(&line.pay)?,
                principal: money(line.principal),
                interest: money(line.interest),
                fees: money(line.fees),
                outstanding: money(line.outstanding),
            })
        };
        let token = |text: &str| Token::parse(text).map_err(|_| Fault::Damaged);
        Ok(LendingOffer {
            version: self.version,
            amount: money(self.amount),
            paid_out: money(self.paid_out),
            instalments: self.schedule.iter().map(line).collect::<Result<_, _>>()?,
            total_cost: money(self.total_cost),
            yearly_cost: Ppm::new(self.yearly_cost).map_err(|_| Fault::Damaged)?,
            cost_method: if self.cost_method == "nominal" {
                LendingCostMethod::Nominal
            } else {
                LendingCostMethod::Effective
            },
            penalty_text_code: Code::parse(&self.penalty_text_code).map_err(|_| Fault::Damaged)?,
            cancellation_days: self.cancellation_days,
            contract_hash: Hash::parse(&self.contract_hash).map_err(|_| Fault::Damaged)?,
            fact_sheet_ref: token(&self.fact_sheet_ref)?,
            contract_ref: token(&self.contract_ref)?,
            valid_until: instant(&self.valid_until)?,
            opened_at: self.opened_at.as_deref().map(instant).transpose()?,
            accepted_at: self.accepted_at.as_deref().map(instant).transpose()?,
        })
    }
}

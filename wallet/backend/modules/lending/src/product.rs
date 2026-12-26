// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Loan products (`docs/modules/lending.md` §2.1), the checks of a version and the rule of the
//! app stores (LND-002, LND-004).

pub use crate::fee::{Fee, FeeValue, GuarantorNeed};
use jiff::Span;
use jiff::civil::{Date, date};
use kit_money::{Currency, Money, Ppm};

use crate::LendingError;
use crate::cost::{self, CostMethod, NoRate};
use crate::schedule::{DayCount, MAX_INSTALMENTS, Method, Plan, Rhythm, schedule};
use crate::{LendingInterestMethod, LendingProductKind, LendingRhythm, LendingTermUnit};

/// The channel of the app, the only one to which the rule of the app stores applies.
pub const APP: &str = "app";
/// Data of a phone that no question of a product may ask for (LND-014).
const PHONE_DATA: [&str; 9] = [
    "contact",
    "call",
    "message",
    "sms",
    "photo",
    "picture",
    "gallery",
    "file",
    "phonebook",
];
/// The longest term of a `short` product.
const SHORT_DAYS: u32 = 60;
/// The longest cancellation period.
const LONGEST_CANCELLATION: u32 = 30;
/// Any day without a leap day in the year that follows it.
const EXAMPLE_PAYOUT: Date = date(2029, 1, 1);

/// One version of a loan product. Amounts are in the smallest unit of its currency.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is its own field of the product document"
)]
pub struct Product {
    /// Code.
    pub code: String,
    /// Version of the life cycle of `configuration`.
    pub version: u32,
    /// Whether it takes new applications; `false` once it is withdrawn.
    pub open: bool,
    /// Kind.
    pub kind: LendingProductKind,
    /// Currency.
    pub currency: Currency,
    /// Smallest amount.
    pub amount_min: i64,
    /// Largest amount.
    pub amount_max: i64,
    /// Shortest term.
    pub term_min: u32,
    /// Longest term.
    pub term_max: u32,
    /// Unit of the term.
    pub term_unit: LendingTermUnit,
    /// Rhythm of payment.
    pub rhythm: LendingRhythm,
    /// Interest method.
    pub interest: LendingInterestMethod,
    /// Yearly rate.
    pub yearly_rate: Ppm,
    /// Fixed fee, spread over the instalments.
    pub fixed_fee: i64,
    /// Mark-up as a share of the price, for `murabaha`.
    pub markup: Ppm,
    /// Days of interest.
    pub day_count: DayCount,
    /// Fees.
    pub fees: Vec<Fee>,
    /// Penalty per day.
    pub penalty_daily: Ppm,
    /// Cap of penalties as a share of the overdue amount.
    pub penalty_cap: Ppm,
    /// Days after the pay date before a penalty starts (LND-082).
    pub grace_days: u16,
    /// Whether penalties go to charity and never to income.
    pub islamic: bool,
    /// Days to cancel.
    pub cancellation_days: u32,
    /// Youngest age.
    pub min_age: u16,
    /// Levels of parties who may borrow.
    pub levels: Vec<u8>,
    /// Segments of parties who may borrow.
    pub segments: Vec<String>,
    /// Channels that offer it.
    pub channels: Vec<String>,
    /// Questions of the application.
    pub questions: Vec<String>,
    /// Group whose loans share a limit.
    pub exposure_group: String,
    /// The limit of the group for one party.
    pub exposure_max: i64,
    /// Whether interest runs on penalties.
    pub interest_on_penalty: bool,
    /// Above this amount a staff decision needs two persons.
    pub single_decision_max: i64,
    /// Whether a part of what is due may be paid.
    pub partial_repayment: bool,
    /// `advance_share` of each paid batch that repays a merchant advance.
    pub advance_share: Ppm,
    /// `advance_max_days` after which the rest of an advance falls due.
    pub advance_max_days: u16,
    /// `guarantor`: whether a loan of the product has one (LND-104).
    pub guarantor: GuarantorNeed,
}

/// What the country pack allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// Highest yearly cost, if the pack has one.
    pub yearly_cost_max: Option<Ppm>,
    /// Highest penalty per day.
    pub penalty_daily_max: Ppm,
    /// Highest cap of penalties.
    pub penalty_cap: Ppm,
    /// Highest sum of fees as a share of the amount.
    pub fees_max: Ppm,
    /// Fewest days to cancel.
    pub cancellation_min_days: u32,
    /// Whether interest may run on penalties.
    pub interest_on_penalty: bool,
}

/// A condition of `lending.appStoreRules`: what the app of one store may not offer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreRule {
    /// The store.
    pub store: String,
    /// Refused above this yearly cost.
    pub cost_above: Option<Ppm>,
    /// Refused where the whole amount can fall due within these days.
    pub repaid_within_days: Option<u32>,
}

/// The settings and products that count at one moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terms {
    /// Every version of every product.
    pub products: Vec<Product>,
    /// What the country pack allows.
    pub caps: Caps,
    /// `loans.yearlyCostMethod`.
    pub cost_method: CostMethod,
    /// `lending.appStoreRules`.
    pub store_rules: Vec<StoreRule>,
    /// `party.majorityAge`.
    pub majority_age: u16,
    /// `lending.applicationLifetime` in days.
    pub lifetime_days: u16,
    /// `lending.firstDueMin` in days.
    pub first_due_min: u16,
    /// `lending.firstDueMax` in days.
    pub first_due_max: u16,
    /// `lending.exposureLimit` of each currency; a currency without one lends nothing.
    pub exposure_limits: Vec<(Currency, i64)>,
    /// The rules of the decision.
    pub policy: crate::decision::Policy,
    /// `lending.offerValidity` in days.
    pub offer_days: u16,
    /// `lending.reviewRequestTime` in days.
    pub review_days: u16,
    /// `lending.allocationOrder`.
    pub allocation_order: [crate::accrual::Part; 4],
    /// `lending.protectedAmount` of each currency.
    pub protected: Vec<(Currency, i64)>,
    /// `lending.provisionRates`: current, then the four classes of arrears.
    pub provision_rates: [Ppm; 5],
    /// `lending.provisionReview`.
    pub provision_review: Ppm,
    /// `lending.reminderPlan`: days relative to the pay date.
    pub reminder_plan: Vec<i32>,
    /// `lending.reminderWindow` in minutes of the institution's day.
    pub reminder_window: (u16, u16),
    /// `lending.cancellationReturnTime` in days.
    pub cancellation_return_days: u16,
    /// `lending.hardshipAnswerTime` in business days.
    pub hardship_answer_days: u16,
    /// `lending.mode` is `connected`: a lender keeps the loans.
    pub connected: bool,
    /// The law permits bureau records without consent (LND-130).
    pub bureau_by_law: bool,
    /// `lending.bureauCorrectionTime` in days.
    pub correction_days: u16,
    /// `lending.ussdMaxAmount`; zero is off.
    pub ussd_max_amount: i64,
    /// `lending.guarantorWait` in seconds.
    pub guarantor_wait_seconds: u32,
    /// `lending.guaranteeShare`: the highest liability as a share of the total to pay.
    pub guarantee_share: Ppm,
    /// `lending.guarantorDocuments` names the contract too.
    pub guarantor_reads_contract: bool,
}

impl Terms {
    /// The newest version of a product that takes new applications.
    #[must_use]
    pub fn current(&self, code: &str) -> Option<&Product> {
        let own = self.products.iter().filter(|p| p.code == code);
        own.max_by_key(|p| p.version).filter(|p| p.open)
    }

    /// The version that an application or a loan began with (LND-005).
    #[must_use]
    pub fn version(&self, code: &str, version: u32) -> Option<&Product> {
        let mut all = self.products.iter();
        all.find(|p| p.code == code && p.version == version)
    }

    /// The products that take new applications, by code.
    #[must_use]
    pub fn offered(&self) -> Vec<&Product> {
        let mut codes: Vec<&str> = self.products.iter().map(|p| p.code.as_str()).collect();
        codes.sort_unstable();
        codes.dedup();
        codes.iter().filter_map(|code| self.current(code)).collect()
    }

    /// The limit of a party in one currency, across all products.
    #[must_use]
    pub fn exposure_limit(&self, currency: Currency) -> i64 {
        let found = self.exposure_limits.iter().find(|(c, _)| *c == currency);
        found.map_or(0, |(_, limit)| *limit)
    }
}

impl Product {
    /// The days within which the whole amount can fall due, at the shortest term; a month
    /// counts as 28 days.
    #[must_use]
    pub const fn shortest_days(&self) -> u32 {
        match self.term_unit {
            LendingTermUnit::Months => self.term_min.saturating_mul(28),
            LendingTermUnit::Days => self.term_min,
        }
    }

    /// The rhythm of its schedule, the number of instalments of a term and the days to the
    /// only due date of a single payment.
    #[must_use]
    pub fn instalments(&self, term: u32) -> Option<(Rhythm, u16)> {
        use LendingTermUnit::{Days, Months};
        let (rhythm, count) = match (self.rhythm, self.term_unit) {
            (LendingRhythm::Single | LendingRhythm::ShareOfSales, Days | Months) => {
                (Rhythm::Single, 1)
            }
            (LendingRhythm::Monthly, Months) => (Rhythm::Monthly, term),
            (LendingRhythm::Weekly, Days) => (Rhythm::Weekly, term / 7),
            (LendingRhythm::Biweekly, Days) => (Rhythm::Biweekly, term / 14),
            _ => return None,
        };
        let count = u16::try_from(count).ok()?;
        (1..=MAX_INSTALMENTS)
            .contains(&count)
            .then_some((rhythm, count))
    }

    fn fee(&self, amount: i64, with_instalment: bool) -> Option<i64> {
        let own = self
            .fees
            .iter()
            .filter(|f| f.with_instalment == with_instalment);
        own.map(|fee| match fee.value {
            FeeValue::Fixed(value) => Some(value),
            FeeValue::Share(share) => {
                let amount = Money::new(self.currency, amount);
                amount.percentage(share).ok().map(Money::minor_units)
            }
        })
        .try_fold(0_i64, |sum, fee| sum.checked_add(fee?))
    }

    /// The plan of a loan of this version.
    #[must_use]
    pub fn plan(&self, amount: i64, term: u32, payout: Date, first_due: Date) -> Option<Plan> {
        let (rhythm, instalments) = self.instalments(term)?;
        let marked = Money::new(self.currency, amount)
            .percentage(self.markup)
            .ok()?;
        let charge = marked.minor_units().checked_add(self.fixed_fee)?;
        let method = match self.interest {
            LendingInterestMethod::Declining => Method::Declining(self.yearly_rate),
            LendingInterestMethod::Flat => Method::Flat(self.yearly_rate),
            LendingInterestMethod::None => Method::Charge(charge),
        };
        Some(Plan {
            principal: amount,
            instalments,
            rhythm,
            payout,
            first_due,
            method,
            day_count: self.day_count,
            payout_fee: self.fee(amount, false)?,
            instalment_fee: self.fee(amount, true)?,
        })
    }

    fn cost_of(&self, amount: i64, term: u32, first: u32, how: CostMethod) -> Result<Ppm, NoRate> {
        let days = match (self.rhythm, self.term_unit) {
            (LendingRhythm::Single | LendingRhythm::ShareOfSales, LendingTermUnit::Days) => term,
            (LendingRhythm::Single | LendingRhythm::ShareOfSales, _) => term.saturating_mul(30),
            _ => first,
        };
        let first_due = EXAMPLE_PAYOUT.checked_add(Span::new().days(i64::from(days)));
        let plan = first_due
            .ok()
            .and_then(|due| self.plan(amount, term, EXAMPLE_PAYOUT, due));
        let plan = plan.ok_or(NoRate)?;
        let made = schedule(&plan, |_| true).map_err(|_| NoRate)?;
        cost::of_schedule(&made, plan.payout, plan.rhythm, how)
    }

    /// The highest yearly cost that a loan of this product can have, and the amount and term
    /// of that example; the error is an example without a cost that can be written.
    ///
    /// # Errors
    /// The amount and term of a loan whose cost has no rate.
    pub fn highest_cost(&self, terms: &Terms) -> Result<(Ppm, i64, u32), (i64, u32)> {
        let mut highest = (Ppm::ZERO, self.amount_min, self.term_min);
        for amount in [self.amount_min, self.amount_max] {
            for term in [self.term_min, self.term_max] {
                for first in [terms.first_due_min, terms.first_due_max] {
                    let cost = self.cost_of(amount, term, first.into(), terms.cost_method);
                    let cost = cost.map_err(|NoRate| (amount, term))?;
                    if cost > highest.0 {
                        highest = (cost, amount, term);
                    }
                }
            }
        }
        Ok(highest)
    }

    /// Whether the app of this store may offer it (LND-004). A store that is not known has
    /// every condition of every store.
    #[must_use]
    pub fn allowed_in_store(&self, terms: &Terms, store: Option<&str>) -> bool {
        let applies = |rule: &&StoreRule| store.is_none_or(|store| rule.store == store);
        terms.store_rules.iter().filter(applies).all(|rule| {
            let soon = rule
                .repaid_within_days
                .is_some_and(|days| self.shortest_days() <= days);
            let dear = rule.cost_above.is_some_and(|above| {
                self.highest_cost(terms)
                    .map_or(true, |(cost, ..)| cost > above)
            });
            !soon && !dear
        })
    }

    /// The channels other than `but` that offer it.
    #[must_use]
    pub fn other_channels(&self, but: &str) -> Vec<String> {
        let others = self.channels.iter().filter(|c| c.as_str() != but);
        others.cloned().collect()
    }
}

/// Whether a code of a question asks for data of a phone (LND-014).
#[must_use]
pub fn asks_for_phone_data(code: &str) -> bool {
    code.split(['_', '.', '-']).any(|word| {
        PHONE_DATA
            .iter()
            .any(|data| word.trim_end_matches('s') == *data)
    })
}

fn fields(product: &Product) -> [(&'static str, bool); 8] {
    let p = product;
    [
        (
            "amount_range",
            p.amount_min > 0 && p.amount_min <= p.amount_max,
        ),
        ("term_range", p.term_min > 0 && p.term_min <= p.term_max),
        (
            "rhythm_term",
            p.instalments(p.term_min).is_some() && p.instalments(p.term_max).is_some(),
        ),
        (
            "fees_not_negative",
            p.fixed_fee >= 0
                && p.fees
                    .iter()
                    .all(|f| !matches!(f.value, FeeValue::Fixed(v) if v < 0)),
        ),
        (
            "levels_segments",
            !p.levels.is_empty() && !p.segments.is_empty(),
        ),
        ("channels", !p.channels.is_empty()),
        (
            "exposure",
            !p.exposure_group.is_empty() && p.exposure_max >= p.amount_min,
        ),
        (
            "phone_data",
            !p.questions.iter().any(|q| asks_for_phone_data(q)),
        ),
    ]
}

fn rules(product: &Product, terms: &Terms) -> [(&'static str, bool); 8] {
    use LendingInterestMethod as Interest;
    let p = product;
    let caps = terms.caps;
    let days = match p.term_unit {
        LendingTermUnit::Months => p.term_max.saturating_mul(31),
        LendingTermUnit::Days => p.term_max,
    };
    let short = p.kind != LendingProductKind::Short || days <= SHORT_DAYS.saturating_add(2);
    let murabaha = p.kind == LendingProductKind::Murabaha;
    let marked = p.markup == Ppm::ZERO || (murabaha && p.interest == Interest::None);
    let share = p.fee(p.amount_min, false).zip(p.fee(p.amount_min, true));
    let count = p.instalments(p.term_min).map_or(1, |(_, n)| i64::from(n));
    let fees = share.and_then(|(once, each)| once.checked_add(each.checked_mul(count)?));
    let fees = fees.and_then(|sum| sum.checked_add(p.fixed_fee));
    let most = Money::new(p.currency, p.amount_min).percentage(caps.fees_max);
    let cheap = fees
        .zip(most.ok())
        .is_some_and(|(f, most)| f <= most.minor_units());
    let stores: Vec<_> = terms.store_rules.iter().map(|r| r.store.as_str()).collect();
    let somewhere = p.channels.iter().any(|c| c != APP)
        || stores.is_empty()
        || stores
            .iter()
            .any(|store| p.allowed_in_store(terms, Some(store)));
    [
        ("short_term", short),
        (
            "rate_without_method",
            p.interest != Interest::None || p.yearly_rate == Ppm::ZERO,
        ),
        (
            "markup",
            marked && (!murabaha || p.interest == Interest::None),
        ),
        ("fees_cap", cheap),
        (
            "penalty_cap",
            p.penalty_daily <= caps.penalty_daily_max && p.penalty_cap <= caps.penalty_cap,
        ),
        (
            "cancellation_days",
            (caps.cancellation_min_days..=LONGEST_CANCELLATION).contains(&p.cancellation_days),
        ),
        (
            "interest_on_penalty",
            !p.interest_on_penalty || caps.interest_on_penalty,
        ),
        ("app_store_rule", somewhere),
    ]
}

/// Checks a version that is submitted for approval (LND-002).
///
/// # Errors
/// [`LendingError::ProductInvalid`] with every failed check and the amount and term of an
/// example loan.
pub fn check(product: &Product, terms: &Terms) -> Result<(), LendingError> {
    let mut failed: Vec<&str> = fields(product)
        .into_iter()
        .chain(rules(product, terms))
        .filter(|(_, holds)| !holds)
        .map(|(name, _)| name)
        .collect();
    let (mut amount, mut term) = (product.amount_min, product.term_min);
    match product.highest_cost(terms) {
        Ok((cost, of, over)) => {
            if terms.caps.yearly_cost_max.is_some_and(|most| cost > most) {
                failed.push("yearly_cost_cap");
                (amount, term) = (of, over);
            }
        }
        Err((of, over)) => {
            failed.push("yearly_cost");
            (amount, term) = (of, over);
        }
    }
    if failed.is_empty() {
        return Ok(());
    }
    let failed = failed
        .into_iter()
        .filter_map(|name| kit_contract::Code::parse(name).ok());
    Err(LendingError::ProductInvalid {
        failed: failed.collect(),
        example_amount: Money::new(product.currency, amount),
        example_term: term,
    })
}

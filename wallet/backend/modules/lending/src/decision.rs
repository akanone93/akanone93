// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision (LND-020..023, LND-025): pure rules over stored inputs, so that running them
//! again gives the same result.

use jiff::Span;
use jiff::civil::Date;
use kit_contract::Code;
use kit_money::{Currency, Money};
use serde::{Deserialize, Serialize};

use crate::LendingError;
use crate::product::Product;
use crate::schedule::{Rhythm, schedule};

const MILLION: i128 = 1_000_000;

/// What a rule can name. A field that is not here, among them every protected characteristic
/// and everything derived from one, cannot be used (LND-021).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// Age in full years.
    Age,
    /// Level of the party.
    Level,
    /// Time as customer.
    MonthsAsCustomer,
    /// Average monthly income.
    Income,
    /// Income less spending of a month.
    NetIncome,
    /// Instalments of other loans in a month.
    ExistingInstalments,
    /// Defaults that the bureau reports.
    BureauDefaults,
    /// Rating of the party.
    PartyRating,
    /// Score of `scoring`.
    Score,
}

impl Field {
    /// The field of a word of a rule set.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        Some(match word {
            "age" => Self::Age,
            "level" => Self::Level,
            "months_as_customer" => Self::MonthsAsCustomer,
            "income" => Self::Income,
            "net_income" => Self::NetIncome,
            "existing_instalments" => Self::ExistingInstalments,
            "bureau_defaults" => Self::BureauDefaults,
            "party_rating" => Self::PartyRating,
            "score" => Self::Score,
            _ => return None,
        })
    }
}

/// One rule: the value of a field has to lie within its bounds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// The word of a [`Field`].
    pub field: String,
    /// The least value that passes.
    pub least: Option<i64>,
    /// The most that passes.
    pub most: Option<i64>,
    /// The reason code.
    pub reason: String,
    /// Whether a failure refuses; otherwise a person looks.
    pub refuses: bool,
}

/// `lending.decisionRules` and the settings of a decision. The order of the rules is their
/// weight.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    /// Version of the rule set.
    pub version: u32,
    /// The rules.
    pub rules: Vec<Rule>,
    /// `lending.maxInstalmentShare` in parts per million.
    pub max_share: i32,
    /// `lending.reasonCount`.
    pub reason_count: u8,
}

/// Refuses a rule set that names a field which no rule may use, or that is not complete.
///
/// # Errors
/// [`LendingError::ProductInvalid`] with every failed check.
pub fn check_policy(policy: &Policy, currency: Currency) -> Result<(), LendingError> {
    let rules = &policy.rules;
    let checks = [
        (
            "protected_field",
            rules.iter().all(|r| Field::parse(&r.field).is_some()),
        ),
        (
            "reason_code",
            rules.iter().all(|r| Code::parse(&r.reason).is_ok()),
        ),
        (
            "instalment_share",
            (50_000..=600_000).contains(&policy.max_share),
        ),
        ("reason_count", (1..=5).contains(&policy.reason_count)),
    ];
    let failed: Vec<Code> = checks
        .iter()
        .filter(|(_, holds)| !holds)
        .filter_map(|(name, _)| Code::parse(name).ok())
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    Err(LendingError::ProductInvalid {
        failed,
        example_amount: Money::new(currency, 0),
        example_term: 0,
    })
}

/// The answer of `scoring`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Score {
    /// The connector is not configured.
    NotConfigured,
    /// The score and its reference.
    Given {
        /// The score.
        value: i64,
        /// Under which it is found again.
        reference: String,
    },
    /// No answer in time.
    Unanswered,
}

/// What is gathered about a borrower. It holds personal values: it has no `Debug`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assessment {
    /// Time as customer.
    pub months_as_customer: u32,
    /// Average monthly income in the smallest unit.
    pub income: i64,
    /// Average monthly spending.
    pub spending: i64,
    /// Instalments of a month owed outside this module.
    pub elsewhere: i64,
    /// Defaults of the bureau report; none where the bureau did not answer.
    pub bureau_defaults: Option<u32>,
    /// Rating of the party.
    pub rating: u8,
    /// The score.
    pub score: Score,
}

/// Every value that a decision uses. It has no `Debug`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inputs {
    /// The rules that counted.
    pub policy: Policy,
    /// What was gathered; none where it could not be.
    pub assessment: Option<Assessment>,
    /// Age; none for an organisation.
    pub age: Option<u16>,
    /// Level.
    pub level: u8,
    /// Instalments of a month of the loans of this module.
    pub own_instalments: i64,
    /// What the limits across loans leave free.
    pub free: i64,
    /// The asked amount.
    pub asked: i64,
    /// The asked term.
    pub term: u32,
    /// The payout that the figures assume, `YYYY-MM-DD`.
    pub payout: String,
    /// Days from the payout to the first due date.
    pub first_due_days: u16,
}

/// The result of the rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// An offer is made.
    Approve,
    /// A person looks.
    Refer,
    /// Refused.
    Refuse,
}

impl Verdict {
    /// The word of the database.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Refer => "refer",
            Self::Refuse => "refuse",
        }
    }
}

/// What the rules found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The result.
    pub verdict: Verdict,
    /// The approved amount.
    pub amount: Option<i64>,
    /// Reason codes, ordered by weight.
    pub reasons: Vec<String>,
}

fn value(field: Field, inputs: &Inputs, found: &Assessment) -> Option<i64> {
    Some(match field {
        Field::Age => i64::from(inputs.age?),
        Field::Level => i64::from(inputs.level),
        Field::MonthsAsCustomer => i64::from(found.months_as_customer),
        Field::Income => found.income,
        Field::NetIncome => found.income.checked_sub(found.spending)?,
        Field::ExistingInstalments => found.elsewhere.checked_add(inputs.own_instalments)?,
        Field::BureauDefaults => i64::from(found.bureau_defaults?),
        Field::PartyRating => i64::from(found.rating),
        Field::Score => match found.score {
            Score::Given { value, .. } => value,
            Score::NotConfigured | Score::Unanswered => return None,
        },
    })
}

/// The most that a month of this loan takes; a single payment counts whole.
pub(crate) fn monthly_load(
    product: &Product,
    amount: i64,
    term: u32,
    payout: Date,
    days: u16,
) -> Option<i64> {
    let first_due = payout.checked_add(Span::new().days(i64::from(days))).ok()?;
    let plan = product.plan(amount, term, payout, first_due)?;
    let made = schedule(&plan, |_| true).ok()?;
    let most = made.rows.iter().map(crate::schedule::Row::total).max()?;
    let times = match plan.rhythm {
        Rhythm::Weekly => 52,
        Rhythm::Biweekly => 26,
        Rhythm::Monthly | Rhythm::Single => 12,
    };
    let yearly = i128::from(most).checked_mul(times)?;
    i64::try_from(yearly.checked_add(11)?.checked_div(12)?).ok()
}

/// The room of a month: the share of the income less every other instalment (LND-022).
#[must_use]
pub fn room(inputs: &Inputs) -> Option<i64> {
    let found = inputs.assessment.as_ref()?;
    let share = i128::from(found.income.max(0))
        .checked_mul(i128::from(inputs.policy.max_share))?
        .checked_div(MILLION)?;
    i64::try_from(share)
        .ok()?
        .checked_sub(found.elsewhere.max(0))?
        .checked_sub(inputs.own_instalments.max(0))
}

/// The largest amount up to the asked and the free one whose instalments fit the room.
#[must_use]
pub fn affordable(inputs: &Inputs, product: &Product) -> Option<i64> {
    let room = room(inputs)?;
    let payout: Date = inputs.payout.parse().ok()?;
    let fits = |amount| {
        monthly_load(product, amount, inputs.term, payout, inputs.first_due_days)
            .is_some_and(|load| load <= room)
    };
    let most = inputs.asked.min(inputs.free).min(product.amount_max);
    let mut low = product.amount_min;
    if most < low || !fits(low) {
        return None;
    }
    if fits(most) {
        return Some(most);
    }
    let mut high = most;
    while high.saturating_sub(low) > 1 {
        let middle = low.midpoint(high);
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(low)
}

/// Failed rules in their order, each with whether it refuses.
fn failed(inputs: &Inputs, found: &Assessment) -> Vec<(String, bool)> {
    let fails = |rule: &&crate::decision::Rule| {
        let known = Field::parse(&rule.field).and_then(|field| value(field, inputs, found));
        known.is_none_or(|value| {
            rule.least.is_some_and(|least| value < least)
                || rule.most.is_some_and(|most| value > most)
        })
    };
    let one = |rule: &Rule| {
        // What is not known never refuses by itself: a person looks.
        let known = Field::parse(&rule.field).and_then(|field| value(field, inputs, found));
        (rule.reason.clone(), rule.refuses && known.is_some())
    };
    inputs.policy.rules.iter().filter(fails).map(one).collect()
}

/// Runs the rules. Where `scoring` or the bureau did not answer, the result is `refer`,
/// whatever the rules say (LND-025).
#[must_use]
pub fn decide(inputs: &Inputs, product: &Product) -> Outcome {
    let refer = |reason: &str| Outcome {
        verdict: Verdict::Refer,
        amount: None,
        reasons: vec![reason.to_owned()],
    };
    let Some(found) = inputs.assessment.as_ref() else {
        return refer("assessment_unanswered");
    };
    if found.bureau_defaults.is_none() {
        return refer("bureau_unanswered");
    }
    if found.score == Score::Unanswered {
        return refer("scoring_unanswered");
    }
    let mut failed = failed(inputs, found);
    let amount = affordable(inputs, product);
    if amount.is_none() {
        let reason = if inputs.free < product.amount_min {
            "exposure_limit"
        } else {
            "affordability"
        };
        failed.push((reason.to_owned(), true));
    }
    let verdict = if failed.iter().any(|(_, refuses)| *refuses) {
        Verdict::Refuse
    } else if failed.is_empty() {
        Verdict::Approve
    } else {
        Verdict::Refer
    };
    // Refusing reasons weigh more than those that only ask for a person.
    failed.sort_by_key(|(_, refuses)| !refuses);
    Outcome {
        verdict,
        amount: amount.filter(|_| verdict == Verdict::Approve),
        reasons: failed.into_iter().map(|(reason, _)| reason).collect(),
    }
}

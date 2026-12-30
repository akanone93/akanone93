// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The owner of the kinds `fees`, `commission`, `limits` and `rates`: it reads a document,
//! checks it, tries it on past movements and says what notice a start needs (PRL-050, 052).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use kit_ids::Clock;
use kit_money::{Currency, Instant, Money, PositiveMoney};
use serde_json::{Value, json};

use crate::document::{self, Unreadable};
use crate::{
    Allowed, Calendar, CheckedCommission, CheckedFees, CheckedMargins, CommissionRequest,
    CounterBook, Facts, Finding, LimitRequest, LimitRules, LineKind, Packs, Personal, Places,
    PriceRequest, Priced, PricingFault, PricingRefusal, ReferenceRates, Trial, TrialData, price,
    trial,
};

/// Documents by kind and name, as the configuration holds them.
pub type Documents = BTreeMap<(String, String), Value>;

/// The kinds that this module reads.
pub const PRICE_KINDS: [&str; 4] = ["fees", "commission", "limits", "rates"];

/// One changed price document.
#[derive(Debug, Clone, Copy)]
pub struct PriceDraft<'a> {
    /// The kind of the document.
    pub kind: &'a str,
    /// Its name, which is its `code`.
    pub name: &'a str,
    /// All documents in force.
    pub before: &'a Documents,
    /// All documents as the release would put them in force.
    pub after: &'a Documents,
}

/// The result of the check of a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// The faults; empty for a pass.
    pub faults: Vec<&'static str>,
    /// The trial run as JSON; empty with a fault.
    pub trial: Vec<u8>,
}

/// What a start needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriceNotice {
    /// Nothing gets dearer where notice is asked for.
    None,
    /// The start is late enough; customers are told before it.
    Due,
    /// The start gives less notice than a served place asks for.
    TooShort,
}

/// Something that the check needs is not known, so there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("something that the check needs is not known")]
pub struct Unknown;

/// One movement of the past, or of the reference data, for a trial.
#[derive(Debug, Clone)]
pub struct PastMovement {
    /// The amount.
    pub amount: PositiveMoney,
    /// The charges that it had.
    pub charges: Money,
    /// The currency of the receiver, if it is another one.
    pub received: Option<Currency>,
    /// The facts.
    pub facts: Facts,
    /// The places whose taxes and limits apply.
    pub places: Places,
    /// What the limits need.
    pub limit: Option<LimitRequest>,
}

/// The movements for a trial.
#[derive(Debug, Clone, Default)]
pub struct History {
    /// The movements of the last 30 days.
    pub past: Vec<PastMovement>,
    /// How many of those days have a history.
    pub history_days: u32,
    /// The reference data of the institution.
    pub reference: Vec<PastMovement>,
    /// The reference rates.
    pub rates: ReferenceRates,
}

/// What the host knows and a price document does not say. Nothing means unknown, and an unknown
/// refuses the version.
pub trait Surroundings: Send + Sync {
    /// What the products of these documents allow.
    fn allowed(&self, documents: &Documents) -> Option<Vec<Allowed>>;
    /// The country packs.
    fn packs(&self, documents: &Documents) -> Option<Packs>;
    /// The calendar of the institution.
    fn calendar(&self, documents: &Documents) -> Option<Calendar>;
    /// The movements to try.
    fn history(&self) -> Option<History>;
}

/// Why a document gets no word.
enum Stop {
    /// A fault of the document.
    Faulty(&'static str),
    /// Something of the surroundings is unknown.
    Unknown,
}

impl From<Unreadable> for Stop {
    fn from(error: Unreadable) -> Self {
        Self::Faulty(error.as_str())
    }
}

fn named(finding: &Finding) -> &'static str {
    match finding {
        Finding::Gap(_) => "gap",
        Finding::Overlap { .. } => "overlap",
        Finding::SameCode(_) => "same_code",
        Finding::Value(_) => "value",
        Finding::Bands { .. } => "bands",
        Finding::FeeAboveLaw { .. } => "fee_above_law",
        Finding::FeeAboveOther { .. } => "fee_above_other",
        Finding::NoticeTooShort { .. } => "notice_too_short",
        Finding::TaxWithoutCurrency { .. } => "tax_without_currency",
        Finding::TaxFromTwoPlaces(_) => "tax_from_two_places",
        Finding::AboveCountry { .. } => "above_country",
        Finding::PlaceUnknown(_) => "place_unknown",
        Finding::VersionOrder => "version_order",
        Finding::TooManyCases => "too_many_cases",
        Finding::Range(_) => "range",
    }
}

impl From<PricingFault> for Stop {
    fn from(error: PricingFault) -> Self {
        match error {
            PricingFault::Refused(PricingRefusal::RuleSetInvalid(found)) => {
                Self::Faulty(named(&found))
            }
            _ => Self::Faulty("not_possible"),
        }
    }
}

/// The owner of the price documents.
pub struct PriceOwner<S> {
    surroundings: Arc<S>,
    clock: Arc<dyn Clock>,
}

impl<S: Surroundings> PriceOwner<S> {
    /// The owner for one institution.
    pub fn new(surroundings: Arc<S>, clock: Arc<dyn Clock>) -> Self {
        Self {
            surroundings,
            clock,
        }
    }

    fn fees(&self, value: &Value, documents: &Documents) -> Result<CheckedFees, Stop> {
        let schedule = document::fees(value)?;
        let allowed = self.surroundings.allowed(documents).ok_or(Stop::Unknown)?;
        let packs = self.surroundings.packs(documents).ok_or(Stop::Unknown)?;
        Ok(CheckedFees::check(schedule, &allowed, &packs)?)
    }

    fn commission(&self, value: &Value, documents: &Documents) -> Result<CheckedCommission, Stop> {
        let plan = document::commission(value)?;
        let allowed = self.surroundings.allowed(documents).ok_or(Stop::Unknown)?;
        Ok(CheckedCommission::check(plan, &allowed)?)
    }

    fn margins(&self, value: &Value, documents: &Documents) -> Result<CheckedMargins, Stop> {
        let set = document::rates(value)?;
        let allowed = self.surroundings.allowed(documents).ok_or(Stop::Unknown)?;
        Ok(CheckedMargins::check(set, &allowed)?)
    }

    fn limits(&self, value: &Value, documents: &Documents) -> Result<LimitRules, Stop> {
        let set = document::limits(value)?;
        let around = &self.surroundings;
        let allowed = around.allowed(documents).ok_or(Stop::Unknown)?;
        let packs = around.packs(documents).ok_or(Stop::Unknown)?;
        let calendar = around.calendar(documents).ok_or(Stop::Unknown)?;
        Ok(LimitRules::check(set, &allowed, packs, calendar)?)
    }

    fn tried(&self, draft: &PriceDraft<'_>) -> Result<Trial, Stop> {
        let key = (draft.kind.to_owned(), draft.name.to_owned());
        let after = draft.after.get(&key).ok_or(Stop::Unknown)?;
        let before = draft.before.get(&key);
        if after.get("code").and_then(Value::as_str) != Some(draft.name) {
            return Err(Stop::Faulty("name_differs"));
        }
        let history = self.surroundings.history().ok_or(Stop::Unknown)?;
        let data = TrialData {
            past: &history.past,
            history_days: history.history_days,
            reference: &history.reference,
        };
        if data.past.is_empty() && data.reference.is_empty() {
            return Err(Stop::Unknown);
        }
        match draft.kind {
            "fees" => {
                let new = self.fees(after, draft.after)?;
                let old = before.map(|v| self.fees(v, draft.before)).transpose()?;
                let packs = self.surroundings.packs(draft.after).ok_or(Stop::Unknown)?;
                Ok(trial(
                    &data,
                    |m| fee_of(old.as_ref(), &packs, m),
                    |m| fee_of(Some(&new), &packs, m),
                )?)
            }
            "commission" => {
                let new = self.commission(after, draft.after)?;
                let old = before.map(|v| self.commission(v, draft.before));
                let old = old.transpose()?;
                Ok(trial(
                    &data,
                    |m| commission_of(old.as_ref(), m),
                    |m| commission_of(Some(&new), m),
                )?)
            }
            "rates" => {
                let new = self.margins(after, draft.after)?;
                let old = before.map(|v| self.margins(v, draft.before)).transpose()?;
                Ok(trial(
                    &data,
                    |m| margin_of(old.as_ref(), m),
                    |m| margin_of(Some(&new), m),
                )?)
            }
            "limits" => {
                let new = self.limits(after, draft.after)?;
                let old = before.map(|v| self.limits(v, draft.before)).transpose()?;
                let (mine, theirs) = (RefCell::default(), RefCell::default());
                Ok(trial(
                    &data,
                    |m| limited(old.as_ref(), &theirs, &history.rates, m),
                    |m| limited(Some(&new), &mine, &history.rates, m),
                )?)
            }
            _ => Err(Stop::Unknown),
        }
    }

    fn noticed(
        &self,
        draft: &PriceDraft<'_>,
        start: Instant,
        known_at: Instant,
    ) -> Result<PriceNotice, Stop> {
        let key = (draft.kind.to_owned(), draft.name.to_owned());
        let (Some(after), Some(before)) = (draft.after.get(&key), draft.before.get(&key)) else {
            return Ok(PriceNotice::None);
        };
        if !matches!(draft.kind, "fees" | "rates") {
            return Ok(PriceNotice::None);
        }
        let packs = self.surroundings.packs(draft.after).ok_or(Stop::Unknown)?;
        let days = packs.increase_notice_days();
        if days == 0 {
            return Ok(PriceNotice::None);
        }
        let known_at = known_at.max(self.clock.now());
        let allowed = self.surroundings.allowed(draft.after);
        let allowed = allowed.ok_or(Stop::Unknown)?;
        let found = |finding: Finding| Stop::Faulty(named(&finding));
        let rises = if draft.kind == "rates" {
            let new = self.margins(after, draft.after)?;
            let old = self.margins(before, draft.before)?;
            new.rises(&old, &allowed).map_err(found)?
        } else {
            let mut schedule = document::fees(after)?;
            schedule.effective_from = start;
            let new = CheckedFees::check(schedule, &allowed, &packs)?;
            let old = self.fees(before, draft.before)?;
            new.first_increase(&old).map_err(found)?.is_some()
                || new.first_charge_rise(&old).map_err(found)?.is_some()
        };
        if !rises {
            return Ok(PriceNotice::None);
        }
        let notice = i64::from(days).saturating_mul(86_400_000);
        let in_time = start.unix_millis() >= known_at.unix_millis().saturating_add(notice);
        Ok(if in_time {
            PriceNotice::Due
        } else {
            PriceNotice::TooShort
        })
    }
}

fn nothing(movement: &PastMovement) -> Money {
    Money::new(movement.amount.currency(), 0)
}

fn absent() -> PricingFault {
    PricingRefusal::NoFeeRule.into()
}

fn fee_of(
    fees: Option<&CheckedFees>,
    packs: &Packs,
    movement: &PastMovement,
) -> Result<Priced, PricingFault> {
    let request = PriceRequest {
        amount: movement.amount,
        facts: &movement.facts,
        places: &movement.places,
        free_used: 0,
    };
    let found = price(fees.ok_or_else(absent)?, packs, &request)?;
    let charges = found.lines.iter().filter(|l| l.kind == LineKind::Fee);
    let income = charges
        .into_iter()
        .try_fold(nothing(movement), |sum, line| sum.checked_add(line.amount))?;
    Ok(Priced {
        income,
        commission: nothing(movement),
    })
}

fn commission_of(
    plan: Option<&CheckedCommission>,
    movement: &PastMovement,
) -> Result<Priced, PricingFault> {
    let request = CommissionRequest {
        amount: movement.amount,
        charges: movement.charges,
        facts: &movement.facts,
        pair: None,
    };
    let found = plan.ok_or_else(absent)?.commission(&request)?;
    Ok(Priced {
        income: nothing(movement),
        commission: found.map_or_else(|| nothing(movement), |c| c.total),
    })
}

fn margin_of(
    margins: Option<&CheckedMargins>,
    movement: &PastMovement,
) -> Result<Priced, PricingFault> {
    let income = match movement.received {
        Some(to) if to != movement.amount.currency() => {
            let margins = margins.ok_or_else(absent)?;
            let margin = margins.margin(movement.amount, to, &movement.facts)?;
            movement.amount.money().percentage(margin)?
        }
        _ => nothing(movement),
    };
    Ok(Priced {
        income,
        commission: nothing(movement),
    })
}

fn limited(
    rules: Option<&LimitRules>,
    book: &RefCell<CounterBook>,
    rates: &ReferenceRates,
    movement: &PastMovement,
) -> Result<Priced, PricingFault> {
    let unknown = PricingFault::Request { field: "limit" };
    let request = movement.limit.as_ref().ok_or(unknown)?;
    // Without rules before, nothing was refused.
    if let Some(rules) = rules {
        let personal = Personal::default();
        let mut book = book.borrow_mut();
        let verdict = book.take(rules, rates, request, [&personal, &personal], None)?;
        verdict.into_result()?;
    }
    Ok(Priced {
        income: nothing(movement),
        commission: nothing(movement),
    })
}

fn shown(found: &Trial) -> Vec<u8> {
    let sums = |all: &[Money]| -> Vec<Value> {
        all.iter()
            .map(|m| json!({"currency": m.currency().code(), "minorUnits": m.minor_units()}))
            .collect()
    };
    json!({
        "movements": found.movements,
        "affected": found.affected,
        "incomeChange": sums(&found.income_change),
        "commissionChange": sums(&found.commission_change),
        "newRefusals": found.new_refusals,
        "fromReference": found.from_reference,
    })
    .to_string()
    .into_bytes()
}

impl<S: Surroundings> PriceOwner<S> {
    /// Checks a document and tries it (PRL-050).
    ///
    /// # Errors
    /// [`Unknown`] if the surroundings do not say what the check needs.
    pub fn check(&self, draft: &PriceDraft<'_>) -> Result<Checked, Unknown> {
        match self.tried(draft) {
            Ok(found) => Ok(Checked {
                faults: Vec::new(),
                trial: shown(&found),
            }),
            Err(Stop::Faulty(name)) => Ok(Checked {
                faults: vec![name],
                trial: Vec::new(),
            }),
            Err(Stop::Unknown) => Err(Unknown),
        }
    }

    /// What a start at `start` needs if customers can be told from `known_at` (PRL-052).
    ///
    /// # Errors
    /// [`Unknown`] if this cannot be said.
    pub fn notice(
        &self,
        draft: &PriceDraft<'_>,
        start: Instant,
        known_at: Instant,
    ) -> Result<PriceNotice, Unknown> {
        self.noticed(draft, start, known_at).map_err(|_| Unknown)
    }
}

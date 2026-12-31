// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The terms of `lending`: products and rules of a release, the settings of the module and what
//! the country allows. What the country does not say is not allowed.

use std::time::Duration;

use kit_money::{Currency, Ppm};
use kit_program::alerts::Alerts;
use kit_program::config::ConfigFault;
use kit_program::run::StartFault;
use lending::accrual::Part;
use lending::cost::CostMethod;
use lending::decision::{Policy, Rule, check_policy};
use lending::modes::PaysOut;
use lending::product::{Caps, Product, StoreRule, Terms, check};
use rulings::Loans;
use standing::Chosen;

const DAY: u64 = 86_400;
/// One per cent in parts per million.
const PERCENT: i32 = 10_000;

fn wrong(key: &'static str, what: &'static str) -> ConfigFault {
    ConfigFault::Invalid(key, what)
}

fn percent(text: &str) -> Option<Ppm> {
    let start = text.find(|letter: char| letter.is_ascii_digit())?;
    let (_, text) = text.split_at_checked(start)?;
    let end = text.find(|letter: char| !letter.is_ascii_digit());
    let (digits, rest) = text.split_at_checked(end.unwrap_or(text.len()))?;
    let whole: i32 = digits.parse().ok().filter(|whole| *whole <= 100)?;
    // `2.5%` is no whole number of per cent and must not be read as 2.
    let clean = rest.is_empty() || rest.starts_with(['%', ' ']);
    clean.then(|| Ppm::new(whole.checked_mul(PERCENT)?).ok())?
}

fn share(chosen: &Chosen, key: &'static str, at: usize) -> Result<Ppm, ConfigFault> {
    let found = chosen.text_at(key, at).and_then(percent);
    found.ok_or(wrong(key, "a whole number of per cent"))
}

fn days(chosen: &Chosen, key: &'static str) -> Result<u16, ConfigFault> {
    let days = chosen.span(key)?.as_secs().div_euclid(DAY);
    u16::try_from(days).map_err(|_| wrong(key, "a span of days"))
}

fn whole(span: Duration, key: &'static str) -> Result<u32, ConfigFault> {
    u32::try_from(span.as_secs()).map_err(|_| wrong(key, "a shorter span"))
}

/// `store:per cent:days`, one entry for each store.
fn stores(chosen: &Chosen) -> Result<Vec<StoreRule>, ConfigFault> {
    const KEY: &str = "lending.appStoreRules";
    if chosen.law(KEY).is_none() {
        // What the register delivers in words.
        return Ok(vec![StoreRule {
            store: "iphone".to_owned(),
            cost_above: Some(Ppm::new(36 * PERCENT).map_err(|_| wrong(KEY, "a share"))?),
            repaid_within_days: Some(60),
        }]);
    }
    let read = |entry: &String| {
        let mut parts = entry.split(':');
        let (store, cost, days) = (parts.next()?, parts.next()?, parts.next()?);
        (parts.next().is_none() && !store.is_empty()).then_some(())?;
        Some(StoreRule {
            store: store.to_owned(),
            cost_above: Some(percent(cost)?),
            repaid_within_days: Some(days.parse().ok()?),
        })
    };
    let all: Option<Vec<_>> = chosen.law_words(KEY).iter().map(read).collect();
    all.filter(|all| !all.is_empty())
        .ok_or(wrong(KEY, "entries `store:per cent:days`"))
}

fn order(chosen: &Chosen) -> Result<[Part; 4], ConfigFault> {
    const KEY: &str = "lending.allocationOrder";
    let invalid = || wrong(KEY, "costs, penalty, interest and principal in an order");
    // A list of a release has no order of its own.
    if chosen.law(KEY).is_some() && chosen.law_word(KEY).is_none() {
        return Err(invalid());
    }
    let part = |word: &String| match &**word {
        "costs" => Some(Part::Costs),
        "penalty" => Some(Part::Penalty),
        "interest" => Some(Part::Interest),
        "principal" => Some(Part::Principal),
        _ => None,
    };
    let all: Option<Vec<_>> = chosen.words(KEY).iter().map(part).collect();
    let all: [Part; 4] = all
        .and_then(|all| all.try_into().ok())
        .ok_or_else(invalid)?;
    let twice = all
        .iter()
        .enumerate()
        .any(|(at, one)| all.iter().skip(at).skip(1).any(|other| one == other));
    if twice { Err(invalid()) } else { Ok(all) }
}

fn reminders(chosen: &Chosen) -> Result<Vec<i32>, ConfigFault> {
    const KEY: &str = "lending.reminderPlan";
    let read = |word: &String| {
        let word = word.replace('\u{2212}', "-");
        let word = word.split('_').next()?;
        word.parse().ok().filter(|day| (-365..=365).contains(day))
    };
    let all: Option<Vec<i32>> = chosen.words(KEY).iter().map(read).collect();
    let mut all = all
        .filter(|all| !all.is_empty() && all.len() <= 15)
        .ok_or(wrong(KEY, "up to 15 days"))?;
    all.sort_unstable();
    all.dedup();
    Ok(all)
}

/// What the country allows; nothing where the pack does not say what the law asks. The pack
/// has no value yet for penalties and fees: a product with one of them is not offered.
fn caps(chosen: &Chosen) -> Option<(Caps, CostMethod)> {
    const MOST: &str = "loans.yearlyCostMax";
    let most = match (chosen.law_number(MOST), chosen.law_word(MOST)) {
        (Some(most), _) => {
            let parts = i32::try_from(most).ok()?.checked_mul(PERCENT)?;
            Some(Ppm::new(parts).ok()?)
        }
        (None, Some(word)) if word == "none" => None,
        _ => return None,
    };
    let method = match &*chosen.law_word("loans.yearlyCostMethod")? {
        "effective" => CostMethod::Effective,
        "nominal" => CostMethod::Nominal,
        _ => return None,
    };
    let caps = Caps {
        yearly_cost_max: most,
        penalty_daily_max: Ppm::ZERO,
        penalty_cap: Ppm::ZERO,
        fees_max: Ppm::ZERO,
        cancellation_min_days: chosen.law_number("loans.coolingOffDays")?,
        interest_on_penalty: false,
    };
    Some((caps, method))
}

/// The terms of a release; none without rules of the decision, without the word of the country
/// or where a lender outside keeps the loans, whose abilities nobody tells yet.
pub(crate) fn terms(
    chosen: &Chosen,
    parties: &Chosen,
    currency: Currency,
    loans: Loans,
    alerts: &Alerts,
) -> Result<Option<Terms>, StartFault> {
    let Loans { products, decision } = loans;
    let Some((version, rules)) = decision else {
        return Ok(None);
    };
    let Some(allowed) = caps(chosen) else {
        return Ok(None);
    };
    if chosen.word("lending.mode")? != "native" {
        return Ok(None);
    }
    let rules = (version, rules);
    let mut terms = made(chosen, parties, currency, (products, rules), allowed)?;
    if close_unfit(&mut terms) {
        alerts.raise("lending.productNotAllowed");
    }
    Ok(Some(terms))
}

fn made(
    chosen: &Chosen,
    parties: &Chosen,
    currency: Currency,
    (products, (version, rules)): (Vec<Product>, (u32, Vec<Rule>)),
    (caps, cost_method): (Caps, CostMethod),
) -> Result<Terms, StartFault> {
    let count = |key| {
        let count = chosen.count(key)?;
        u16::try_from(count).map_err(|_| wrong(key, "a smaller number"))
    };
    let policy = Policy {
        version,
        rules,
        max_share: share(chosen, "lending.maxInstalmentShare", 0)?.parts(),
        reason_count: u8::try_from(chosen.count("lending.reasonCount")?)
            .map_err(|_| wrong("lending.reasonCount", "one to five"))?,
    };
    check_policy(&policy, currency).map_err(|_| StartFault::Serve("the rules of a decision"))?;
    let minor = |key| chosen.minor_at(key, 0, currency.decimals());
    let protected = minor("lending.protectedAmount");
    let protected = protected.ok_or(wrong("lending.protectedAmount", "an amount"))?;
    let mut rates = [Ppm::ZERO; 5];
    for (at, rate) in rates.iter_mut().enumerate() {
        *rate = share(chosen, "lending.provisionRates", at)?;
    }
    if !rates.is_sorted() {
        return Err(wrong("lending.provisionRates", "rising shares").into());
    }
    let window = chosen.minutes("lending.reminderWindow")?;
    let window: Option<Vec<u16>> = window.iter().map(|at| u16::try_from(*at).ok()).collect();
    let reminder_window = match window.as_deref() {
        Some([from, to]) if from < to => (*from, *to),
        _ => return Err(wrong("lending.reminderWindow", "two times of a day").into()),
    };
    let documents = chosen.words("lending.guarantorDocuments");
    let majority_age = parties.count("party.majorityAge")?;
    Ok(Terms {
        products,
        caps,
        cost_method,
        store_rules: stores(chosen)?,
        majority_age: u16::try_from(majority_age)
            .map_err(|_| wrong("party.majorityAge", "an age"))?,
        lifetime_days: days(chosen, "lending.applicationLifetime")?,
        first_due_min: days(chosen, "lending.firstDueMin")?,
        first_due_max: days(chosen, "lending.firstDueMax")?,
        // Without a limit nothing is lent in the currency.
        exposure_limits: minor("lending.exposureLimit")
            .map(|limit| (currency, limit))
            .into_iter()
            .collect(),
        policy,
        offer_days: days(chosen, "lending.offerValidity")?,
        review_days: days(chosen, "lending.reviewRequestTime")?,
        allocation_order: order(chosen)?,
        protected: vec![(currency, protected)],
        provision_rates: rates,
        provision_review: share(chosen, "lending.provisionReview", 0)?,
        reminder_plan: reminders(chosen)?,
        reminder_window,
        cancellation_return_days: days(chosen, "lending.cancellationReturnTime")?,
        hardship_answer_days: count("lending.hardshipAnswerTime")?,
        connected: false,
        capabilities: Vec::new(),
        pays_out: PaysOut::WalletSystem,
        copy_seconds: whole(
            chosen.span("lending.providerCacheAge")?,
            "lending.providerCacheAge",
        )?,
        bureau_by_law: false,
        correction_days: days(chosen, "lending.bureauCorrectionTime")?,
        // Off unless a plain amount is set.
        ussd_max_amount: minor("lending.ussdMaxAmount").unwrap_or(0),
        guarantor_wait_seconds: whole(
            chosen.span("lending.guarantorWait")?,
            "lending.guarantorWait",
        )?,
        guarantee_share: share(chosen, "lending.guaranteeShare", 0)?,
        guarantor_reads_contract: documents.iter().any(|one| one == "contract"),
    })
}

/// Closes each version that the country does not allow: running loans keep it, new ones do not
/// start (LND-002). Whether one was closed.
fn close_unfit(terms: &mut Terms) -> bool {
    let unfit = |product: &&Product| product.open && check(product, terms).is_err();
    let unfit: Vec<_> = terms.products.iter().filter(unfit).cloned().collect();
    for product in terms.products.iter_mut().filter(|one| unfit.contains(one)) {
        product.open = false;
    }
    !unfit.is_empty()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]

    use serde_json::json;

    use super::*;

    fn ppm(parts: i32) -> Ppm {
        Ppm::new(parts).unwrap()
    }

    fn terms_of(products: Vec<Product>) -> Terms {
        let register = include_str!("../../../../registers/settings/lending.json");
        let chosen = Chosen::delivered(register).unwrap();
        let register = include_str!("../../../../registers/settings/parties.json");
        let parties = Chosen::delivered(register).unwrap();
        let caps = Caps {
            yearly_cost_max: Some(ppm(300_000)),
            penalty_daily_max: Ppm::ZERO,
            penalty_cap: Ppm::ZERO,
            fees_max: Ppm::ZERO,
            cancellation_min_days: 7,
            interest_on_penalty: false,
        };
        let rule = Rule {
            field: "age".to_owned(),
            least: Some(18),
            most: None,
            reason: "age".to_owned(),
            refuses: true,
        };
        let own = (products, (1, vec![rule]));
        let allowed = (caps, CostMethod::Effective);
        made(
            &chosen,
            &parties,
            Currency::parse("XAF").unwrap(),
            own,
            allowed,
        )
        .unwrap()
    }

    // Verifies: LND-002, LND-004, CFG-116.
    #[test]
    fn the_delivered_settings_are_read_as_the_document_states_them() {
        let terms = terms_of(Vec::new());
        assert_eq!(terms.policy.max_share, 400_000);
        assert_eq!(
            terms.provision_rates,
            [10_000, 50_000, 250_000, 500_000, 1_000_000].map(ppm)
        );
        assert_eq!(terms.provision_review, ppm(100_000));
        assert_eq!(terms.guarantee_share, ppm(1_000_000));
        assert_eq!(terms.reminder_plan, [-3, 0, 1, 3, 7, 15, 30, 60, 90]);
        assert_eq!(terms.reminder_window, (480, 1_200));
        assert_eq!((terms.first_due_min, terms.first_due_max), (15, 45));
        assert_eq!(
            terms.allocation_order,
            [Part::Costs, Part::Penalty, Part::Interest, Part::Principal]
        );
        assert_eq!((terms.majority_age, terms.hardship_answer_days), (18, 5));
        assert_eq!(terms.guarantor_wait_seconds, 86_400);
        assert!(terms.guarantor_reads_contract);
        // Nobody has set how much may be lent.
        assert_eq!(terms.exposure_limits, []);
        assert_eq!(terms.ussd_max_amount, 0);
    }

    // Verifies: LND-002.
    #[test]
    fn a_product_above_what_the_country_allows_is_closed_and_the_others_stay_open() {
        let version = |rate: u32, penalty: u32, fee: u32| {
            json!({"version": 1, "open": true, "kind": "instalment", "currencyCode": "XAF",
                "amountMinMinor": 10_000, "amountMaxMinor": 500_000, "termMin": 3, "termMax": 12,
                "termUnit": "months", "rhythm": "monthly", "interestMethod": "declining",
                "yearlyRatePpm": rate, "fixedFeeMinor": fee, "markupPpm": 0,
                "dayCount": "actual_365", "penaltyDailyPpm": penalty, "penaltyCapPpm": 0,
                "graceDays": 3, "islamic": false, "cancellationDays": 14, "minAge": 18,
                "levels": [2, 3], "segments": ["retail"], "channels": ["app"],
                "exposureGroup": "consumer", "exposureMaxMinor": 500_000,
                "interestOnPenalty": false, "singleDecisionMaxMinor": 100_000,
                "partialRepayment": true, "advanceSharePpm": 0, "advanceMaxDays": 0,
                "guarantor": "none"})
        };
        let document = |name: &str, one| {
            let key = ("loan_products".to_owned(), name.to_owned());
            (key, json!({"versions": [one]}))
        };
        let documents = [
            document("dear", version(400_000, 0, 0)),
            document("fair", version(120_000, 0, 0)),
            document("fee", version(120_000, 0, 10)),
            document("penal", version(120_000, 1, 0)),
        ];
        let mut terms = terms_of(rulings::loans(&documents.into()).unwrap().products);
        assert!(close_unfit(&mut terms));
        let open: Vec<_> = terms.offered().iter().map(|one| &*one.code).collect();
        assert_eq!(open, ["fair"]);
        assert!(terms.version("dear", 1).is_some());
        assert!(!close_unfit(&mut terms));
    }

    // Verifies: CFG-116.
    #[test]
    fn a_share_that_is_no_whole_number_of_per_cent_is_not_guessed() {
        assert_eq!(percent("then 5"), Some(ppm(50_000)));
        for text in ["", "none", "2.5%", "101%", "5bd"] {
            assert_eq!(percent(text), None, "{text}");
        }
    }
}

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
/// The whole in millionths.
const WHOLE: i32 = 1_000_000;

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

const STORES: &str = "lending.appStoreRules";

fn stores(chosen: &Chosen) -> Result<Vec<StoreRule>, ConfigFault> {
    let own = chosen.law(STORES).map(|_| chosen.law_words(STORES));
    store_rules(own.as_deref())
}

/// `store:per cent:days`, one entry for each store; without entries what the register says.
fn store_rules(own: Option<&[String]>) -> Result<Vec<StoreRule>, ConfigFault> {
    const KEY: &str = STORES;
    let Some(own) = own else {
        // What the register delivers in words.
        return Ok(vec![StoreRule {
            store: "iphone".to_owned(),
            cost_above: Some(Ppm::new(36 * PERCENT).map_err(|_| wrong(KEY, "a share"))?),
            repaid_within_days: Some(60),
        }]);
    };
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
    let all: Option<Vec<_>> = own.iter().map(read).collect();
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

/// The highest daily penalty, sum of penalties and fees. Only all three together are a word of the
/// country: without one of them a product with a penalty or a fee is not offered (W-0037, Q-18).
/// `none` says that the law sets no highest value.
fn extras(chosen: &Chosen) -> Option<[Ppm; 3]> {
    let share = |key: &str, scale: i32| match chosen.law_number(key) {
        Some(most) => {
            let parts = i32::try_from(most).ok()?.checked_mul(scale)?;
            Ppm::new(parts.min(WHOLE)).ok()
        }
        None if chosen.law_says_none(key) => Ppm::new(WHOLE).ok(),
        None => None,
    };
    Some([
        share("loans.penaltyDailyMax", 1)?,
        share("loans.penaltyCapMax", PERCENT)?,
        share("loans.feesMax", PERCENT)?,
    ])
}

/// What the country allows; nothing where the pack does not say what the law asks.
fn caps(chosen: &Chosen) -> Option<(Caps, CostMethod)> {
    const MOST: &str = "loans.yearlyCostMax";
    let most = match (chosen.law_number(MOST), chosen.law_says_none(MOST)) {
        (Some(most), _) => {
            let parts = i32::try_from(most).ok()?.checked_mul(PERCENT)?;
            Some(Ppm::new(parts).ok()?)
        }
        (None, true) => None,
        _ => return None,
    };
    let method = match &*chosen.law_word("loans.yearlyCostMethod")? {
        "effective" => CostMethod::Effective,
        "nominal" => CostMethod::Nominal,
        _ => return None,
    };
    let [penalty_daily_max, penalty_cap, fees_max] = extras(chosen).unwrap_or([Ppm::ZERO; 3]);
    let caps = Caps {
        yearly_cost_max: most,
        penalty_daily_max,
        penalty_cap,
        fees_max,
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
    (mut caps, cost_method): (Caps, CostMethod),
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
    // The institution may stop penalties below what the country allows, never above.
    caps.penalty_cap = caps
        .penalty_cap
        .min(share(chosen, "lending.penaltyCap", 0)?);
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
        review_days: review_days(chosen)?,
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

/// The days in which a person may ask for a review of a refusal (`lending.reviewRequestTime`),
/// never fewer than the country gives (`loans.reviewDays`).
fn review_days(chosen: &Chosen) -> Result<u16, ConfigFault> {
    let own = days(chosen, "lending.reviewRequestTime")?;
    let least = chosen.law_number("loans.reviewDays").unwrap_or(0);
    let least = u16::try_from(least).map_err(|_| wrong("loans.reviewDays", "days"))?;
    Ok(own.max(least))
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

    use std::sync::Arc;

    use kit_contract::Module;
    use kit_telemetry::Buffer;
    use serde_json::json;

    use super::*;

    fn ppm(parts: i32) -> Ppm {
        Ppm::new(parts).unwrap()
    }

    const REGISTER: &str = include_str!("../../../../registers/settings/lending.json");

    // Verifies: LND-003, CFG-113.
    #[test]
    fn a_penalty_or_fee_is_bound_by_the_country() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let of = |values: &[(&str, serde_json::Value)]| {
            let pack = Chosen::pack_with(own, values).unwrap();
            extras(&Chosen::of_pack(REGISTER, &pack, Some(base)).unwrap())
        };
        let (daily, cap) = (
            ("loans.penaltyDailyMax", json!(1_500)),
            ("loans.penaltyCapMax", json!(20)),
        );
        let nothing = Some([Ppm::ZERO; 3]);
        assert_eq!(of(&[]), nothing);
        let all = [daily.clone(), cap.clone(), ("loans.feesMax", json!(3))];
        assert_eq!(of(&all), Some([ppm(1_500), ppm(200_000), ppm(30_000)]));
        let free = [daily, cap, ("loans.feesMax", json!("none"))];
        assert_eq!(of(&free), Some([ppm(1_500), ppm(200_000), ppm(WHOLE)]));
    }

    fn terms_of(products: Vec<Product>) -> Terms {
        read(&Chosen::delivered(REGISTER).unwrap(), products).unwrap()
    }

    fn read(chosen: &Chosen, products: Vec<Product>) -> Result<Terms, StartFault> {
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
            chosen,
            &parties,
            Currency::parse("XAF").unwrap(),
            own,
            allowed,
        )
    }

    /// The register of the module with another value for the row of this key.
    fn with(key: &str, value: &str) -> Chosen {
        Chosen::delivered(&register_with(key, value)).unwrap()
    }

    fn register_with(key: &str, value: &str) -> String {
        let mut register: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
        let rows = register["settings"].as_array_mut().unwrap();
        let own = |row: &&mut serde_json::Value| {
            let keys = row["keys"].as_array().unwrap();
            keys.iter().any(|own| own == key)
        };
        rows.iter_mut().find(own).unwrap()["default"] = value.into();
        register.to_string()
    }

    // Verifies: CFG-113, LND-002.
    #[test]
    fn every_setting_of_lending_changes_the_terms() {
        let delivered = terms_of(Vec::new());
        let order = "interest, costs, penalty, principal";
        for (key, value) in [
            ("lending.maxInstalmentShare", "25%"),
            ("lending.exposureLimit", "750000"),
            ("lending.offerValidity", "3 d"),
            ("lending.applicationLifetime", "10 d"),
            ("lending.reasonCount", "2"),
            ("lending.reviewRequestTime", "60 d"),
            ("lending.firstDueMin", "9 d, 45 d"),
            ("lending.firstDueMax", "15 d, 60 d"),
            ("lending.cancellationReturnTime", "20 d"),
            ("lending.protectedAmount", "400"),
            ("lending.allocationOrder", order),
            ("lending.reminderPlan", "−1, 0, 5 d"),
            ("lending.reminderWindow", "09:00–18:00"),
            ("lending.provisionRates", "current 2%, then 5, 25, 50, 100%"),
            ("lending.provisionReview", "20% of the allowance"),
            ("lending.hardshipAnswerTime", "3 bd"),
            ("lending.guarantorWait", "48 h"),
            ("lending.guaranteeShare", "60%"),
            ("lending.guarantorDocuments", "guarantee"),
            ("lending.bureauCorrectionTime", "12 d"),
            ("lending.providerCacheAge", "5 min"),
            ("lending.ussdMaxAmount", "900"),
        ] {
            let changed = read(&with(key, value), Vec::new()).unwrap();
            assert_ne!(changed, delivered, "{key}");
        }
        // What cannot be understood stops the program; it never stands for the delivered value.
        for (key, value) in [
            ("lending.maxInstalmentShare", "2.5%"),
            ("lending.reasonCount", "300"),
            (
                "lending.allocationOrder",
                "costs, costs, interest, principal",
            ),
            ("lending.reminderWindow", "20:00–08:00"),
            ("lending.provisionRates", "current 9%, then 5, 25, 50, 100%"),
            ("lending.protectedAmount", "much"),
        ] {
            assert!(read(&with(key, value), Vec::new()).is_err(), "{key}");
        }
    }

    // Verifies: CFG-113, LND-002.
    #[test]
    fn the_rules_of_the_stores_are_read_whole_or_refused() {
        let rule = |store: &str, percent: i32, days| StoreRule {
            store: store.to_owned(),
            cost_above: Some(ppm(percent * PERCENT)),
            repaid_within_days: Some(days),
        };
        let of = |entries: &[&str]| {
            let entries: Vec<_> = entries.iter().map(|one| (*one).to_owned()).collect();
            store_rules(Some(&entries))
        };
        assert_eq!(store_rules(None).unwrap(), [rule("iphone", 36, 60)]);
        let both = of(&["iphone:30:90", "android:20:61"]).unwrap();
        assert_eq!(both, [rule("iphone", 30, 90), rule("android", 20, 61)]);
        for wrong in [
            "iphone",
            "iphone:30",
            "iphone:30:90:1",
            ":30:90",
            "iphone:x:90",
        ] {
            let fault = of(&["android:20:61", wrong]).unwrap_err();
            let named = matches!(fault, ConfigFault::Invalid("lending.appStoreRules", _));
            assert!(named, "{wrong}");
        }
        assert!(of(&[]).is_err());
    }

    /// A register in the country XU, where these keys have other values.
    fn in_country(register: &str, values: &[(&str, serde_json::Value)]) -> Chosen {
        let own = include_str!("../../../../countries/xu/pack.json");
        let own = Chosen::pack_with(own, values).unwrap();
        let base = include_str!("../../../../countries/xb/pack.json");
        Chosen::of_pack(register, &own, Some(base)).unwrap()
    }

    // Verifies: CFG-113, LND-002.
    #[test]
    fn a_lender_outside_offers_nothing_here() {
        let offered = |chosen: &Chosen| {
            let parties = include_str!("../../../../registers/settings/parties.json");
            let parties = Chosen::delivered(parties).unwrap();
            let rule = json!({"decision": {"version": 1, "rules": [{"field": "age",
                "least": 18, "reason": "age", "refuses": true}]}});
            let rules = [(("loan_products".to_owned(), "rules".to_owned()), rule)];
            let loans = rulings::loans(&rules.into()).unwrap();
            let random = Arc::new(kit_ids::SystemRandom);
            let institution = "ins_01jv000000e00800000000000a".parse().unwrap();
            let alerts = Alerts::new(
                Module::Lending,
                institution,
                random,
                Arc::new(Buffer::new(10)),
            );
            let currency = Currency::parse("XAF").unwrap();
            terms(chosen, &parties, currency, loans, &alerts).unwrap()
        };
        assert!(offered(&in_country(REGISTER, &[])).is_some());
        let outside = register_with("lending.mode", "`connected`");
        assert!(offered(&in_country(&outside, &[])).is_none());
    }

    // Verifies: CFG-113, LND-002.
    #[test]
    fn the_law_on_loans_comes_from_the_pack_and_without_it_nothing_is_lent() {
        let (caps_of_xu, method) = caps(&in_country(REGISTER, &[])).unwrap();
        assert_eq!(caps_of_xu.yearly_cost_max, Some(ppm(300_000)));
        assert_eq!(caps_of_xu.cancellation_min_days, 10);
        assert_eq!(method, CostMethod::Nominal);
        let changed = in_country(
            REGISTER,
            &[
                ("loans.yearlyCostMax", json!(24)),
                ("loans.coolingOffDays", json!(14)),
                ("loans.yearlyCostMethod", json!("effective")),
            ],
        );
        // A country that sets no highest cost has loans too.
        let free = in_country(REGISTER, &[("loans.yearlyCostMax", json!("none"))]);
        assert_eq!(caps(&free).unwrap().0.yearly_cost_max, None);
        let (changed, method) = caps(&changed).unwrap();
        assert_eq!(changed.yearly_cost_max, Some(ppm(240_000)));
        assert_eq!(changed.cancellation_min_days, 14);
        assert_eq!(method, CostMethod::Effective);
        for key in ["loans.coolingOffDays", "loans.yearlyCostMethod"] {
            assert!(
                caps(&in_country(REGISTER, &[(key, json!("none"))])).is_none(),
                "{key}"
            );
        }
        // A pack that says nothing at all allows nothing.
        assert!(caps(&Chosen::delivered(REGISTER).unwrap()).is_none());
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

    // Verifies: LND-082, CFG-113.
    #[test]
    fn penalties_stop_at_the_stricter_cap_and_a_review_has_the_days_of_the_country() {
        let caps = Caps {
            yearly_cost_max: None,
            penalty_daily_max: ppm(1_000),
            penalty_cap: ppm(200_000),
            fees_max: Ppm::ZERO,
            cancellation_min_days: 7,
            interest_on_penalty: false,
        };
        let cap = |chosen: &Chosen| {
            let parties = include_str!("../../../../registers/settings/parties.json");
            let parties = Chosen::delivered(parties).unwrap();
            let currency = Currency::parse("XAF").unwrap();
            let own = (Vec::new(), (1, Vec::new()));
            let allowed = (caps, CostMethod::Effective);
            let terms = made(chosen, &parties, currency, own, allowed).unwrap();
            terms.caps.penalty_cap
        };
        assert_eq!(cap(&with("lending.penaltyCap", "10%")), ppm(100_000));
        assert_eq!(cap(&with("lending.penaltyCap", "50%")), ppm(200_000));
        let days = |law: u32| {
            let law = [("loans.reviewDays", json!(law))];
            review_days(&in_country(REGISTER, &law)).unwrap()
        };
        assert_eq!((days(3), days(60)), (30, 60));
    }
}

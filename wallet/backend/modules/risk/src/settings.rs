// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module is given: its settings and the few things it asks of others.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use crate::RiskConfirmation;
use crate::release::RuleVersion;
use crate::rules::Catalog;
use crate::screen::{Person, ScreenAnswer};

/// A call to another part that takes time.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The settings of `risk.md` §9 and the rules in force, as the configuration hands them in.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The currency of the institution.
    pub currency: String,
    /// The country of the institution.
    pub home_country: String,
    /// Seconds between the time zone of the institution and UTC.
    pub zone_offset_seconds: i32,
    /// `risk.decisionDeadline`, in milliseconds.
    pub decision_deadline_ms: u64,
    /// `risk.scoreTimeout`, in milliseconds.
    pub score_timeout_ms: u64,
    /// `risk.signalMaxLag`, in seconds.
    pub signal_max_lag_seconds: u64,
    /// `risk.distinctMax`.
    pub distinct_max: i32,
    /// `risk.blockConfirmTime`, in seconds.
    pub block_confirm_seconds: u32,
    /// `risk.listEntryLife` for block, allow and watch entries, in seconds.
    pub list_life_seconds: [u64; 3],
    /// `risk.simStatusMaxAge`, in seconds.
    pub sim_max_age_seconds: u64,
    /// `trust.hintMaxAge`, in seconds.
    pub hint_max_age_seconds: u64,
    /// `risk.signalSample`.
    pub signal_sample: i32,
    /// `risk.upkeepBatch`: rows that one run of the background work takes.
    pub upkeep_batch: i32,
    /// `risk.silentPeriod`, in seconds.
    pub silent_period_seconds: u32,
    /// `risk.urgentRuleLife`, in seconds.
    pub urgent_life_seconds: u32,
    /// `risk.surgeFactor`, in tenths.
    pub surge_factor_tenths: u16,
    /// `risk.screeningDeadline`, in milliseconds.
    pub screening_deadline_ms: u64,
    /// Whether `risk.screeningHoldFrom` is `weak`; `close` otherwise.
    pub hold_weak: bool,
    /// `risk.nameSimilarity`, in percent.
    pub name_similarity_percent: u8,
    /// `risk.screeningListMaxAge`, in seconds.
    pub list_max_age_seconds: u32,
    /// `risk.clearanceLife`, in seconds.
    pub clearance_life_seconds: u32,
    /// `risk.releaseLimit` in minor units of the currency. Nothing where it cannot be read;
    /// then nobody releases alone.
    pub release_limit: Option<i64>,
    /// How far ahead of this clock a time from outside may be, in seconds.
    pub clock_skew_seconds: u32,
    /// The same for the time of a hint of the phone, in seconds.
    pub hint_skew_seconds: u32,
    /// Entries younger than this stay out of the buckets, in seconds.
    pub fold_delay_seconds: u32,
    /// The page of a list where none is asked for, and the largest one.
    pub pages: [u32; 2],
    /// The deadlines and times of cases.
    pub cases: CaseTimes,
    /// The factors of the rating and its thresholds.
    pub rating: RatingSettings,
    /// How monitoring runs.
    pub monitoring: Monitoring,
    /// The settings of kept amounts.
    pub keeping: Keeping,
}

/// The times of cases, in seconds. A business day counts as a calendar day.
#[derive(Debug, Clone)]
pub struct CaseTimes {
    /// `risk.reviewDeadline`.
    pub review: u32,
    /// `risk.caseDeadlines` of screening cases.
    pub screening: u32,
    /// The same of fraud cases.
    pub fraud: u32,
    /// The same of cases of money laundering.
    pub aml: u32,
    /// The same of cases on staff.
    pub insider: u32,
    /// The same of ratings to accept.
    pub rating: u32,
    /// `risk.claimTimeout`.
    pub claim_timeout: u32,
    /// `risk.informationTime`.
    pub information: u32,
    /// `risk.reportDeadline`; where it cannot be read, a report is due at once.
    pub report: Option<u32>,
    /// `risk.fileMax`, in bytes.
    pub file_max: u64,
}

impl Default for CaseTimes {
    fn default() -> Self {
        Self {
            review: 8 * 3_600,
            screening: 86_400,
            fraud: 2 * 86_400,
            aml: 5 * 86_400,
            insider: 2 * 86_400,
            rating: 10 * 86_400,
            claim_timeout: 3_600,
            information: 5 * 86_400,
            report: None,
            file_max: 10 * 1_048_576,
        }
    }
}

impl CaseTimes {
    /// The deadline of a case of this kind. An unknown kind gets the shortest one.
    #[must_use]
    pub fn deadline(&self, kind: &str) -> i64 {
        i64::from(match kind {
            "screening" => self.screening,
            "fraud" => self.fraud,
            "aml" => self.aml,
            "insider" => self.insider,
            "rating" => self.rating,
            _ => self.review,
        })
    }
}

/// A factor of the rating: its weight and the points of each class.
#[derive(Debug, Clone)]
pub struct Factor {
    /// The name of the factor.
    pub name: &'static str,
    /// Its weight, in percent.
    pub weight: u32,
    /// The points of an unknown or unlisted class.
    pub unknown: u32,
    /// Class and points.
    pub classes: Vec<(&'static str, u32)>,
}

/// `risk.ratingFactors`, `risk.ratingThresholds`, `risk.ratingReview` and the countries.
#[derive(Debug, Clone)]
pub struct RatingSettings {
    /// The factors, as §18 sets them.
    pub factors: Vec<Factor>,
    /// Points from which the rating is `medium`.
    pub medium: u32,
    /// Points from which the rating is `high`.
    pub high: u32,
    /// Seconds until the review of a `low`, `medium` and `high` or `prohibited` rating.
    pub review_days: [u32; 3],
    /// `risk.highRiskCountries`; nothing where they cannot be read.
    pub high_risk_countries: Option<Vec<String>>,
    /// Countries of the class `raised`.
    pub raised_countries: Vec<String>,
    /// How long a result of a case counts for the behaviour, in days.
    pub behaviour_days: u32,
}

impl Default for RatingSettings {
    fn default() -> Self {
        let factor = |name, weight, unknown, classes: &[(&'static str, u32)]| Factor {
            name,
            weight,
            unknown,
            classes: classes.to_vec(),
        };
        let country = [
            ("home", 0),
            ("other", 30),
            ("raised", 60),
            ("high_risk", 100),
        ];
        let occupation = [
            ("employed", 10),
            ("no_income", 20),
            ("self_employed", 40),
            ("cash_intensive", 80),
        ];
        let product = [
            ("wallet", 10),
            ("savings_or_loan", 20),
            ("agent_or_merchant", 60),
            ("company", 60),
            ("cross_border", 70),
        ];
        let channel = [
            ("branch", 10),
            ("app", 20),
            ("agent_assisted", 50),
            ("ussd", 60),
        ];
        let behaviour = [
            ("usual", 10),
            ("watch", 40),
            ("raised", 60),
            ("suspicion", 100),
        ];
        let public = [("none", 0), ("former", 70), ("present_or_related", 100)];
        Self {
            factors: vec![
                factor("country", 20, 60, &country),
                factor("occupation", 15, 60, &occupation),
                factor("product", 15, 70, &product),
                factor("channel", 10, 60, &channel),
                factor("behaviour", 30, 100, &behaviour),
                factor("public_function", 10, 50, &public),
            ],
            medium: 25,
            high: 50,
            review_days: [1_825, 1_095, 365],
            high_risk_countries: None,
            raised_countries: Vec::new(),
            behaviour_days: 365,
        }
    }
}

/// `risk.monitoringTimes`: how long after the end of a period its run starts, in seconds.
#[derive(Debug, Clone)]
pub struct Monitoring {
    /// Of the hourly run.
    pub hourly_delay: u32,
    /// Of the daily run.
    pub daily_delay: u32,
}

impl Default for Monitoring {
    fn default() -> Self {
        Self {
            hourly_delay: 600,
            daily_delay: 7_200,
        }
    }
}

/// The settings of `trust.md` §4.6 that this module checks itself.
#[derive(Debug, Clone)]
pub struct Keeping {
    /// `trust.keepAtReceiver`.
    pub on: bool,
    /// `trust.keepWindow`, in seconds.
    pub window: u32,
    /// `trust.keepTime`, in seconds.
    pub time: u32,
    /// `trust.keepPerReporter`.
    pub per_reporter: u32,
}

impl Default for Keeping {
    fn default() -> Self {
        Self {
            on: false,
            window: 86_400,
            time: 86_400,
            per_reporter: 2,
        }
    }
}

impl Settings {
    /// The defaults of the document.
    #[must_use]
    pub fn new(currency: &str, home_country: &str) -> Self {
        Self {
            currency: currency.to_owned(),
            home_country: home_country.to_owned(),
            zone_offset_seconds: 0,
            decision_deadline_ms: 80,
            score_timeout_ms: 40,
            signal_max_lag_seconds: 60,
            distinct_max: 1_000,
            block_confirm_seconds: 86_400,
            list_life_seconds: [730 * 86_400, 90 * 86_400, 365 * 86_400],
            sim_max_age_seconds: 72 * 3_600,
            hint_max_age_seconds: 60,
            signal_sample: 1_000,
            upkeep_batch: 1_000,
            silent_period_seconds: 7 * 86_400,
            urgent_life_seconds: 72 * 3_600,
            surge_factor_tenths: 30,
            screening_deadline_ms: 3_000,
            hold_weak: false,
            name_similarity_percent: 85,
            list_max_age_seconds: 48 * 3_600,
            clearance_life_seconds: 365 * 86_400,
            release_limit: None,
            clock_skew_seconds: 300,
            hint_skew_seconds: 60,
            fold_delay_seconds: 60,
            pages: [50, 200],
            cases: CaseTimes::default(),
            rating: RatingSettings::default(),
            monitoring: Monitoring::default(),
            keeping: Keeping::default(),
        }
    }
}

impl Settings {
    /// The rows of a page of a list.
    pub(crate) fn page(&self, asked: Option<u32>) -> i64 {
        let [usual, most] = self.pages;
        i64::from(asked.unwrap_or(usual).clamp(1, most.max(1)))
    }
}

/// What the module asks of the parts around it. Whatever is not supplied is refused or unknown.
pub trait Ports: Send + Sync {
    /// The present settings.
    fn settings(&self) -> Arc<Settings>;

    /// Whether the evidence is `approve+` of this person, or two staff signatures, over exactly
    /// this content (`RSK-009`).
    fn protection_evidence<'a>(
        &'a self,
        _party: &'a str,
        _content: &'a str,
        _evidence: &'a [RiskConfirmation],
    ) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Whether the pass of the phone, or the USSD session, is the person's own (`RSK-007`).
    fn person_answered<'a>(&'a self, _party: &'a str, _proof: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// The account number behind a payee, for the lists. It is hashed at once and not kept.
    fn account_of<'a>(&'a self, _payee: &'a str) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// The outside score of an act, where the connector `fraud_monitoring` is active.
    fn score<'a>(&'a self, _subject: &'a str) -> Option<Later<'a, Option<u32>>> {
        None
    }

    /// Staff are to be told that the events are behind (`RSK-015`).
    fn events_behind(&self) {}

    /// Whether the connector `fraud_monitoring` is to be told of decisions (`RSK-051`).
    fn reports_to_connector(&self) -> bool {
        false
    }

    /// Hands one report to the connector: IDs, codes and amounts only. Whether it took it.
    fn report<'a>(&'a self, _body: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Tells the owner of a list entry that it ends soon (`RSK-040`). Whether it was done.
    fn tell_owner<'a>(&'a self, _owner: &'a str, _entry: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Staff are to be told that signals differ from their recalculation (`RSK-014`).
    fn signals_differ(&self, _count: i64) {}

    /// What a set of rules may name.
    fn catalog(&self) -> Catalog {
        Catalog::default()
    }

    /// Whether this is the signature of this person of the staff over this digest. It is
    /// checked against keys that the instance trusts itself (`RSK-032`).
    fn signed(&self, _staff: &str, _digest: &[u8], _signature: &[u8]) -> bool {
        false
    }

    /// The content of a version of the kind `risk_rules` that `configuration` holds.
    fn rule_version<'a>(&'a self, _version: &'a str) -> Later<'a, Option<RuleVersion>> {
        Box::pin(core::future::ready(None))
    }

    /// `config.PutTrial`: whether the result was taken. `run` is `trial` or `silent`.
    fn put_trial<'a>(
        &'a self,
        _content_hash: &'a [u8],
        _run: &'a str,
        _result: &'a str,
    ) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// The facts of the reference data, one JSON object for each act (`RSK-030`).
    fn reference_acts(&self) -> Vec<String> {
        Vec::new()
    }

    /// Staff are to be told that far more acts are stopped than usual (`RSK-035`).
    fn surge(&self, _rules: &[String]) {}

    /// Asks the connector `screening` about one subject; nothing without an answer.
    fn screen<'a>(
        &'a self,
        _subject: &'a str,
        _screening: &'a str,
    ) -> Later<'a, Option<ScreenAnswer>> {
        Box::pin(core::future::ready(None))
    }

    /// The names and the year of birth of a subject, to be compared and not kept.
    fn person<'a>(&'a self, _subject: &'a str) -> Later<'a, Option<Person>> {
        Box::pin(core::future::ready(None))
    }

    /// The names of an entry of a list.
    fn entry_names<'a>(&'a self, _list: &'a str, _entry: &'a str) -> Later<'a, Vec<String>> {
        Box::pin(core::future::ready(Vec::new()))
    }

    /// The parties after this one, in one order; nothing where they cannot be listed.
    fn parties_after<'a>(&'a self, _after: &'a str, _most: i64) -> Later<'a, Option<Vec<String>>> {
        Box::pin(core::future::ready(None))
    }

    /// The classes of a party for its rating (§18); nothing where they cannot be read.
    fn profile<'a>(&'a self, _party: &'a str) -> Later<'a, Option<crate::Profile>> {
        Box::pin(core::future::ready(None))
    }

    /// Tells the authorised group that a report of suspicion waits, at 50% and at 80% of
    /// `risk.reportDeadline` (`RSK-083`). Whether it was done.
    fn tell_authorised<'a>(&'a self, _report: &'a str, _most: bool) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }

    /// Keeps a text in the vault and returns its reference; nothing where it cannot.
    fn keep_text<'a>(
        &'a self,
        _owner: &'a str,
        _text: &'a kit_contract::PersonalText,
    ) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// Checks the content of a file and keeps it; nothing where it is not taken (`WLT-1710`).
    fn keep_file<'a>(
        &'a self,
        _owner: &'a str,
        _file: &'a crate::RiskFilePart,
    ) -> Later<'a, Option<String>> {
        Box::pin(core::future::ready(None))
    }

    /// One part of a kept file.
    fn read_file<'a>(
        &'a self,
        _reference: &'a str,
        _position: u32,
    ) -> Later<'a, Option<crate::RiskFilePart>> {
        Box::pin(core::future::ready(None))
    }

    /// `party.SetStatus` to `restricted` (`RSK-066`). Whether it is done.
    fn restrict_party<'a>(&'a self, _party: &'a str) -> Later<'a, bool> {
        Box::pin(core::future::ready(false))
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of the module.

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
    /// `risk.rescreenTime`, in seconds.
    pub rescreen_seconds: u32,
    /// `risk.ruleReviewAge`, in seconds.
    pub rule_review_seconds: u32,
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
    /// `incidents.fraudReportHours` of the country pack; unknown means at once.
    pub fraud_report_hours: Option<u32>,
    /// `complaints.fraudNotifyMinutes`, where `networks.fraudRegister` names a register of
    /// reported accounts; nothing where there is none.
    pub fraud_register_minutes: Option<u32>,
    /// `risk.recheckShare`, in parts of a million.
    pub recheck_share_ppm: u32,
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
    /// `aml.alertHours` of the country pack for a high, a medium and a low severity, in
    /// seconds; nothing where the pack names none.
    pub alert: Option<[u32; 3]>,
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
            alert: None,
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

impl CaseTimes {
    /// The deadline of a case that an alert opens or joins (`RSK-113`): that of its kind, or the
    /// longest handling time of its severity where this is shorter. Fraud, a rule on staff and
    /// every person with a high rating are of high severity, and the rest is of medium severity.
    #[must_use]
    pub fn alert_deadline(&self, kind: &str, rated_high: bool) -> i64 {
        let usual = self.deadline(kind);
        let Some([high, medium, _]) = self.alert else {
            return usual;
        };
        let severe = rated_high || kind != "aml";
        usual.min(i64::from(if severe { high } else { medium }))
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
            rescreen_seconds: 86_400,
            rule_review_seconds: 90 * 86_400,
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
            fraud_report_hours: None,
            fraud_register_minutes: None,
            recheck_share_ppm: 10_000,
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

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of §9 and where they come from.

use core::time::Duration;

/// The settings of §9 as they count now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// `card.disputeWindow`.
    pub dispute_window: Duration,
    /// `card.evidenceReminder`.
    pub evidence_reminder: Duration,
    /// `card.provisionalCredit`; none is off.
    pub provisional_credit: Option<Duration>,
    /// `card.provisionalDebitNotice`.
    pub provisional_debit_notice: Duration,
    /// `card.topupDayMax`, in minor units.
    pub topup_day_max: i64,
    /// `card.topupCardMax`, in minor units, for one outside card and day.
    pub topup_card_max: i64,
    /// `card.newCardWaiting`.
    pub new_card_waiting: Duration,
    /// `card.newCardMax`, in minor units.
    pub new_card_max: i64,
    /// `card.onlineApprovalLifetime`.
    pub online_approval_lifetime: Duration,
    /// `card.onlineFallback`: `refuse`, `device_of_processor` or `sms_code`.
    pub online_fallback: String,
    /// Whether the country pack permits a code by SMS.
    pub sms_permitted: bool,
    /// `card.clearingTolerance`, in percent.
    pub clearing_tolerance: u32,
    /// `card.standInPaymentMax`, in minor units.
    pub stand_in_payment_max: i64,
    /// `card.standInDayMax`, in minor units.
    pub stand_in_day_max: i64,
    /// `card.maxPerPerson`.
    pub max_per_person: i64,
    /// `card.requestLifetime`.
    pub request_lifetime: Duration,
    /// `card.activationReminder`.
    pub activation_reminder: Duration,
    /// `card.activationLifetime`.
    pub activation_lifetime: Duration,
    /// `card.activationAttempts`.
    pub activation_attempts: u32,
    /// `card.renewalLead`.
    pub renewal_lead: Duration,
    /// `card.secureSessionLifetime`.
    pub session_lifetime: Duration,
    /// `card.singleUseLifetime`.
    pub single_use_lifetime: Duration,
    /// `card.delayedCategories`.
    pub delayed_categories: Vec<String>,
    /// `card.categoryUnlockDelay`.
    pub unlock_delay: Duration,
    /// `card.temporaryMaxDuration`.
    pub temporary_max: Duration,
    /// `card.authorisationDeadline`.
    pub authorisation_deadline: Duration,
    /// The country of the institution; every other one is abroad.
    pub home_country: String,
    /// The IANA zone of the institution: day and month of a card limit are its calendar.
    pub time_zone: String,
    /// `card.holdLifetime`.
    pub hold_lifetime: Duration,
    /// `card.holdLifetimeLong`.
    pub hold_lifetime_long: Duration,
    /// `card.longHoldCategories`.
    pub long_hold_categories: Vec<String>,
    /// Cash from a machine with a code; off without it.
    pub cash: Option<CashSettings>,
}

/// The settings of cash with a code, where an institution offers it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CashSettings {
    /// `card.cashPartner`: the processor of the machines, as `movement` knows it.
    pub partner: String,
    /// `card.cashLifetime`.
    pub lifetime: Duration,
    /// `card.cashStep`, in minor units.
    pub step: i64,
    /// `card.cashAttempts`.
    pub attempts: u32,
    /// `card.cashMachineAttempts`.
    pub machine_attempts: u32,
    /// `card.cashAttemptWindow`.
    pub attempt_window: Duration,
    /// `card.cashReportTime`.
    pub report_time: Duration,
}

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;

impl Settings {
    /// The defaults of the module document.
    #[must_use]
    pub fn defaults(home_country: &str) -> Self {
        Self {
            online_approval_lifetime: Duration::from_secs(300),
            online_fallback: "refuse".to_owned(),
            sms_permitted: false,
            dispute_window: Duration::from_secs(120 * DAY),
            evidence_reminder: Duration::from_secs(3 * DAY),
            provisional_credit: None,
            provisional_debit_notice: Duration::from_secs(10 * DAY),
            topup_day_max: 0,
            topup_card_max: 0,
            new_card_waiting: Duration::from_secs(2 * DAY),
            new_card_max: 0,
            clearing_tolerance: 20,
            stand_in_payment_max: 0,
            stand_in_day_max: 0,
            max_per_person: 5,
            request_lifetime: Duration::from_secs(DAY),
            activation_reminder: Duration::from_secs(30 * DAY),
            activation_lifetime: Duration::from_secs(60 * DAY),
            activation_attempts: 3,
            renewal_lead: Duration::from_secs(45 * DAY),
            session_lifetime: Duration::from_secs(60),
            single_use_lifetime: Duration::from_secs(DAY),
            delayed_categories: vec!["gambling".to_owned()],
            unlock_delay: Duration::from_secs(DAY),
            temporary_max: Duration::from_secs(30 * DAY),
            authorisation_deadline: Duration::from_millis(800),
            home_country: home_country.to_owned(),
            time_zone: "Etc/UTC".to_owned(),
            hold_lifetime: Duration::from_secs(7 * DAY),
            hold_lifetime_long: Duration::from_secs(30 * DAY),
            long_hold_categories: vec!["hotels".to_owned(), "car_hire".to_owned()],
            cash: None,
        }
    }
}

/// Gives the settings that count now.
pub trait Configuration: Send + Sync {
    /// The settings.
    fn settings(&self) -> Settings;
}

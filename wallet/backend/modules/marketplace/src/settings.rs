// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of marketplace.md §9 that the built operations use.

use std::collections::BTreeMap;

use kit_ids::{Instant, PartnerId};
use kit_money::{Currency, Money};

/// When a mini app is stopped by itself (`MKT-021`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thresholds {
    /// `market.stopErrorShare`, in parts per million.
    pub error_share: u32,
    /// `market.stopComplaintCount`.
    pub complaints: u32,
}

/// A fact of the module by which the list may be ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RankingFact {
    /// The mini app that was made last comes first.
    Newest,
    /// The lowest age limit comes first.
    Youngest,
}

impl RankingFact {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Newest => "newest",
            Self::Youngest => "youngest",
        }
    }
}

/// `market.rankingRule` as the institution published it (`MKT-060`): in force from its date
/// until a later one is. Mini apps that the facts do not tell apart stand in the order of their
/// IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankingRule {
    /// From when it orders the list.
    pub from: Instant,
    /// What decides, the first one first.
    pub facts: Vec<RankingFact>,
}

/// The settings, at their defaults from [`Settings::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `market.reviewPeriod`, in days.
    pub review_days: u32,
    /// `market.reviewGrace`, in days.
    pub grace_days: u32,
    /// `market.rolloutSteps`, in parts per million.
    pub rollout_steps: Vec<i32>,
    /// `market.rolloutStepTime`, in seconds.
    pub step_seconds: u32,
    /// The thresholds of the institution.
    pub stop: Thresholds,
    /// The thresholds of single partners.
    pub stop_by_partner: BTreeMap<PartnerId, Thresholds>,
    /// `market.stopMinCalls`.
    pub stop_min_calls: u32,
    /// `market.stopWindow`, in seconds.
    pub stop_window_seconds: u32,
    /// `market.codeLifetime`, in seconds.
    pub code_seconds: u32,
    /// `market.requestLifetime`, in seconds.
    pub request_seconds: u32,
    /// `market.deletionDays`.
    pub deletion_days: u32,
    /// `market.noticeRetry`, in seconds.
    pub notice_retry_seconds: u32,
    /// The device functions that a mini app may ask for (`MKT-011`).
    pub capabilities: Vec<String>,
    /// The addresses of the test area (`MKT-015`).
    pub test_addresses: Vec<String>,
    /// The test money of each test customer.
    pub test_balance: Money,
    /// Minutes by which the time of the institution is ahead of UTC, for opening hours.
    pub utc_offset_minutes: i32,
    /// `market.benefitHold`, in days; an offer may set its own.
    pub benefit_hold_days: u32,
    /// `market.pointsLifetime`, in days.
    pub points_lifetime_days: u32,
    /// `market.expiryNotice`, in days.
    pub expiry_notice_days: u32,
    /// `market.minRedeem`, in points.
    pub min_redeem: u32,
    /// `market.couponAttempts`.
    pub coupon_attempts: u32,
    /// How often a marketing message is tried before it is given up.
    pub marketing_tries: u32,
    /// `market.referralMax`, rewards per referrer and year.
    pub referral_max: u32,
    /// `market.referralWindow`, in days.
    pub referral_window_days: u32,
    /// `market.referralMinAmount`, the value of the country; without one no referral
    /// qualifies.
    pub referral_min_amount: Option<Money>,
    /// The address that partner servers call; without one no signed call is taken.
    pub partner_address: Option<String>,
    /// `market.endRefundDays`.
    pub end_refund_days: u32,
    /// `market.paidPlacesMax`, for each list; zero switches paid places off.
    pub paid_places_max: u32,
    /// `market.rankingRule`, each with its date; without one in force the order is `listed`.
    pub ranking_rules: Vec<RankingRule>,
    /// The points currency of the institution.
    pub points_currency: Currency,
}

impl Settings {
    /// The defaults of the document, with this test money and points currency.
    #[must_use]
    pub fn new(test_balance: Money, points_currency: Currency) -> Self {
        Self {
            review_days: 365,
            grace_days: 30,
            rollout_steps: vec![10_000, 100_000, 500_000, 1_000_000],
            step_seconds: 24 * 3600,
            stop: Thresholds {
                error_share: 50_000,
                complaints: 10,
            },
            stop_by_partner: BTreeMap::new(),
            stop_min_calls: 200,
            stop_window_seconds: 15 * 60,
            code_seconds: 60,
            request_seconds: 15 * 60,
            deletion_days: 30,
            notice_retry_seconds: 72 * 3600,
            capabilities: Vec::new(),
            test_addresses: Vec::new(),
            test_balance,
            utc_offset_minutes: 0,
            benefit_hold_days: 14,
            points_lifetime_days: 730,
            expiry_notice_days: 30,
            min_redeem: 100,
            coupon_attempts: 5,
            marketing_tries: 3,
            referral_max: 10,
            referral_window_days: 30,
            referral_min_amount: None,
            partner_address: None,
            end_refund_days: 60,
            paid_places_max: 1,
            ranking_rules: Vec::new(),
            points_currency,
        }
    }

    /// No fact twice in a rule, and no two rules of one date.
    fn rankings_hold(&self) -> bool {
        self.ranking_rules.iter().enumerate().all(|(at, rule)| {
            let once = rule.facts.iter().enumerate();
            let once = once
                .into_iter()
                .all(|(n, fact)| !rule.facts.iter().take(n).any(|other| other == fact));
            let others = self.ranking_rules.iter().take(at);
            once && !others.into_iter().any(|other| other.from == rule.from)
        })
    }

    /// Refuses values outside the bounds of the document.
    ///
    /// # Errors
    /// The key of the first setting that is out of its bounds.
    pub fn check(&self) -> Result<(), &'static str> {
        let within = |value: u32, low: u32, high: u32| (low..=high).contains(&value);
        let thresholds = |t: &Thresholds| {
            within(t.error_share, 10_000, 500_000) && within(t.complaints, 2, 1_000)
        };
        let steps = &self.rollout_steps;
        let ascending = steps.iter().zip(steps.iter().skip(1)).all(|(a, b)| a < b);
        let ends = steps.first().is_some_and(|first| *first > 0)
            && steps.last() == Some(&1_000_000)
            && steps.len() <= 20;
        let checks = [
            (within(self.paid_places_max, 0, 3), "market.paidPlacesMax"),
            (self.rankings_hold(), "market.rankingRule"),
            (within(self.review_days, 90, 365), "market.reviewPeriod"),
            (within(self.grace_days, 0, 90), "market.reviewGrace"),
            (ascending && ends, "market.rolloutSteps"),
            (
                within(self.step_seconds, 3600, 14 * 86_400),
                "market.rolloutStepTime",
            ),
            (thresholds(&self.stop), "market.stopErrorShare"),
            (
                self.stop_by_partner.values().all(thresholds),
                "market.stopComplaintCount",
            ),
            (
                within(self.stop_min_calls, 10, 100_000),
                "market.stopMinCalls",
            ),
            (
                within(self.stop_window_seconds, 300, 86_400),
                "market.stopWindow",
            ),
            (within(self.code_seconds, 10, 300), "market.codeLifetime"),
            (within(self.deletion_days, 1, 90), "market.deletionDays"),
            (
                within(self.request_seconds, 120, 86_400),
                "market.requestLifetime",
            ),
            (
                within(self.notice_retry_seconds, 3600, 7 * 86_400),
                "market.noticeRetry",
            ),
            (
                self.utc_offset_minutes.unsigned_abs() <= 14 * 60,
                "utcOffset",
            ),
            (within(self.benefit_hold_days, 0, 60), "market.benefitHold"),
            (
                within(self.points_lifetime_days, 180, 3650),
                "market.pointsLifetime",
            ),
            (
                within(self.expiry_notice_days, 30, 90),
                "market.expiryNotice",
            ),
            (within(self.min_redeem, 1, 100_000), "market.minRedeem"),
            (within(self.coupon_attempts, 3, 20), "market.couponAttempts"),
            (within(self.marketing_tries, 1, 10), "market.marketingTries"),
            (within(self.referral_max, 0, 100), "market.referralMax"),
            (
                within(self.end_refund_days, 14, 180),
                "market.endRefundDays",
            ),
            (
                within(self.referral_window_days, 7, 180),
                "market.referralWindow",
            ),
            (
                self.referral_min_amount.is_none_or(|m| m.minor_units() > 0),
                "market.referralMinAmount",
            ),
        ];
        match checks.iter().find(|(fits, _)| !fits) {
            Some((_, key)) => Err(key),
            None => Ok(()),
        }
    }
}

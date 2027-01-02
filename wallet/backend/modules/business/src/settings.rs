// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings that the parts built so far read, with their bounds (business.md §9).

use std::time::Duration;

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

/// Settings of payment files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileSettings {
    /// `business.maxFileLines`.
    pub max_lines: usize,
    /// `business.maxFileSize`, in bytes.
    pub max_size: u64,
    /// `business.similarPaymentDays`.
    pub similar_days: u32,
}

/// `business.reminderPlan`: rising days after the due date, at most five.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReminderPlan([i32; 5]);

impl ReminderPlan {
    /// The plan with these days; none sends no reminder.
    #[must_use]
    pub fn new(days: &[i32]) -> Option<Self> {
        let rising = days.windows(2).all(|pair| pair.first() < pair.last());
        if !rising || days.first().is_some_and(|day| *day < 1) {
            return None;
        }
        // A place without a day holds zero, which is no day of a plan.
        let mut plan = [0; 5];
        plan.get_mut(..days.len())?.copy_from_slice(days);
        Some(Self(plan))
    }

    pub(crate) fn days(self) -> Vec<i32> {
        self.0.into_iter().filter(|day| *day > 0).collect()
    }
}

/// Values of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The settings of payment files.
    pub files: FileSettings,
    /// `business.inviteLifetime`.
    pub invite_lifetime: Duration,
    /// `business.ownerChangeDelay`.
    pub owner_change_delay: Duration,
    /// `business.approvalLifetime`.
    pub approval_lifetime: Duration,
    /// `business.supplierWait`.
    pub supplier_wait: Duration,
    /// `business.reminderAfter`.
    pub reminder_after: Duration,
    /// `business.urgentReminderAfter`.
    pub urgent_reminder_after: Duration,
    /// `business.reminderPlan`.
    pub reminder_plan: ReminderPlan,
    /// `business.deliveryRetry`: then the administrators are told.
    pub delivery_retry: Duration,
    /// `business.lateShift`.
    pub late_shift: Duration,
    /// `business.debitReserve`, in percent of the debits that can still come back.
    pub debit_reserve: u8,
    /// `business.userReviewPeriod`.
    pub user_review_period: Duration,
    /// `business.userReviewGrace`.
    pub user_review_grace: Duration,
    /// `business.softwareClockSkew`: how far the time of a signed call of company software may
    /// be off (`BUS-100`).
    pub signature_skew: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            signature_skew: Duration::from_secs(60),
            files: FileSettings {
                max_lines: 10_000,
                max_size: 10 * 1024 * 1024,
                similar_days: 7,
            },
            invite_lifetime: Duration::from_secs(7 * DAY),
            owner_change_delay: Duration::from_secs(DAY),
            approval_lifetime: Duration::from_secs(DAY),
            supplier_wait: Duration::from_secs(DAY),
            reminder_after: Duration::from_secs(4 * HOUR),
            urgent_reminder_after: Duration::from_secs(HOUR),
            reminder_plan: ReminderPlan([3, 10, 20, 0, 0]),
            delivery_retry: Duration::from_secs(2 * DAY),
            late_shift: Duration::from_secs(14 * DAY),
            debit_reserve: 10,
            user_review_period: Duration::from_secs(365 * DAY),
            user_review_grace: Duration::from_secs(30 * DAY),
        }
    }
}

impl Settings {
    /// Whether every value is within its bounds.
    ///
    /// # Errors
    /// The key of the setting that is not.
    pub fn check(&self) -> Result<(), &'static str> {
        let files = self.files;
        if !(100..=100_000).contains(&files.max_lines) {
            return Err("business.maxFileLines");
        }
        if !(1024 * 1024..=100 * 1024 * 1024).contains(&files.max_size) {
            return Err("business.maxFileSize");
        }
        if !(1..=90).contains(&files.similar_days) {
            return Err("business.similarPaymentDays");
        }
        let within = |value: Duration, low: u64, high: u64| (low..=high).contains(&value.as_secs());
        if !within(self.signature_skew, 10, 60) {
            return Err("business.softwareClockSkew");
        }
        if !within(self.invite_lifetime, DAY, 30 * DAY) {
            return Err("business.inviteLifetime");
        }
        if !within(self.owner_change_delay, DAY, 7 * DAY) {
            return Err("business.ownerChangeDelay");
        }
        if !within(self.approval_lifetime, HOUR, 30 * DAY) {
            return Err("business.approvalLifetime");
        }
        if !within(self.supplier_wait, 0, 7 * DAY) {
            return Err("business.supplierWait");
        }
        if !within(self.reminder_after, HOUR / 2, 72 * HOUR) {
            return Err("business.reminderAfter");
        }
        if !within(self.urgent_reminder_after, HOUR / 4, DAY) {
            return Err("business.urgentReminderAfter");
        }
        if !within(self.delivery_retry, HOUR, 7 * DAY) {
            return Err("business.deliveryRetry");
        }
        if !within(self.late_shift, DAY, 90 * DAY) {
            return Err("business.lateShift");
        }
        if !within(self.user_review_period, 90 * DAY, 365 * DAY) {
            return Err("business.userReviewPeriod");
        }
        if !within(self.user_review_grace, 7 * DAY, 90 * DAY) {
            return Err("business.userReviewGrace");
        }
        if self.debit_reserve > 100 {
            return Err("business.debitReserve");
        }
        Ok(())
    }
}

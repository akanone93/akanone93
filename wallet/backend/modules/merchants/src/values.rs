// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the settings of the institution say (merchants.md §9).

use kit_ids::WebBase;

/// What may be sold under a category.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    /// Four digits.
    pub code: String,
    /// Only with a decision of the staff.
    pub restricted: bool,
    /// How many papers a decision needs.
    pub papers: u32,
}

/// The settings. A category that is not listed is forbidden (MER-004).
#[derive(Clone, Debug)]
pub struct Values {
    /// `merchant.categories` without the forbidden ones.
    pub categories: Vec<Category>,
    /// Names that nobody may use: reserved ones and those of the institution (MER-021).
    pub reserved_names: Vec<String>,
    /// The version of the contract that is offered.
    pub contract_version: String,
    /// Whether an approved merchant is paid at once after its first days.
    pub settles_at_once: bool,
    /// `merchant.shopsMax`.
    pub shops_max: u32,
    /// `merchant.tillsMax`.
    pub tills_max: u32,
    /// `merchant.shiftMax` in seconds.
    pub shift_seconds: u32,
    /// `merchant.dynamicCodeLifetime` in seconds.
    pub code_seconds: u32,
    /// `merchant.linkLifetimeMax` in seconds.
    pub link_seconds: u32,
    /// `merchant.presentedNoApprovalMax` in minor units; absent: every payment is approved.
    pub presented_max: Option<i64>,
    /// `merchant.refundPeriod` in seconds.
    pub refund_seconds: u32,
    /// `merchant.priceListMax`.
    pub price_list_max: u32,
    /// `merchant.newMerchantDays` in seconds.
    pub new_seconds: u32,
    /// `merchant.disputeRatioMax` in parts per million.
    pub dispute_ratio_ppm: u32,
    /// The number of disputes below which the share says nothing.
    pub dispute_least: u32,
    /// `merchant.riskThresholds`.
    pub risk: RiskValues,
    /// `merchant.evidencePeriod` in seconds.
    pub evidence_seconds: u32,
    /// `merchant.keyOverlapMax` in seconds.
    pub key_overlap_seconds: u32,
    /// `merchant.webhookSchedule`: seconds after each failed attempt.
    pub webhook_schedule: Vec<u32>,
    /// `merchant.noticeKept` in seconds.
    pub notice_seconds: u32,
    /// `merchant.ussdHistory`.
    pub ussd_history: u32,
    /// Rows of one page.
    pub page: u32,
    /// The time zone of the business day.
    pub zone: String,
    /// The country, two capital letters.
    pub country: String,
    /// The town that a code shows, at most 15 characters.
    pub town: String,
    /// The address of the institution in front of payment links, and in every code.
    pub web: WebBase,
    /// The rule for receipts.
    pub receipts: PaperRule,
    /// The rule for credit notes, the papers of refunds.
    pub credit_notes: PaperRule,
    /// Templates of the national scheme for codes, with their numbers.
    pub national: Vec<(u8, String)>,
}

/// What `taxes.documents` asks for a kind of paper of a shop (`MER-100`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaperRule {
    /// Nothing is registered.
    Free,
    /// Registered before it is handed out. The hours are the period in which it may be registered
    /// afterwards when the authority did not answer; without them it is held back until then.
    Before(Option<u16>),
    /// Handed out at once and registered within so many hours.
    After(u16),
}

/// When a day of a merchant is reported to `risk` (MER-083).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RiskValues {
    /// Sales of a day below this are never sudden growth.
    pub growth_floor: i64,
    /// How many times the usual day.
    pub growth_times: u32,
    /// Refunds of a day below this are never reported.
    pub refund_floor: i64,
    /// Share of the sales of the day in parts per million.
    pub refund_share_ppm: u32,
}

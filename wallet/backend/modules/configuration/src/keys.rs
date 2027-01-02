// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every key of a country pack (countries/README §6) with its direction, whether a customer
//! may set it, whether its value may be a table, and whose pack decides (§2.1). `<n>` stands
//! for a customer level from 0 to 3.

use crate::values::Rule;

/// Which pack decides a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The home country alone.
    Home,
    /// The place of residence of the person.
    Customer,
    /// The place of the outlet.
    Outlet,
    /// The place of the seller.
    Seller,
    /// Each entry by itself.
    Entry,
}

/// What is known of a key.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    /// The name, with `<n>` for a level.
    pub name: &'static str,
    /// Its direction.
    pub rule: Rule,
    /// Whether a customer may set it.
    pub customer: bool,
    /// Whether the value may be a list or object that is only compared for equality.
    pub table: bool,
    /// Which pack decides.
    pub mark: Mark,
}

const fn key(name: &'static str, rule: Rule, customer: bool, table: bool, mark: Mark) -> Key {
    Key {
        name,
        rule,
        customer,
        table,
        mark,
    }
}

/// Every key.
#[rustfmt::skip]
pub const KEYS: &[Key] = &[
    key("money.currencies", Rule::Fixed, false, false, Mark::Home),
    key("money.decimals", Rule::Fixed, false, false, Mark::Home),
    key("money.cashStep", Rule::Fixed, false, false, Mark::Outlet),
    key("money.replacement", Rule::Fixed, false, false, Mark::Home),
    key("levels.used", Rule::Fixed, false, false, Mark::Home),
    key("languages.scripts", Rule::Fixed, false, false, Mark::Customer),
    key("calendar.timeZone", Rule::Fixed, false, false, Mark::Customer),
    key("calendar.system", Rule::Fixed, false, false, Mark::Home),
    key("calendar.weekend", Rule::Fixed, false, false, Mark::Home),
    key("calendar.dayClose", Rule::Fixed, false, false, Mark::Home),
    key("networks.holidays", Rule::Fixed, false, false, Mark::Home),
    key("phone.countryCode", Rule::Fixed, false, false, Mark::Customer),
    key("phone.nationalLength", Rule::Fixed, false, false, Mark::Customer),
    key("phone.mobilePrefixes", Rule::Fixed, false, false, Mark::Customer),
    key("licences.types", Rule::Fixed, false, false, Mark::Home),
    key("agents.exclusive", Rule::Fixed, false, false, Mark::Outlet),
    key("agents.locationBound", Rule::Fixed, false, false, Mark::Outlet),
    key("agents.approvalForMove", Rule::Fixed, false, false, Mark::Outlet),
    key("networks.instant", Rule::Fixed, false, false, Mark::Home),
    key("networks.switch", Rule::Fixed, false, false, Mark::Home),
    key("networks.qrStandard", Rule::Fixed, false, false, Mark::Home),
    key("networks.identityLookup", Rule::Fixed, false, false, Mark::Home),
    key("networks.batchTimes", Rule::Fixed, false, false, Mark::Home),
    key("taxes.list", Rule::Fixed, false, false, Mark::Entry),
    key("taxes.documents", Rule::Fixed, false, false, Mark::Seller),
    key("complaints.deadlineUnit", Rule::Fixed, false, false, Mark::Customer),
    key("complaints.escalationBody", Rule::Fixed, false, false, Mark::Customer),
    key("debits.allowed", Rule::Fixed, false, false, Mark::Customer),
    key("debits.withoutConfirmation", Rule::Fixed, false, false, Mark::Customer),
    key("ussd.channelAllowed", Rule::Fixed, false, false, Mark::Home),
    key("ussd.optInRequired", Rule::Fixed, false, false, Mark::Home),
    key("authentication.pinRequired", Rule::Fixed, false, false, Mark::Customer),
    key("authentication.liveCheck", Rule::Fixed, false, false, Mark::Customer),
    key("sim.swapCheckRequired", Rule::Fixed, false, false, Mark::Home),
    key("devices.instantOptOut", Rule::Fixed, false, false, Mark::Home),
    key("loans.yearlyCostMethod", Rule::Fixed, false, false, Mark::Customer),
    key("loans.keyFactsRequired", Rule::Fixed, false, false, Mark::Customer),
    key("loans.licence", Rule::Fixed, false, false, Mark::Home),
    key("access.standard", Rule::Fixed, false, false, Mark::Customer),
    key("access.required", Rule::Fixed, false, false, Mark::Customer),
    key("recalls.holdDays", Rule::Fixed, false, false, Mark::Home),
    key("names.paymentScript", Rule::Fixed, false, false, Mark::Home),
    key("data.location", Rule::Fixed, false, false, Mark::Home),
    key("data.transferRule", Rule::Fixed, false, false, Mark::Home),
    key("data.law", Rule::Fixed, false, false, Mark::Home),
    key("data.authority", Rule::Fixed, false, false, Mark::Home),
    key("dormancy.transferTo", Rule::Fixed, false, false, Mark::Customer),
    key("dormancy.noticeRule", Rule::Fixed, false, false, Mark::Customer),
    key("registers.identity", Rule::Fixed, false, false, Mark::Customer),
    key("ages.minorProductsAllowed", Rule::Fixed, false, false, Mark::Customer),
    key("services.forbidden", Rule::MayAdd, false, false, Mark::Entry),
    key("languages.list", Rule::MayAdd, false, false, Mark::Customer),
    key("languages.default", Rule::MayAdd, false, false, Mark::Customer),
    key("languages.legalMinimum", Rule::MayAdd, false, false, Mark::Customer),
    key("holidays.list", Rule::MayAdd, false, false, Mark::Entry),
    key("holidays.movingConfirmedUntil", Rule::MayAdd, false, false, Mark::Home),
    key("levels.<n>.documents", Rule::MayAdd, false, false, Mark::Customer),
    key("levels.<n>.checks", Rule::MayAdd, false, false, Mark::Home),
    key("levels.<n>.bankData", Rule::Fixed, false, false, Mark::Home),
    key("agents.records", Rule::MayAdd, false, false, Mark::Outlet),
    key("agents.settlement", Rule::MayAdd, false, false, Mark::Outlet),
    key("agents.publication", Rule::MayAdd, false, false, Mark::Outlet),
    key("fees.freeServices", Rule::MayAdd, false, false, Mark::Home),
    key("fees.notAbove", Rule::MayAdd, false, false, Mark::Home),
    key("taxes.residenceReports", Rule::MayAdd, false, false, Mark::Home),
    key("disclosure.required", Rule::MayAdd, false, false, Mark::Customer),
    key("texts.required", Rule::MayAdd, false, false, Mark::Customer),
    key("authentication.factorsForbidden", Rule::MayAdd, false, false, Mark::Customer),
    key("incidents.steps", Rule::MayAdd, false, false, Mark::Home),
    key("reporting.calendar", Rule::MayAdd, false, false, Mark::Home),
    key("calendar.businessHoursCutoff", Rule::Max, false, false, Mark::Home),
    key("limits.level<n>.balanceMax", Rule::Max, true, false, Mark::Home),
    key("limits.level<n>.dayMax", Rule::Max, true, false, Mark::Home),
    key("limits.level<n>.monthMax", Rule::Max, true, false, Mark::Home),
    key("limits.level<n>.paymentMax", Rule::Max, true, false, Mark::Home),
    key("limits.level<n>.p2pDayMax", Rule::Max, true, false, Mark::Home),
    key("limits.level<n>.merchantDayMax", Rule::Max, true, false, Mark::Home),
    key("limits.cashInDayMax", Rule::Max, true, false, Mark::Outlet),
    key("limits.cashOutDayMax", Rule::Max, true, false, Mark::Outlet),
    key("limits.cashInWeekMax", Rule::Max, true, false, Mark::Outlet),
    key("limits.cashOutWeekMax", Rule::Max, true, false, Mark::Outlet),
    key("limits.billDayMax", Rule::Max, true, false, Mark::Home),
    key("limits.billWeekMax", Rule::Max, true, false, Mark::Home),
    key("limits.contactlessPaymentMax", Rule::Max, true, false, Mark::Home),
    key("limits.contactlessDayMax", Rule::Max, true, false, Mark::Home),
    key("limits.ussdDayMax", Rule::Max, true, false, Mark::Home),
    key("limits.windows", Rule::Max, true, true, Mark::Customer),
    key("agents.cashOutDayMax", Rule::Max, false, false, Mark::Outlet),
    key("agents.cashInDayMax", Rule::Max, false, false, Mark::Outlet),
    key("fees.max", Rule::Max, false, true, Mark::Home),
    key("complaints.ackHours", Rule::Max, false, false, Mark::Customer),
    key("complaints.deadlines", Rule::Max, false, true, Mark::Customer),
    key("complaints.refundDays", Rule::Max, false, false, Mark::Customer),
    key("complaints.reversalHours", Rule::Max, false, false, Mark::Customer),
    key("complaints.fraudNotifyMinutes", Rule::Max, false, false, Mark::Customer),
    key("liability.customerMax", Rule::Max, false, true, Mark::Customer),
    key("liability.creditDays", Rule::Max, false, false, Mark::Customer),
    key("authentication.secondFactorAbove", Rule::Max, false, false, Mark::Customer),
    key("devices.maxActive", Rule::Max, false, false, Mark::Home),
    key("devices.newDeviceMax", Rule::Max, false, false, Mark::Home),
    key("sim.phoneChangeMaxLifetime", Rule::Max, false, false, Mark::Home),
    key("loans.yearlyCostMax", Rule::Max, false, false, Mark::Customer),
    key("loans.contactHours", Rule::Max, false, true, Mark::Customer),
    key("loans.penaltyDailyMax", Rule::Max, false, false, Mark::Customer),
    key("loans.penaltyCapMax", Rule::Max, false, false, Mark::Customer),
    key("loans.feesMax", Rule::Max, false, false, Mark::Customer),
    key("incidents.dataBreachHours", Rule::Max, false, false, Mark::Home),
    key("incidents.supervisorHours", Rule::Max, false, false, Mark::Home),
    key("incidents.fraudReportHours", Rule::Max, false, false, Mark::Home),
    key("aml.strHours", Rule::Max, false, false, Mark::Home),
    key("aml.cashReportThresholdPerson", Rule::Max, false, false, Mark::Home),
    key("aml.cashReportThresholdBusiness", Rule::Max, false, false, Mark::Home),
    key("aml.cashReportDays", Rule::Max, false, false, Mark::Home),
    key("dormancy.inactiveMonths", Rule::Max, false, false, Mark::Customer),
    key("dormancy.dormantMonths", Rule::Max, false, false, Mark::Customer),
    key("dormancy.unclaimedYears", Rule::Max, false, false, Mark::Customer),
    key("agents.minAge", Rule::Min, false, false, Mark::Outlet),
    key("agents.moveNoticeDays", Rule::Min, false, false, Mark::Outlet),
    key("fees.increaseNoticeDays", Rule::Min, false, false, Mark::Customer),
    key("liability.reportDays", Rule::Min, false, false, Mark::Customer),
    key("liability.creditMax", Rule::Min, false, false, Mark::Customer),
    key("debits.refundDays", Rule::Min, false, false, Mark::Customer),
    key("debits.unauthorisedMonths", Rule::Min, false, false, Mark::Customer),
    key("debits.noticeDays", Rule::Min, false, false, Mark::Customer),
    key("devices.newDeviceHours", Rule::Min, false, false, Mark::Home),
    key("devices.limitRaiseDelayMinimum", Rule::Min, false, false, Mark::Home),
    key("sim.coolingHours", Rule::Min, false, false, Mark::Home),
    key("accounts.closureNotice", Rule::Min, false, false, Mark::Customer),
    key("loans.coolingOffDays", Rule::Min, false, false, Mark::Customer),
    key("loans.reviewDays", Rule::Min, false, false, Mark::Customer),
    key("loans.rateChangeNoticeDays", Rule::Min, false, false, Mark::Customer),
    key("products.coolingOffDays", Rule::Min, false, false, Mark::Customer),
    key("retention.transactions", Rule::Min, false, false, Mark::Home),
    key("retention.identity", Rule::Min, false, false, Mark::Home),
    key("retention.logs", Rule::Min, false, false, Mark::Home),
    key("retention.complaints", Rule::Min, false, false, Mark::Home),
    key("ages.customerMin", Rule::Min, false, false, Mark::Customer),
    key("notices.customerChangeDays", Rule::Min, false, false, Mark::Customer),
    key("levels.<n>.name", Rule::Free, false, false, Mark::Home),
    key("tricked.refund", Rule::Fixed, false, false, Mark::Customer),
    key("tricked.reportDays", Rule::Min, false, false, Mark::Customer),
    key("tricked.decideDays", Rule::Max, false, false, Mark::Customer),
    key("tricked.refundHours", Rule::Max, false, false, Mark::Customer),
    key("tricked.refundMax", Rule::Min, false, false, Mark::Customer),
    key("tricked.excessMax", Rule::Max, false, false, Mark::Customer),
    key("tricked.receiverShare", Rule::Fixed, false, false, Mark::Customer),
    key("tricked.refusalReasons", Rule::Fixed, false, false, Mark::Customer),
    key("networks.fraudRegister", Rule::Fixed, false, false, Mark::Home),
    key("transfers.partyData", Rule::MayAdd, false, false, Mark::Home),
    key("transfers.partyDataMissing", Rule::Fixed, false, false, Mark::Home),
    key("safeguarding.packHours", Rule::Max, false, false, Mark::Home),
    key("safeguarding.bankShareMax", Rule::Max, false, false, Mark::Home),
    key("safeguarding.insurerFile", Rule::Fixed, false, false, Mark::Home),
    key("fees.yearlyStatement", Rule::Fixed, false, false, Mark::Customer),
    key("aml.modelReviewMonths", Rule::Max, false, false, Mark::Home),
    key("aml.alertHours", Rule::Max, false, true, Mark::Home),
];

/// What is known of a key; nothing for an unknown one.
#[must_use]
pub fn known(name: &str) -> Option<&'static Key> {
    let level = |prefix: &str| {
        let rest = name.strip_prefix(prefix)?;
        let (digit, rest) = rest.split_at_checked(1)?;
        matches!(digit, "0" | "1" | "2" | "3").then(|| format!("{prefix}<n>{rest}"))
    };
    let general = level("limits.level")
        .or_else(|| level("levels."))
        .unwrap_or_else(|| name.to_owned());
    KEYS.iter().find(|k| k.name == general)
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The data sets and their fields, documented with type, meaning and class (RPT-004).

use crate::ReportClass;

/// The type of a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldType {
    /// An identifier or code.
    Code,
    /// A business date.
    Date,
    /// An amount in minor units with its currency.
    Amount,
}

/// One field of a data set.
#[derive(Debug)]
pub struct Field {
    /// The name that a definition uses.
    pub name: &'static str,
    /// The type.
    pub kind: FieldType,
    /// What it means.
    pub meaning: &'static str,
    /// The lowest class of a report that may carry it.
    pub class: ReportClass,
    /// Whether it is about one person.
    pub personal: bool,
}

/// One data set.
#[derive(Debug)]
pub struct DataSet {
    /// The code.
    pub code: &'static str,
    /// Whether it is filled from closed business days only (RPT-005).
    pub financial: bool,
    /// Whether a record is the state at the end of a day: a report takes the last day of its
    /// period and never adds days.
    pub stock: bool,
    /// The fields.
    pub fields: &'static [Field],
}

const fn field(name: &'static str, kind: FieldType, meaning: &'static str) -> Field {
    Field {
        name,
        kind,
        meaning,
        class: ReportClass::Confidential,
        personal: false,
    }
}

const fn open(mut field: Field) -> Field {
    field.class = ReportClass::Open;
    field
}

const fn category(meaning: &'static str) -> Field {
    field("category", FieldType::Code, meaning)
}

const DATE: Field = field(
    "business_date",
    FieldType::Date,
    "Business day of the record",
);
const AMOUNT: Field = field("amount", FieldType::Amount, "Amount per currency");
const PARTY: Field = Field {
    name: "party_id",
    kind: FieldType::Code,
    meaning: "Person whom the record is about",
    class: ReportClass::Confidential,
    personal: true,
};
const RESIDENCE: Field = Field {
    name: "residence",
    kind: FieldType::Code,
    meaning: "Places of the confirmed declarations of tax residence",
    class: ReportClass::Confidential,
    personal: true,
};

macro_rules! sets {
    ($($code:literal $filled:ident $holds:ident [$($field:expr),+];)+) => {
        /// Every data set that the module has.
        pub const DATA_SETS: &[DataSet] = &[$(DataSet {
            code: $code,
            financial: sets!(@ $filled),
            stock: sets!(@ $holds),
            fields: &[$($field),+],
        }),+];
    };
    (@ closed) => { true };
    (@ events) => { false };
    (@ stock) => { true };
    (@ flow) => { false };
}

sets! {
    "movements" events flow [DATE, category("Movement type"), AMOUNT, PARTY];
    "ledger_balances" closed stock [DATE, category("Account code of the chart"), AMOUNT];
    "ledger_movements" closed flow [DATE, category("Movement type"), AMOUNT];
    "fees" closed flow [DATE, category("Fee or tax type"), AMOUNT];
    "fx_positions" closed stock [DATE, category("Position or margin"), AMOUNT];
    "safeguarding" closed stock [DATE, category("Customer or safeguarded money"), AMOUNT];
    "transit" closed stock [DATE, category("Account and age"), AMOUNT];
    "differences" closed stock [DATE, category("Account or exception"), AMOUNT];
    "adjustments" closed flow [DATE, category("Reason of the adjustment"), AMOUNT];
    "settlements" closed flow [DATE, category("Batch or payout"), AMOUNT];
    "taxes_due" closed flow [DATE, category("Tax"), AMOUNT];
    "unclaimed" closed stock [DATE, category("Age"), AMOUNT];
    "loans" closed stock [DATE, category("Principal, arrears age or write-off"), AMOUNT];
    "savings" closed stock [DATE, category("Goal, deposit, group or interest"), AMOUNT];
    "tax_residence" closed stock
        [DATE, category("State of the declaration"), AMOUNT, PARTY, RESIDENCE];
    "wallets" events stock [DATE, category("Wallet level and state"), AMOUNT];
    "payments" events flow [DATE, category("Channel and route"), AMOUNT];
    "complaints" events flow [DATE, category("Age and outcome")];
    "fraud" events flow [DATE, category("Kind of fraud"), AMOUNT];
    "cases" events flow [DATE, category("Case")];
    "cash" events flow
        [DATE, category("Cash in or out of a person or a business"), AMOUNT, PARTY];
    "cash_transactions" closed stock
        [DATE, category("Cash in or out of a person or a business"), AMOUNT, PARTY];
    "customer_charges" closed flow
        [DATE, category("Fee, tax or interest, by service"), AMOUNT, PARTY];
    "tricked_refunds" events flow
        [DATE, category("Case, refund, share, refusal by reason or time"), AMOUNT];
    "risk_assessment" events flow
        [DATE, category("Movement, customer or alert by product, channel, area and rating"), AMOUNT];
    "rating_changes" events flow [DATE, category("Reason and trigger")];
    "alerts" events flow [DATE, category("Severity, age, handling time or check of a model")];
    "outlets" events stock [DATE, category("Area and status")];
    "agent_cash" events flow [DATE, category("Cash-in, cash-out or float"), AMOUNT];
    "commissions" events flow [DATE, category("Earned, paid or taken back"), AMOUNT];
    "agent_quality" events flow [DATE, category("Complaint, refusal or flag")];
    "merchant_payments" events flow [DATE, category("Payment, refund or shop"), AMOUNT];
    "merchant_balances" events stock [DATE, category("Unsettled or reserve"), AMOUNT];
    "disputes" events flow [DATE, category("Dispute or chargeback"), AMOUNT];
    "risk_decisions" events flow [DATE, category("Decision and rule")];
    "risk_items" events flow [DATE, category("Age and outcome")];
    "screening" events flow [DATE, category("True or false hit")];
    "customers" events flow
        [open(DATE), open(category("Registration, level, activity or closure"))];
    "queues" events flow [DATE, category("Kind, age and breach")];
    "system" events flow [open(DATE), open(category("Success, latency, connector or job"))];
    "staff_access" events flow [DATE, category("Search, view or export by role")];
    "campaigns" events flow [DATE, category("Sent, delivered, read or effect")];
    "product_use" events flow [open(DATE), open(category("Feature and channel"))];
    "points" events flow [DATE, category("Points or offers")];
}

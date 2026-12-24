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

const DATE: Field = field(
    "business_date",
    FieldType::Date,
    "Business day of the record",
);
const AMOUNT: Field = field("amount", FieldType::Amount, "Amount per currency");

/// Every data set that the module has.
pub const DATA_SETS: &[DataSet] = &[
    DataSet {
        code: "movements",
        financial: false,
        fields: &[
            DATE,
            field("category", FieldType::Code, "Movement type"),
            AMOUNT,
            Field {
                name: "party_id",
                kind: FieldType::Code,
                meaning: "Person who started the movement",
                class: ReportClass::Confidential,
                personal: true,
            },
        ],
    },
    DataSet {
        code: "ledger_balances",
        financial: true,
        fields: &[
            DATE,
            field("category", FieldType::Code, "Account code of the chart"),
            AMOUNT,
        ],
    },
];

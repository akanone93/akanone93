// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The public list of fees, made from the active schedule and nothing else.

use std::collections::BTreeSet;

use kit_ids::Instant;
use kit_money::{Currency, Money};

use crate::condition::Condition;
use crate::fees::{Charge, CheckedFees, FreeAllowance};
use crate::place::{Packs, TaxBase, TaxPayer, TaxValue};
use crate::{Code, PricingError};

/// The list with the version that it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeList {
    /// The schedule.
    pub code: Code,
    /// Its version.
    pub version: u32,
    /// The start of the version.
    pub effective_from: Instant,
    /// The languages in which every text has to exist.
    pub languages: BTreeSet<Code>,
    /// Every rule.
    pub entries: Vec<FeeListEntry>,
    /// Every tax that can be added, once for each place.
    pub taxes: Vec<FeeListTax>,
}

/// One rule as customers see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeListEntry {
    /// The key of its text.
    pub text_key: String,
    /// The currency of the values.
    pub currency: Currency,
    /// When it applies.
    pub when: Condition,
    /// Its charges.
    pub charges: Vec<Charge>,
    /// Free movements.
    pub free: Option<FreeAllowance>,
}

/// A tax of one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeListTax {
    /// The key of its text.
    pub text_key: String,
    /// The place whose pack holds it.
    pub place: Code,
    /// The movements for which it is due.
    pub when: Condition,
    /// What it is calculated from.
    pub base: TaxBase,
    /// How much it is.
    pub value: TaxValue,
    /// The amounts above which it is due.
    pub threshold: Vec<Money>,
    /// Who pays it.
    pub payer: TaxPayer,
}

/// Makes the list. Each rule, charge and tax stands in it, so that no fee can be taken that the
/// list does not show.
///
/// # Errors
/// `Request` if no language is given.
pub fn fee_list(
    fees: &CheckedFees,
    packs: &Packs,
    languages: BTreeSet<Code>,
) -> Result<FeeList, PricingError> {
    if languages.is_empty() {
        return Err(PricingError::Request {
            field: "languages.list",
        });
    }
    let schedule = fees.schedule();
    let entries = schedule.rules.iter().map(|rule| FeeListEntry {
        text_key: format!("fees.{}", rule.code),
        currency: rule.currency,
        when: rule.when.clone(),
        charges: rule.charges.clone(),
        free: rule.free,
    });
    let taxes = packs.named().flat_map(|(place, rules)| {
        rules.taxes.iter().map(|tax| FeeListTax {
            text_key: format!("taxes.{}", tax.code),
            place: place.clone(),
            when: tax.when.clone(),
            base: tax.base,
            value: tax.value.clone(),
            threshold: tax.threshold.clone(),
            payer: tax.payer,
        })
    });
    Ok(FeeList {
        code: schedule.code.clone(),
        version: schedule.version,
        effective_from: schedule.effective_from,
        languages,
        entries: entries.collect(),
        taxes: taxes.collect(),
    })
}

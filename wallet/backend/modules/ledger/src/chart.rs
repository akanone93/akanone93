// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The chart of accounts.

use std::collections::BTreeMap;

use kit_contract::Code;

use crate::{LedgerAccountClass, LedgerAccountPolicy, LedgerSide};

/// What the chart says about an account code. The name of a code is configuration of texts and
/// does not stand here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChartEntry {
    /// The class.
    pub class: LedgerAccountClass,
    /// The side on which a balance is positive.
    pub normal_side: LedgerSide,
    /// How far a balance may fall, unless the account is opened with another policy.
    pub policy: LedgerAccountPolicy,
}

/// The code stands in the chart already. A code never changes its meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the account code stands in the chart already")]
pub struct CodeTaken;

/// The active chart of accounts. Codes can be added and never removed or changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chart(BTreeMap<String, ChartEntry>);

use LedgerAccountClass::{Asset, Equity, Expense, Income, Liability};
use LedgerAccountPolicy::{NoOverdraft, Unbounded};
use LedgerSide::{Credit, Debit};

/// The default chart of `docs/modules/ledger.md` §15.
#[rustfmt::skip]
const STANDARD: &[(&str, LedgerAccountClass, LedgerSide, LedgerAccountPolicy)] = &[
    ("1000", Asset, Debit, Unbounded),
    ("1100", Asset, Debit, Unbounded),
    ("1110", Asset, Debit, Unbounded),
    ("1120", Asset, Debit, Unbounded),
    ("1200", Asset, Debit, Unbounded),
    ("1300", Asset, Debit, NoOverdraft),
    ("1310", Asset, Debit, NoOverdraft),
    ("1320", Asset, Debit, Unbounded),
    ("1330", Asset, Debit, Unbounded),
    ("1390", Asset, Credit, Unbounded),
    ("1400", Asset, Debit, Unbounded),
    ("1900", Asset, Debit, Unbounded),
    ("2000", Liability, Credit, NoOverdraft),
    ("2010", Liability, Credit, NoOverdraft),
    ("2020", Liability, Credit, NoOverdraft),
    ("2030", Liability, Credit, NoOverdraft),
    ("2050", Liability, Credit, NoOverdraft),
    ("2100", Liability, Credit, NoOverdraft),
    ("2110", Liability, Credit, NoOverdraft),
    ("2200", Liability, Credit, NoOverdraft),
    ("2210", Liability, Credit, NoOverdraft),
    ("2220", Liability, Credit, NoOverdraft),
    ("2300", Liability, Credit, NoOverdraft),
    ("2400", Liability, Credit, Unbounded),
    ("2410", Liability, Credit, Unbounded),
    ("2420", Liability, Credit, Unbounded),
    ("2500", Liability, Credit, Unbounded),
    ("2510", Liability, Credit, Unbounded),
    ("2600", Liability, Credit, NoOverdraft),
    ("2700", Liability, Credit, NoOverdraft),
    ("2710", Liability, Debit, Unbounded),
    ("2900", Liability, Credit, Unbounded),
    ("3000", Equity, Credit, Unbounded),
    ("4000", Income, Credit, Unbounded),
    ("4100", Income, Credit, Unbounded),
    ("4200", Income, Credit, Unbounded),
    ("5000", Expense, Debit, Unbounded),
    ("5100", Expense, Debit, Unbounded),
    ("5200", Expense, Debit, Unbounded),
    ("5300", Expense, Debit, Unbounded),
    ("5400", Expense, Debit, Unbounded),
    ("5500", Expense, Debit, Unbounded),
];

impl Chart {
    /// The default chart, whose codes the movement definitions use.
    #[must_use]
    pub fn standard() -> Self {
        let entry = |(code, class, normal_side, policy): &(&str, _, _, _)| {
            let entry = ChartEntry {
                class: *class,
                normal_side: *normal_side,
                policy: *policy,
            };
            ((*code).to_owned(), entry)
        };
        Self(STANDARD.iter().map(entry).collect())
    }

    /// The same chart with one more code.
    ///
    /// # Errors
    /// `CodeTaken` if the code exists, also with the same entry.
    pub fn with(mut self, code: &Code, entry: ChartEntry) -> Result<Self, CodeTaken> {
        if self.0.contains_key(code.as_str()) {
            return Err(CodeTaken);
        }
        self.0.insert(code.as_str().to_owned(), entry);
        Ok(self)
    }

    /// The entry of a code; nothing for a code that is not in the chart.
    #[must_use]
    pub fn get(&self, code: &Code) -> Option<ChartEntry> {
        let code = code.as_str();
        // One account for each tax under the account of taxes, named after the tax.
        let under_taxes = code.strip_prefix("2500.").filter(|name| !name.is_empty());
        let code = under_taxes.map_or(code, |_| "2500");
        self.0.get(code).copied()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests may stop")]

    use super::*;

    // Verifies: LED-002.
    #[test]
    fn the_default_chart_is_the_table_of_the_document() {
        let document = include_str!("../../../../docs/modules/ledger.md");
        let table = document
            .split_once("## 15. Default chart of accounts")
            .unwrap()
            .1;
        let cells = |line: &str| {
            let cells: Vec<String> = line
                .trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().trim_matches('`').to_owned())
                .collect();
            cells
        };
        let documented: Vec<Vec<String>> = table
            .lines()
            .filter(|line| line.starts_with("| `"))
            .map(cells)
            .collect();
        assert_eq!(documented.len(), STANDARD.len());
        for (row, (code, class, side, policy)) in documented.iter().zip(STANDARD) {
            let [found_code, _, found_class, found_side, found_policy] = row.as_slice() else {
                panic!("the table has another form");
            };
            assert_eq!(
                (found_code.as_str(), found_class.as_str()),
                (*code, class.code())
            );
            assert_eq!(
                (found_side.as_str(), found_policy.as_str()),
                (side.code(), policy.code()),
                "{code}"
            );
        }
    }

    // Verifies: LED-001, LED-002.
    #[test]
    fn a_code_is_added_once_and_never_changes_its_meaning() {
        let code = Code::parse("2099").unwrap();
        let entry = ChartEntry {
            class: Liability,
            normal_side: Credit,
            policy: NoOverdraft,
        };
        let chart = Chart::standard();
        assert_eq!(chart.get(&code), None);
        let chart = chart.with(&code, entry).unwrap();
        assert_eq!(chart.get(&code), Some(entry));
        assert_eq!(chart.clone().with(&code, entry), Err(CodeTaken));
        assert_eq!(
            chart.with(&Code::parse("1000").unwrap(), entry),
            Err(CodeTaken)
        );
    }
}

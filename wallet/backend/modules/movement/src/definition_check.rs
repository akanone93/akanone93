// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks of a definition (MOV-070, MOV-110): its form, its proof class, accounts of the
//! chart, balance for all amounts, and its worked example. What fails is not delivered.

use std::sync::LazyLock;

use kit_contract::Code;
use ledger::{Chart, LedgerSide};

use crate::MovementError;
use crate::definitions::{Amount, DEFINITIONS, Definition, Flow, Lines, Party, Posting};
use crate::examples::{EXAMPLES, Example, Line};

/// The names of the amounts that a journal is made of.
const NAMES: [&str; 11] = [
    "amount",
    "received",
    "fee",
    "tax",
    "margin",
    "discount",
    "commission",
    "tax.withheld",
    "principal",
    "interest",
    "penalty",
];

/// The accounts of customers; every other one belongs to the institution.
const OF_CUSTOMERS: [&str; 11] = [
    "2000", "2010", "2020", "2030", "2100", "2110", "2200", "2210", "2220", "2300", "2700",
];

/// The accounts between two currencies, or between points and money. A type without one moves
/// one currency only, and there what is received is the amount.
const POSITIONS: [&str; 2] = ["1400", "2710"];

/// The definitions that pass every check. A type that fails does not exist for the engine.
static DELIVERED: LazyLock<Vec<Definition>> = LazyLock::new(|| {
    let sound = |one: &&Definition| check(one, EXAMPLES).is_ok();
    DEFINITIONS.iter().filter(sound).copied().collect()
});

/// What the engine may start and carry out.
pub(crate) fn delivered() -> &'static [Definition] {
    &DELIVERED
}

/// Checks a delivered definition with its delivered example.
///
/// # Errors
/// `DefinitionInvalid` with the names of the amounts for which it does not balance, or with
/// none where another check failed.
pub fn load(definition: &Definition) -> Result<(), MovementError> {
    check(definition, EXAMPLES)
}

fn invalid(amounts: Vec<Code>) -> MovementError {
    MovementError::DefinitionInvalid { amounts }
}

/// How often each name is in an amount.
const fn terms(amount: Amount) -> &'static [(&'static str, i64)] {
    match amount {
        Amount::Amount => &[("amount", 1)],
        Amount::Received => &[("received", 1)],
        Amount::Total => &[("amount", 1), ("fee", 1), ("tax", 1)],
        Amount::Fee => &[("fee", 1)],
        Amount::Tax => &[("tax", 1)],
        Amount::Margin => &[("margin", 1)],
        Amount::AmountLessMargin => &[("amount", 1), ("margin", -1)],
        Amount::Discount => &[("discount", 1)],
        Amount::AmountLessDiscount => &[("amount", 1), ("discount", -1)],
        Amount::Sum(terms) => terms,
    }
}

/// The type that takes only a charge: its total is the fee and the tax, without an amount.
const CHARGE: &str = "fee";

/// Debits less credits of one name in a journal. Zero for every name means that the journal
/// balances for all amounts.
fn net(kind: &str, journal: &[Posting], name: &str) -> i64 {
    if kind == CHARGE && name == "amount" {
        return 0;
    }
    let one_currency = !journal.iter().any(|line| POSITIONS.contains(&line.account));
    let mut sum = 0_i64;
    for line in journal {
        for (of, times) in terms(line.amount) {
            let of = if one_currency && *of == "received" {
                "amount"
            } else {
                of
            };
            if of == name {
                sum = match line.side {
                    LedgerSide::Debit => sum.saturating_add(*times),
                    LedgerSide::Credit => sum.saturating_sub(*times),
                };
            }
        }
    }
    sum
}

/// Form, proof class and exit.
fn formed(one: &Definition) -> bool {
    let name = one.name.bytes();
    let named = (1..=40).contains(&one.name.len())
        && name
            .into_iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    let two = matches!(one.flow, Flow::TwoStep);
    named
        && one.version > 0
        && !one.proof.is_empty()
        && (one.lines == Lines::Own) != one.postings.is_empty()
        && (one.lines == Lines::Items) == matches!(one.flow, Flow::Container)
        && (two || one.reserve.is_empty())
        && (!matches!(one.flow, Flow::Outbound) || one.exit.is_some())
}

/// Whether each line stands on an account of the chart that fits its owner.
fn placed(journal: &[Posting], chart: &Chart) -> bool {
    journal.iter().all(|line| {
        let known = Code::parse(line.account).is_ok_and(|code| chart.get(&code).is_some());
        known && OF_CUSTOMERS.contains(&line.account) == (line.party != Party::Institution)
    })
}

/// The lines that a journal has with the amounts of an example; nothing if one overflows.
fn worked(journal: &[Posting], example: &Example) -> Option<Vec<Line>> {
    let given = |name: &str| {
        let mut all = example.amounts.iter();
        all.find(|(of, _)| *of == name)
            .map_or(0, |(_, units)| *units)
    };
    let mut lines = Vec::new();
    for line in journal {
        let mut units = 0_i64;
        for (name, times) in terms(line.amount) {
            units = units.checked_add(given(name).checked_mul(*times)?)?;
        }
        lines.push((line.account, line.side, units));
    }
    Some(lines)
}

/// Whether lines that no definition states balance on accounts of the chart. A container has
/// none of its own.
fn entered(journal: &[Line], from: Lines) -> bool {
    let chart = Chart::standard();
    let mut open = 0_i64;
    let sound = journal.iter().all(|(account, side, units)| {
        open = match side {
            LedgerSide::Debit => open.saturating_add(*units),
            LedgerSide::Credit => open.saturating_sub(*units),
        };
        *units > 0 && Code::parse(account).is_ok_and(|code| chart.get(&code).is_some())
    });
    sound && open == 0 && journal.is_empty() == (from == Lines::Items)
}

/// Whether the example gives every amount that the definition uses, and exactly its journals.
fn exemplified(one: &Definition, examples: &[Example]) -> bool {
    let own = |example: &&Example| {
        example.of == one.name && example.way == one.way && example.version == one.version
    };
    let Some(example) = examples.iter().find(own) else {
        return false;
    };
    if one.lines != Lines::Own {
        return entered(example.journal, one.lines);
    }
    let used = one.postings.iter().chain(one.reserve);
    let mut names = used.flat_map(|line| terms(line.amount));
    let lacks = |name: &str| one.name == CHARGE && name == "amount";
    names.all(|(name, _)| lacks(name) || example.amounts.iter().any(|(of, n)| of == name && *n > 0))
        && worked(one.postings, example).as_deref() == Some(example.journal)
        && worked(one.reserve, example).as_deref() == Some(example.reserve)
}

pub(crate) fn check(one: &Definition, examples: &[Example]) -> Result<(), MovementError> {
    let chart = Chart::standard();
    let sound = formed(one) && placed(one.postings, &chart) && placed(one.reserve, &chart);
    let uneven: Vec<Code> = NAMES
        .iter()
        .filter(|name| {
            net(one.name, one.postings, name) != 0 || net(one.name, one.reserve, name) != 0
        })
        .filter_map(|name| Code::parse(name).ok())
        .collect();
    if !uneven.is_empty() || !sound || !exemplified(one, examples) {
        return Err(invalid(uneven));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::{DEFINITIONS, Definition, EXAMPLES, Example, check, delivered, load};
    use crate::MovementError;
    use crate::definitions::{Amount, Flow, Party, Posting, definition};

    fn uneven(one: &Definition) -> Vec<String> {
        match check(one, EXAMPLES) {
            Err(MovementError::DefinitionInvalid { amounts }) => {
                amounts.iter().map(ToString::to_string).collect()
            }
            other => vec![format!("{other:?}")],
        }
    }

    /// `p2p_transfer` with other lines.
    fn transfer(change: impl Fn(&mut Vec<Posting>)) -> Definition {
        let mut postings = definition("p2p_transfer").unwrap().postings.to_vec();
        change(&mut postings);
        Definition {
            postings: postings.leak(),
            ..*definition("p2p_transfer").unwrap()
        }
    }

    // Verifies: MOV-070.
    #[test]
    fn every_delivered_definition_passes_with_its_example() {
        for one in DEFINITIONS {
            assert_eq!(load(one), Ok(()), "{}", one.name);
        }
        assert_eq!(delivered().len(), DEFINITIONS.len());
        assert_eq!(EXAMPLES.len(), DEFINITIONS.len());
    }

    // Verifies: MOV-070.
    // Example: MOV-070/a.
    #[test]
    fn a_missing_tax_line_is_named() {
        let broken = transfer(|lines| lines.retain(|line| line.amount != Amount::Tax));
        assert_eq!(uneven(&broken), ["tax"]);
        let broken = transfer(|lines| lines.retain(|line| line.party != Party::Destination));
        assert_eq!(uneven(&broken), ["amount"]);
        let broken = transfer(|lines| lines.truncate(1));
        assert_eq!(uneven(&broken), ["amount", "fee", "tax"]);
    }

    // Verifies: MOV-070.
    #[test]
    fn two_currencies_balance_each_for_itself() {
        let mut lines = definition("fx_conversion").unwrap().postings.to_vec();
        lines.retain(|line| line.amount != Amount::Received || line.party == Party::Destination);
        let broken = Definition {
            postings: lines.leak(),
            ..*definition("fx_conversion").unwrap()
        };
        assert_eq!(uneven(&broken), ["received"]);
    }

    // Verifies: MOV-070.
    #[test]
    fn a_wrong_account_form_or_example_is_refused_without_an_amount() {
        let account =
            |account: &'static str| transfer(|lines| lines.last_mut().unwrap().account = account);
        // Not in the chart, and an account of customers for a tax.
        for broken in [account("9999"), account("2000")] {
            assert_eq!(uneven(&broken), Vec::<String>::new());
        }
        let good = definition("p2p_transfer").unwrap();
        for broken in [
            Definition {
                name: "P2P",
                ..*good
            },
            Definition { name: "", ..*good },
            Definition {
                version: 0,
                ..*good
            },
            Definition {
                version: 2,
                ..*good
            },
            Definition {
                flow: Flow::Outbound,
                exit: None,
                ..*good
            },
            Definition {
                reserve: good.postings,
                ..*good
            },
        ] {
            assert_eq!(uneven(&broken), Vec::<String>::new(), "{broken:?}");
        }
        let own = EXAMPLES.iter().find(|one| one.of == good.name).unwrap();
        let (first, rest) = own.journal.split_first().unwrap();
        let other: Vec<_> = [(first.0, first.1, first.2 + 1)]
            .into_iter()
            .chain(rest.iter().copied())
            .collect();
        for example in [
            Example {
                journal: other.leak(),
                ..*own
            },
            Example {
                journal: rest,
                ..*own
            },
            Example {
                amounts: &[("amount", 100_000)],
                ..*own
            },
        ] {
            assert!(check(good, &[example]).is_err());
        }
        assert!(check(good, &[]).is_err(), "no example");
    }

    // Verifies: MOV-110.
    #[test]
    fn a_definition_without_a_proof_class_is_refused_and_no_other_class_is_permitted() {
        use crate::MovementProofClass::{Company, Inbound, Mandate, Person, Rule};
        let good = definition("p2p_transfer").unwrap();
        let broken = Definition {
            proof: &[],
            ..*good
        };
        assert_eq!(uneven(&broken), Vec::<String>::new());
        for class in [Person, Company, Mandate] {
            assert!(good.permits(class));
        }
        for class in [Inbound, Rule] {
            assert!(!good.permits(class));
        }
        assert!(!definition("remit_out").unwrap().permits(Mandate));
        assert!(!definition("network_debit").unwrap().permits(Person));
    }
}

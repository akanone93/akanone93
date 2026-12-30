// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The taxes of a movement by name. Each has an account of its own under `2500`, so whatever
//! books only a part of the tax says how much of each one that is.

use std::collections::BTreeMap;

use kit_money::Money;
use ledger::LedgerSide;
use wallets::provider::{ProviderAccount, ProviderLine, ProviderPlace};

use crate::engine::Fault;
use crate::journal::invalid;
use crate::quote::code;

/// What is due of each tax, by its name.
pub(crate) type Taxes = BTreeMap<String, i64>;

/// Stands before the name of a tax in the stored codes of the charges.
pub(crate) const TAX_MARK: &str = "tax:";

/// The stored charges that are taxes, added up for each name.
pub(crate) fn taxes(codes: &[String], amounts: &[i64]) -> Result<Taxes, Fault> {
    let mut found = Taxes::new();
    for (code, units) in codes.iter().zip(amounts) {
        if let Some(name) = code.strip_prefix(TAX_MARK) {
            let sum: &mut i64 = found.entry(name.to_owned()).or_default();
            *sum = sum.checked_add(*units).ok_or_else(damaged)?;
        }
    }
    Ok(found)
}

/// The part of each tax that lies between `from` and `through` units of all of them together.
/// Parts that follow each other give exactly the whole of each tax, never more of one.
pub(crate) fn cut(taxes: &Taxes, from: i64, through: i64) -> Result<Taxes, Fault> {
    let (before, after) = (shares(taxes, from)?, shares(taxes, through)?);
    let mut part = Taxes::new();
    for ((name, first), last) in before.into_iter().zip(after.into_values()) {
        let units = last.checked_sub(first).filter(|units| *units >= 0);
        part.insert(name, units.ok_or_else(damaged)?);
    }
    Ok(part)
}

/// The shares of the first `units`: in proportion rounded down, then one unit after the other
/// to the tax that is furthest behind. With more units no share ever shrinks.
fn shares(taxes: &Taxes, units: i64) -> Result<Taxes, Fault> {
    let all: i128 = taxes.values().map(|due| i128::from(*due)).sum();
    if taxes.values().any(|due| *due < 0) || units < 0 || i128::from(units) > all {
        return Err(damaged());
    }
    let mut shares = Taxes::new();
    let mut rest = units;
    for (name, due) in taxes {
        let share = i128::from(*due).checked_mul(i128::from(units));
        let share = share.and_then(|share| share.checked_div(all.max(1)));
        let share = share.and_then(|share| i64::try_from(share).ok());
        let share = share.ok_or_else(damaged)?;
        rest = rest.checked_sub(share).ok_or_else(damaged)?;
        shares.insert(name.clone(), share);
    }
    for _ in 0..rest {
        let mut behind: Option<(&String, i128, i128)> = None;
        for (name, due) in taxes {
            let next = i128::from(*shares.get(name).ok_or_else(damaged)?).saturating_add(1);
            let due = i128::from(*due);
            // `due / next` against the best one so far, without a division.
            if behind.is_none_or(|(_, d, n)| due.saturating_mul(n) > d.saturating_mul(next)) {
                behind = Some((name, due, next));
            }
        }
        let (name, ..) = behind.ok_or_else(damaged)?;
        let share = shares.get_mut(name).ok_or_else(damaged)?;
        *share = share.checked_add(1).ok_or_else(damaged)?;
    }
    Ok(shares)
}

/// One line for each tax. Together they are `tax`, or nothing is booked.
pub(crate) fn tax_lines(
    taxes: &Taxes,
    tax: Money,
    side: LedgerSide,
) -> Result<Vec<ProviderLine>, Fault> {
    let mut rest = tax;
    let mut lines = Vec::new();
    for (name, units) in taxes {
        let amount = Money::new(tax.currency(), *units);
        rest = rest.checked_sub(amount)?;
        if *units == 0 {
            continue;
        }
        let account = ProviderAccount {
            account_code: code(&format!("2500.{name}"))?,
            owner_ref: None,
        };
        lines.push(ProviderLine {
            place: ProviderPlace::Account(account),
            side,
            amount,
        });
    }
    if rest.minor_units() != 0 {
        return Err(invalid());
    }
    Ok(lines)
}

fn damaged() -> Fault {
    Fault::Damaged("tax")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]

    use super::{Taxes, cut, shares, tax_lines, taxes};
    use kit_money::{Currency, Money};
    use ledger::LedgerSide;

    fn of(units: &[i64]) -> Taxes {
        let named = units.iter().enumerate();
        named.map(|(at, due)| (format!("t{at}"), *due)).collect()
    }

    // Verifies: MOV-044.
    #[test]
    fn parts_of_several_taxes_give_each_tax_whole_and_never_more() {
        for due in [
            &[1, 1][..],
            &[6, 6, 2],
            &[1, 0, 7, 3],
            &[15],
            &[100, 1, 1, 1],
        ] {
            let whole = of(due);
            let all: i64 = due.iter().sum();
            let mut last = shares(&whole, 0).unwrap();
            for units in 1..=all {
                let now = shares(&whole, units).unwrap();
                assert_eq!(now.values().sum::<i64>(), units, "{due:?}");
                let step = now.iter().zip(last.values());
                assert!(step.clone().all(|((_, now), last)| now >= last), "{due:?}");
                assert!(
                    now.iter()
                        .all(|(name, share)| Some(share) <= whole.get(name).as_ref().copied())
                );
                last = now;
            }
            assert_eq!(last, whole);
            let middle = all / 2;
            let (first, second) = (cut(&whole, 0, middle), cut(&whole, middle, all));
            for (name, units) in &whole {
                let parts = first.as_ref().unwrap()[name] + second.as_ref().unwrap()[name];
                assert_eq!(parts, *units, "{name}");
            }
        }
    }

    // Verifies: MOV-044.
    #[test]
    fn more_than_the_tax_or_another_sum_is_refused() {
        let whole = of(&[2, 3]);
        for (from, through) in [(0, 6), (-1, 2), (4, 3)] {
            assert!(cut(&whole, from, through).is_err(), "{from} {through}");
        }
        assert!(shares(&of(&[-1, 3]), 1).is_err());
        assert!(cut(&Taxes::new(), 0, 1).is_err());
        assert!(cut(&Taxes::new(), 0, 0).unwrap().is_empty());
        let money = |units| Money::new(Currency::parse("ETB").unwrap(), units);
        assert!(tax_lines(&whole, money(4), LedgerSide::Credit).is_err());
        assert_eq!(
            tax_lines(&whole, money(5), LedgerSide::Credit)
                .unwrap()
                .len(),
            2
        );
        assert!(taxes(&["tax:a".into(), "tax:a".into()], &[i64::MAX, 1]).is_err());
    }
}

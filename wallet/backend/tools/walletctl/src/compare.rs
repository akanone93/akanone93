// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `cell compare`: what the statements of the banks show, line by line beside the payments in the
//! books of any copy of a database, with a signed result (recovery §6). After a restore it finds
//! money that left and that the books no longer know. It changes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use kit_db::Context;
use kit_formats::{Entry, Side, Statement, camt053, mt940};
use kit_ids::{Clock as _, SystemClock};
use serde_json::{Value, json};
use settlement::{Crossed, CrossedState};

use crate::Fault;
use crate::create::{opened, working};
use crate::plan::{Outside, Plan};
use crate::prove::{Signer, present};

const LONGEST: Duration = Duration::from_hours(1);
/// The largest file of a bank.
const LARGEST: u64 = 64 << 20;
/// What the signature of this kind of result begins with.
const WORDS: &str = "wallet-cell-compare-v1";

/// A finished comparison.
#[derive(Clone, Debug)]
pub struct Compared {
    /// Whether every line and every payment has its other side.
    pub agrees: bool,
    /// The result with its signature, one line of JSON.
    pub signed: String,
}

/// One difference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// What is different.
    pub kind: &'static str,
    /// The name of the outside system.
    pub source: String,
    /// Statement and place of the line in it, from 1.
    pub line: Option<(String, usize)>,
    /// The movements that it is about.
    pub movements: Vec<String>,
    /// What the statement shows, below zero for money that left.
    pub shown: Option<i64>,
    /// What the books expect, below zero for money that left.
    pub expected: Option<i64>,
    /// The currency of both.
    pub currency: String,
}

/// Compares the statements of one outside system, in any order, with its payments. A line has its
/// other side only through a name that we or the bank gave; equal amounts alone prove nothing and
/// are left to people.
#[must_use]
pub fn judge(source: &str, statements: &[Statement], books: &[Crossed]) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut by_name: BTreeMap<(&str, bool), Vec<usize>> = BTreeMap::new();
    for (at, payment) in books.iter().enumerate() {
        let names: BTreeSet<&str> = payment.names.iter().map(String::as_str).collect();
        for name in names {
            by_name.entry((name, payment.left)).or_default().push(at);
        }
    }
    let mut seen = BTreeSet::new();
    for statement in statements {
        for (place, entry) in (1_usize..).zip(&statement.entries) {
            let line = Some((statement.id.clone(), place));
            let left = entry.side == Side::Debit;
            let sides = named(entry, left, &by_name);
            let parts: Vec<&Crossed> = sides.iter().filter_map(|at| books.get(*at)).collect();
            let shown = signed(left, Some(entry.amount.minor_units()));
            let currency = entry.amount.currency();
            let one = parts.iter().all(|part| part.amount.currency() == currency);
            let sum = parts.iter().try_fold(0_i64, |sum, part| {
                sum.checked_add(part.amount.minor_units())
            });
            let expected = signed(left, sum.filter(|_| one && !parts.is_empty()));
            // Every part counts as seen, also when one of them was there before.
            let fresh = sides.iter().filter(|at| seen.insert(**at)).count();
            let again = fresh < sides.len();
            let kind = if parts.is_empty() {
                Some(match (entry.reversal, left) {
                    (true, _) => "taken_back",
                    (false, true) => "left_without_movement",
                    (false, false) => "came_without_movement",
                })
            } else if again {
                Some("shown_twice")
            } else if expected != shown || entry.reversal {
                Some("amount_differs")
            } else if parts.iter().any(|part| part.state == CrossedState::Failed) {
                Some("contradicts_final")
            } else if parts.iter().any(|part| part.state == CrossedState::Unknown) {
                Some("outcome_unknown")
            } else {
                None
            };
            if let Some(kind) = kind {
                found.push(Finding {
                    kind,
                    source: source.to_owned(),
                    line,
                    movements: parts.iter().map(|part| part.movement_id.clone()).collect(),
                    shown,
                    expected,
                    currency: currency.code().to_owned(),
                });
            }
        }
    }
    for (at, payment) in books.iter().enumerate() {
        let missing = payment.covered && !seen.contains(&at);
        if missing && payment.state != CrossedState::Failed {
            found.push(Finding {
                kind: "missing_outside",
                source: source.to_owned(),
                line: None,
                movements: vec![payment.movement_id.clone()],
                shown: None,
                expected: signed(payment.left, Some(payment.amount.minor_units())),
                currency: payment.amount.currency().code().to_owned(),
            });
        }
    }
    found
}

fn signed(left: bool, units: Option<i64>) -> Option<i64> {
    if left { units?.checked_neg() } else { units }
}

/// The payments that a line names, each once: by a reference that we gave, else by the one of the
/// bank.
fn named(
    entry: &Entry,
    left: bool,
    by_name: &BTreeMap<(&str, bool), Vec<usize>>,
) -> BTreeSet<usize> {
    let all = |names: &mut dyn Iterator<Item = &String>| {
        let found = names.filter_map(|name| by_name.get(&(name.as_str(), left)));
        found.flatten().copied().collect::<BTreeSet<usize>>()
    };
    let ours = all(&mut entry.references.iter());
    if ours.is_empty() {
        all(&mut entry.external.iter())
    } else {
        ours
    }
}

/// Statements of one account whose balances do not follow each other: one is missing, or one is
/// there twice with another content.
fn gaps(source: &str, statements: &[Statement]) -> Vec<Finding> {
    let pairs = statements.iter().zip(statements.iter().skip(1));
    pairs
        .filter(|(before, after)| before.closing != after.opening)
        .map(|(before, after)| Finding {
            kind: "balance_break",
            source: source.to_owned(),
            line: Some((after.id.clone(), 0)),
            movements: Vec::new(),
            shown: Some(after.opening.minor_units()),
            expected: Some(before.closing.minor_units()),
            currency: after.opening.currency().code().to_owned(),
        })
        .collect()
}

/// The accounts at the banks by their names in `settlement`: lines of account and name.
fn accounts(file: &Path) -> Option<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(file).ok()?;
    let mut all = BTreeMap::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let (account, source) = line.rsplit_once(' ')?;
        if all
            .insert(account.trim().to_owned(), source.to_owned())
            .is_some()
        {
            return None;
        }
    }
    (!all.is_empty()).then_some(all)
}

/// Every statement of the folder by account, in the order of their numbers, each once. Every
/// account of the list must be there and no other: silence of a bank is never agreement.
fn statements(
    outside: &Outside,
    accounts: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, Vec<Statement>>, Fault> {
    let wrong = Fault::Statements;
    let mut all: BTreeMap<String, Vec<Statement>> = BTreeMap::new();
    let folder = std::fs::read_dir(&outside.folder);
    for entry in folder.map_err(|_| wrong("the folder cannot be read"))? {
        let path = entry
            .map_err(|_| wrong("the folder cannot be read"))?
            .path();
        let size = std::fs::metadata(&path).map_or(u64::MAX, |file| file.len());
        if size > LARGEST {
            return Err(wrong("a file is too large"));
        }
        let bytes = std::fs::read(&path).map_err(|_| wrong("a file cannot be read"))?;
        let read = camt053(&bytes).or_else(|_| mt940(&bytes));
        for statement in read.map_err(|_| wrong("a file is no statement whose sums are right"))? {
            if !accounts.contains_key(&statement.account) {
                return Err(wrong(
                    "a statement is of an account that is not in the list",
                ));
            }
            let of_account = all.entry(statement.account.clone()).or_default();
            if !of_account.contains(&statement) {
                of_account.push(statement);
            }
        }
    }
    if all.len() != accounts.len() {
        return Err(wrong("an account of the list has no statement"));
    }
    for statements in all.values_mut() {
        if statements.len() > 1 && statements.iter().any(|one| one.number.is_none()) {
            return Err(wrong("statements without numbers have no order"));
        }
        statements.sort_by_key(|one| one.number);
        let mut pairs = statements.iter().zip(statements.iter().skip(1));
        if pairs.any(|(one, next)| one.number == next.number) {
            return Err(wrong("two different statements have one number"));
        }
    }
    Ok(all)
}

fn told(finding: &Finding) -> Value {
    present(json!({
        "kind": finding.kind,
        "source": finding.source,
        "statement": finding.line.as_ref().map(|(id, _)| id.clone()),
        "line": finding.line.as_ref().map(|(_, place)| place.to_string()),
        "movementIds": finding.movements,
        "shown": finding.shown.map(|units| units.to_string()),
        "expected": finding.expected.map(|units| units.to_string()),
        "currency": finding.currency,
    }))
}

/// Compares the statements with the books of the plan.
///
/// # Errors
/// A key that is missing, a statement that cannot be read, a database that does not answer.
/// Differences are no error here.
pub async fn compare((plan, outside): &(Plan, Outside)) -> Result<Compared, Fault> {
    let signer = Signer::read(&plan.keys.join("prove"));
    let signer = signer.ok_or(Fault::Keys("the key of the proof"))?;
    let accounts = accounts(&outside.accounts);
    let accounts = accounts.ok_or(Fault::Statements("the list of accounts is refused"))?;
    let mut by_source: BTreeMap<&str, Vec<Statement>> = BTreeMap::new();
    let (mut found, mut lines, mut payments) = (Vec::new(), 0_usize, 0_usize);
    for (account, statements) in statements(outside, &accounts)? {
        let Some(source) = accounts.get(&account) else {
            continue;
        };
        found.extend(gaps(source, &statements));
        by_source.entry(source).or_default().extend(statements);
    }
    let database = opened(plan, "engine", LONGEST)?;
    let mut context: Context = working(&database, LONGEST)?;
    for (source, statements) in &by_source {
        let books = settlement::crossed(&mut context, source, outside.from, outside.until).await;
        let books = books.ok_or(Fault::Statements("the books did not answer"))?;
        lines = lines.saturating_add(statements.iter().map(|one| one.entries.len()).sum());
        payments = payments.saturating_add(books.len());
        found.extend(judge(source, statements, &books));
    }
    let result = json!({
        "cellId": plan.cell,
        "database": plan.database,
        "from": outside.from.to_string(),
        "until": outside.until.to_string(),
        "sources": by_source.keys().collect::<Vec<_>>(),
        "lines": lines.to_string(),
        "payments": payments.to_string(),
        "result": if found.is_empty() { "agrees" } else { "differs" },
        "differences": found.iter().map(told).collect::<Vec<_>>(),
        "finishedAt": SystemClock.now().to_string(),
    });
    Ok(Compared {
        agrees: found.is_empty(),
        signed: signer.line(WORDS, &result),
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use kit_money::{Currency, Money};

    use super::*;

    fn money(units: i64) -> Money {
        Money::new(Currency::parse("ETB").unwrap(), units)
    }

    fn entry(side: Side, units: i64, references: &[&str], external: Option<&str>) -> Entry {
        Entry {
            side,
            amount: money(units),
            reversal: false,
            booked_on: "2027-01-01".to_owned(),
            value_date: "2027-01-01".to_owned(),
            references: references.iter().map(|&name| name.to_owned()).collect(),
            external: external.map(str::to_owned),
            code: None,
        }
    }

    fn payment(id: &str, left: bool, units: i64, names: &[&str]) -> Crossed {
        Crossed {
            movement_id: id.to_owned(),
            left,
            amount: money(units),
            names: names.iter().map(|&name| name.to_owned()).collect(),
            state: CrossedState::Completed,
            covered: true,
        }
    }

    fn day(entries: Vec<Entry>) -> Statement {
        Statement {
            id: "S1".to_owned(),
            number: Some(1),
            account: "XT001".to_owned(),
            opening: money(0),
            closing: money(0),
            entries,
        }
    }

    fn kinds(entries: Vec<Entry>, books: &[Crossed]) -> Vec<&'static str> {
        let found = judge("bank", &[day(entries)], books);
        found.iter().map(|finding| finding.kind).collect()
    }

    // Verifies: RCV-013.
    #[test]
    fn a_line_and_a_payment_agree_only_by_name_side_and_amount() {
        let out = || payment("m1", true, 500, &["K1", "B7"]);
        let line = |units, name| entry(Side::Debit, units, &[name], None);
        assert_eq!(kinds(vec![line(500, "K1")], &[out()]), [""; 0]);
        let by_bank = entry(Side::Debit, 500, &["NOTPROVIDED"], Some("B7"));
        assert_eq!(kinds(vec![by_bank], &[out()]), [""; 0]);
        assert_eq!(kinds(vec![line(501, "K1")], &[out()]), ["amount_differs"]);
        // The same amount under another name is another payment, and ours is missing.
        let both = ["left_without_movement", "missing_outside"];
        assert_eq!(kinds(vec![line(500, "K2")], &[out()]), both);
        let came = entry(Side::Credit, 500, &["K1"], None);
        let both = ["came_without_movement", "missing_outside"];
        assert_eq!(kinds(vec![came], &[out()]), both);
        let twice = vec![line(500, "K1"), line(500, "K1")];
        assert_eq!(kinds(twice, &[out()]), ["shown_twice"]);
        let mut back = line(500, "K9");
        back.reversal = true;
        assert_eq!(kinds(vec![back], &[]), ["taken_back"]);
    }

    #[test]
    fn a_sum_agrees_with_all_its_parts_together() {
        let parts = [
            payment("m1", true, 300, &["K1", "F1"]),
            payment("m2", true, 200, &["K2", "F1"]),
        ];
        let sum = |units| entry(Side::Debit, units, &["F1"], None);
        assert_eq!(kinds(vec![sum(500)], &parts), [""; 0]);
        assert_eq!(kinds(vec![sum(300)], &parts), ["amount_differs"]);
        let named = entry(Side::Debit, 500, &["K1", "K2"], None);
        assert_eq!(kinds(vec![named], &parts), [""; 0]);
        // A part that was already shown alone does not count a second time in the sum.
        let alone = entry(Side::Debit, 300, &["K1"], None);
        assert_eq!(kinds(vec![alone, sum(500)], &parts), ["shown_twice"]);
    }

    #[test]
    fn a_line_shows_what_became_of_a_payment_and_silence_counts_only_when_it_is_covered() {
        let of = |state, covered| Crossed {
            state,
            covered,
            ..payment("m1", true, 500, &["K1"])
        };
        let line = || vec![entry(Side::Debit, 500, &["K1"], None)];
        let failed = of(CrossedState::Failed, true);
        assert_eq!(
            kinds(line(), std::slice::from_ref(&failed)),
            ["contradicts_final"]
        );
        assert_eq!(kinds(Vec::new(), &[failed]), [""; 0]);
        let unknown = of(CrossedState::Unknown, true);
        assert_eq!(
            kinds(line(), std::slice::from_ref(&unknown)),
            ["outcome_unknown"]
        );
        assert_eq!(kinds(Vec::new(), &[unknown]), ["missing_outside"]);
        let later = of(CrossedState::Completed, false);
        assert_eq!(kinds(Vec::new(), &[later]), [""; 0]);
    }

    #[test]
    fn a_missing_statement_shows_in_the_balances() {
        let (mut one, mut two) = (day(Vec::new()), day(Vec::new()));
        one.closing = money(700);
        two.opening = money(700);
        assert_eq!(gaps("bank", &[one.clone(), two.clone()]), []);
        two.opening = money(600);
        let found = gaps("bank", &[one, two]);
        let found = found.first().unwrap();
        assert_eq!((found.kind, found.shown), ("balance_break", Some(600)));
    }
}

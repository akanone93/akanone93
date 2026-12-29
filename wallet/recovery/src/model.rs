// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the changes of the old cell say, before anything of it is believed. The facts of a row
//! are those of its first appearance: a later change of an amount or an owner counts for
//! nothing. A row that lacks a column is as if it were not there.

use std::collections::{BTreeMap, BTreeSet};

use proofs::Hash;

use crate::ports::Posting;
use crate::witnessed::Change;

/// A movement as its row first said it; only the state follows later changes.
pub(crate) struct Movement {
    /// The reference.
    pub(crate) reference: String,
    /// The type.
    pub(crate) kind: String,
    /// The last state.
    pub(crate) state: String,
    /// Who made it.
    pub(crate) party: String,
    /// The debited account.
    pub(crate) source: String,
    /// The credited account.
    pub(crate) destination: String,
    /// The owner of the credited account; empty outside.
    pub(crate) destination_party: String,
    /// The currency.
    pub(crate) currency: String,
    /// What arrives.
    pub(crate) amount: u64,
    /// What is debited.
    pub(crate) total: u64,
    /// When it was made.
    pub(crate) created_ms: u64,
}

/// A journal: its lines by number.
#[derive(Default)]
pub(crate) struct Journal {
    /// The lines.
    pub(crate) lines: BTreeMap<u64, (Posting, String)>,
}

/// The rows of the old cell that a rebuild reads.
#[derive(Default)]
pub(crate) struct Model {
    /// Owner and currency of each account.
    pub(crate) accounts: BTreeMap<String, (Option<String>, String)>,
    /// The movements.
    pub(crate) movements: BTreeMap<String, Movement>,
    /// The journals.
    pub(crate) journals: BTreeMap<String, Journal>,
    /// The movements with journals, in the order in which money first moved.
    pub(crate) booked: Vec<String>,
    /// The journals of each movement, in their order.
    pub(crate) journals_of: BTreeMap<String, Vec<String>>,
    /// The sealed proof of each movement.
    pub(crate) proofs: BTreeMap<String, Vec<u8>>,
    /// The accounts that are known under a number, by the hash of the number.
    pub(crate) names: BTreeMap<[u8; 32], BTreeSet<String>>,
}

/// An ID as the database writes it. Everything else is refused before it reaches a query.
pub(crate) fn uuid(text: &str) -> Option<String> {
    let fits = text.len() == 36
        && text.bytes().enumerate().all(|(at, b)| {
            if matches!(at, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        });
    fits.then(|| text.to_owned())
}

/// The bytes of a `bytea` column as the change stream writes it.
pub(crate) fn sealed_bytes(text: &str) -> Option<Vec<u8>> {
    let hex = text.strip_prefix("\\x")?.as_bytes();
    let digit = |b: u8| {
        char::from(b)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    let pairs = hex.chunks(2).map(|pair| match pair {
        [high, low] => digit(*high)?.checked_mul(16)?.checked_add(digit(*low)?),
        _ => None,
    });
    pairs.collect()
}

type Row = BTreeMap<String, String>;

fn amount(row: &Row, name: &str) -> Option<u64> {
    let amount: u64 = row.get(name)?.parse().ok()?;
    (amount > 0 && i64::try_from(amount).is_ok()).then_some(amount)
}

fn movement(row: &Row) -> Option<Movement> {
    let text = |name: &str| row.get(name).cloned();
    Some(Movement {
        reference: text("reference")?,
        kind: text("movement_type")?,
        state: text("state")?,
        party: text("party")?,
        source: uuid(row.get("source")?)?,
        destination: uuid(row.get("destination")?)?,
        destination_party: text("destination_party").unwrap_or_default(),
        currency: text("currency")?,
        amount: amount(row, "amount")?,
        total: amount(row, "total")?,
        created_ms: row.get("created_ms")?.parse().ok()?,
    })
}

impl Model {
    fn account(&mut self, row: &Row) -> Option<()> {
        let id = uuid(row.get("id")?)?;
        let owner = row.get("owner_ref").filter(|o| !o.is_empty()).cloned();
        let currency = row.get("currency")?.clone();
        self.accounts.entry(id).or_insert((owner, currency));
        Some(())
    }

    fn journal(&mut self, row: &Row) -> Option<()> {
        let id = uuid(row.get("id")?)?;
        let movement = uuid(row.get("movement_id")?)?;
        let list = self.journals_of.entry(movement.clone()).or_default();
        if list.is_empty() {
            self.booked.push(movement);
        }
        if !list.contains(&id) {
            list.push(id);
        }
        Some(())
    }

    fn line(&mut self, row: &Row) -> Option<()> {
        let id = uuid(row.get("journal_id")?)?;
        let debit = match row.get("side")?.as_str() {
            "debit" => true,
            "credit" => false,
            _ => return None,
        };
        let posting = Posting {
            account: uuid(row.get("account_id")?)?,
            debit,
            amount: amount(row, "amount")?,
        };
        let number = row.get("line_no")?.parse().ok()?;
        let lines = &mut self.journals.entry(id).or_default().lines;
        lines
            .entry(number)
            .or_insert((posting, row.get("currency")?.clone()));
        Some(())
    }

    fn take(&mut self, change: &Change) -> Option<()> {
        let row = &change.row;
        match change.table.as_str() {
            "ledger.account" if change.insert => self.account(row),
            "ledger.journal" if change.insert => self.journal(row),
            "ledger.line" if change.insert => self.line(row),
            "movement.movement" => {
                let id = uuid(row.get("id")?)?;
                if change.insert {
                    let facts = movement(row)?;
                    self.movements.entry(id).or_insert(facts);
                } else {
                    self.movements
                        .get_mut(&id)?
                        .state
                        .clone_from(row.get("state")?);
                }
                Some(())
            }
            "kit.sealed_proofs" if change.insert => {
                let id = uuid(row.get("movement_id")?)?;
                let sealed = sealed_bytes(row.get("sealed")?)?;
                self.proofs.entry(id).or_insert(sealed);
                Some(())
            }
            "wallet.wallet" => {
                let account = uuid(row.get("account_id")?)?;
                let number = *Hash::of(row.get("number")?.as_bytes()).as_bytes();
                self.names.entry(number).or_default().insert(account);
                Some(())
            }
            _ => None,
        }
    }

    /// Reads all changes in their order.
    #[must_use]
    pub(crate) fn of(changes: &[Change]) -> Self {
        let mut model = Self::default();
        for change in changes {
            // A row of another table, or one without its columns, says nothing.
            let _ = model.take(change);
        }
        model
    }
}

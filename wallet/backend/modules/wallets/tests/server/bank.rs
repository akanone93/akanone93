// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stand-ins for the bank's system, the guard and the movement.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_db::{DbError, Tx, Work};
use kit_flow::{Boundary, Watch};
use kit_ids::{Instant, MovementId};
use ledger::LedgerSide;
use wallets::{
    BankSystem, Enquiry, ExitInstruction, ExitPermit, MovementOwner, RemoteAnswer, RemoteBalance,
    RemoteChange, Reply, StatedHold, WalletExit,
};

use crate::world::money;

/// What goes wrong at one kind of call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Fail {
    /// Carried out, the answer is lost.
    LostAnswer,
    /// Never arrives.
    LostRequest,
    Refuse,
}

/// What a statement says wrongly.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lie {
    Account,
    Amount,
    Movement,
    End,
    Missing,
}

#[derive(Default)]
pub(crate) struct Books {
    pub(crate) wallets: BTreeMap<String, i64>,
    pub(crate) holds: BTreeMap<String, (String, i64)>,
    pub(crate) answers: BTreeMap<String, RemoteAnswer>,
    pub(crate) statements: BTreeMap<Vec<u8>, StatedHold>,
    pub(crate) fail: BTreeMap<&'static str, Fail>,
    pub(crate) lie: Option<Lie>,
    pub(crate) silent: bool,
    /// What the provider blocks, and its statement that it has lifted it.
    pub(crate) blocked: Option<wallets::WalletRestrictionSide>,
    pub(crate) lifted: Option<Vec<u8>>,
    /// Changes carried out, by kind.
    pub(crate) done: Vec<&'static str>,
}

#[derive(Default)]
pub(crate) struct Bank(pub(crate) Mutex<Books>);

pub(crate) fn kind(change: &RemoteChange) -> &'static str {
    match change {
        RemoteChange::Open { .. } => "open",
        RemoteChange::Hold { hold_ref: None, .. } => "hold",
        RemoteChange::Hold { .. } => "prolong",
        RemoteChange::Release { .. } => "release",
        RemoteChange::Capture { .. } => "capture",
        RemoteChange::Post { .. } => "post",
        RemoteChange::Reverse { .. } => "reverse",
    }
}

pub(crate) fn other(mut bytes: [u8; 16]) -> [u8; 16] {
    bytes[15] ^= 1;
    bytes
}

pub(crate) fn at(text: &str) -> Instant {
    Instant::parse(text).unwrap()
}

impl Books {
    pub(crate) fn balance(&self, wallet: &str) -> RemoteBalance {
        let booked = *self.wallets.get(wallet).unwrap_or(&0);
        let held: i64 = self
            .holds
            .values()
            .filter(|(of, _)| of == wallet)
            .map(|(_, units)| units)
            .sum();
        RemoteBalance {
            wallet_ref: wallet.to_owned(),
            booked: money(booked),
            available: money(booked - held),
            as_of: at("2026-03-10T09:00:00.000Z"),
            blocked: self.blocked,
            lifted: self.lifted.clone(),
        }
    }

    fn apply(&mut self, key: &str, change: &RemoteChange) -> RemoteAnswer {
        let (mut reference, mut statement, mut touched) = (key.to_owned(), None, Vec::new());
        match change {
            RemoteChange::Open { wallet } => reference = wallet.to_string(),
            RemoteChange::Hold {
                wallet_ref,
                amount,
                expires_at,
                movement,
                hold_ref,
            } => {
                reference = hold_ref.clone().unwrap_or(reference);
                if self.balance(wallet_ref).available.minor_units() < amount.minor_units()
                    && hold_ref.is_none()
                {
                    return RemoteAnswer::Refused;
                }
                self.holds.insert(
                    reference.clone(),
                    (wallet_ref.clone(), amount.minor_units()),
                );
                let mut stated = StatedHold {
                    wallet_ref: wallet_ref.clone(),
                    movement: *movement,
                    amount: *amount,
                    until: *expires_at,
                };
                match self.lie {
                    Some(Lie::Account) => stated.wallet_ref.push('x'),
                    Some(Lie::Amount) => stated.amount = money(amount.minor_units() - 1),
                    Some(Lie::Movement) => {
                        stated.movement =
                            MovementId::from_bytes(other(movement.to_bytes())).unwrap();
                    }
                    Some(Lie::End) => stated.until = at("2026-03-10T09:00:01.000Z"),
                    _ => {}
                }
                if self.lie != Some(Lie::Missing) {
                    let bytes = format!("{key}{}", self.statements.len()).into_bytes();
                    self.statements.insert(bytes.clone(), stated);
                    statement = Some(bytes);
                }
            }
            RemoteChange::Release { hold_ref } => {
                self.holds.remove(hold_ref);
            }
            RemoteChange::Capture { hold_ref, lines } => {
                if self.holds.remove(hold_ref).is_none() {
                    return RemoteAnswer::Refused;
                }
                touched.clone_from(lines);
            }
            RemoteChange::Post { lines } | RemoteChange::Reverse { lines, .. } => {
                touched.clone_from(lines);
            }
        }
        for line in &touched {
            let units = line.amount.minor_units();
            let signed = if line.side == LedgerSide::Debit {
                -units
            } else {
                units
            };
            *self.wallets.entry(line.wallet_ref.clone()).or_default() += signed;
        }
        self.done.push(kind(change));
        RemoteAnswer::Done {
            reference,
            booked_at: at("2026-03-10T09:00:00.000Z"),
            statement,
            balances: touched
                .iter()
                .map(|l| self.balance(&l.wallet_ref))
                .collect(),
        }
    }
}

impl BankSystem for Bank {
    fn balance<'a>(&'a self, wallet_ref: &'a str) -> Reply<'a, Option<RemoteBalance>> {
        let books = self.0.lock().unwrap();
        let answer = (!books.silent).then(|| books.balance(wallet_ref));
        Box::pin(async move { answer })
    }

    fn send<'a>(
        &'a self,
        key: &'a str,
        change: &'a RemoteChange,
    ) -> Reply<'a, Option<RemoteAnswer>> {
        let mut books = self.0.lock().unwrap();
        let answer = match books.fail.remove(kind(change)) {
            Some(Fail::LostRequest) => None,
            _ if books.answers.contains_key(key) => books.answers.get(key).cloned(),
            Some(Fail::Refuse) => Some(RemoteAnswer::Refused),
            fail => {
                let answer = books.apply(key, change);
                books.answers.insert(key.to_owned(), answer.clone());
                (fail.is_none()).then_some(answer)
            }
        };
        Box::pin(async move { answer })
    }

    fn posting<'a>(&'a self, key: &'a str) -> Reply<'a, Option<Enquiry>> {
        let books = self.0.lock().unwrap();
        let answer = books.answers.get(key).cloned();
        let answer = answer.map_or(Enquiry::NotKnown, Enquiry::Answered);
        let answer = (!books.silent).then_some(answer);
        Box::pin(async move { answer })
    }

    fn lifting(&self, bytes: &[u8]) -> Option<(String, Instant)> {
        let text = std::str::from_utf8(bytes).ok()?;
        let wallet = text.strip_prefix("lifted ")?;
        Some((wallet.to_owned(), at("2026-03-10T09:00:00.000Z")))
    }

    fn statement(&self, bytes: &[u8]) -> Option<StatedHold> {
        self.0.lock().unwrap().statements.get(bytes).cloned()
    }
}

#[derive(Default)]
pub(crate) struct Guard(pub(crate) Mutex<BTreeSet<i32>>);

impl WalletExit for Guard {
    fn permit<'a>(&'a self, instruction: &'a ExitInstruction) -> Reply<'a, ExitPermit> {
        let refused = self.0.lock().unwrap().contains(&instruction.step);
        Box::pin(async move {
            if refused {
                ExitPermit::Refused
            } else {
                ExitPermit::Given([1; 32])
            }
        })
    }
}

#[derive(Default)]
pub(crate) struct Movements {
    pub(crate) exceptions: Mutex<BTreeSet<(String, &'static str)>>,
    pub(crate) told: Mutex<Vec<MovementId>>,
}

impl MovementOwner for Movements {
    fn pay_outside(&self, _: MovementId) -> Reply<'_, Option<bool>> {
        Box::pin(async { Some(true) })
    }
    fn exception<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        movement: MovementId,
        reason: &'static str,
    ) -> Work<'t, (), DbError> {
        self.exceptions
            .lock()
            .unwrap()
            .insert((movement.to_string(), reason));
        Box::pin(async { Ok(()) })
    }
    fn hold_ends<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        movement: MovementId,
        _: Instant,
    ) -> Work<'t, (), DbError> {
        self.told.lock().unwrap().push(movement);
        Box::pin(async { Ok(()) })
    }
    fn completed<'t>(&'t self, _: &'t mut Tx<'_>, _: MovementId) -> Work<'t, (), DbError> {
        Box::pin(async { Ok(()) })
    }
}

/// Stops the program at the boundary with this number.
pub(crate) struct StopAt(pub(crate) AtomicU32);

impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        assert!(
            self.0.fetch_sub(1, Ordering::SeqCst) != 1,
            "stop at {boundary:?}"
        );
    }
}

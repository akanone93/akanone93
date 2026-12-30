// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The new cell in memory, and the systems outside.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use wallet_recovery::Fault;
use wallet_recovery::books::Account;
use wallet_recovery::changes::Profile;
use wallet_recovery::ports::{Departure, Engine, Outside, Received, Restored};

use crate::support::uuid;

/// Gates and statements.
#[derive(Default)]
pub(crate) struct World {
    pub(crate) left: Mutex<BTreeMap<String, Vec<Departure>>>,
    pub(crate) originals: Mutex<BTreeMap<String, String>>,
    pub(crate) statements: Mutex<BTreeMap<(String, String), Received>>,
}

impl Outside for World {
    async fn departures(&self, exit: &str) -> Result<Vec<Departure>, Fault> {
        let left = self.left.lock().unwrap();
        Ok(left.get(exit).cloned().unwrap_or_default())
    }
    async fn original(&self, movement: &str) -> Result<Option<String>, Fault> {
        Ok(self.originals.lock().unwrap().get(movement).cloned())
    }
    async fn received(&self, connector: &str, reference: &str) -> Result<Option<Received>, Fault> {
        let key = (connector.to_owned(), reference.to_owned());
        Ok(self.statements.lock().unwrap().get(&key).cloned())
    }
}

/// The engine of a new cell in memory. Wallets cannot go below zero. It can be told to stop at
/// a call, before or after it has done the work.
#[derive(Default)]
pub(crate) struct Cell {
    pub(crate) values: Mutex<Vec<Profile>>,
    pub(crate) accounts: Mutex<BTreeMap<String, Account>>,
    pub(crate) held: Mutex<BTreeMap<String, Restored>>,
    calls: AtomicU32,
    pub(crate) stop_at: AtomicU32,
}

impl Cell {
    fn call(&self) -> Result<bool, Fault> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let stop = self.stop_at.load(Ordering::SeqCst);
        // Odd numbers stop before the work, even ones after it.
        if stop == call * 2 - 1 {
            return Err(Fault::Port);
        }
        Ok(stop == call * 2)
    }

    fn balance(&self, held: &BTreeMap<String, Restored>, account: &str) -> i64 {
        held.values()
            .flat_map(|m| &m.lines)
            .filter(|l| l.account == account)
            .map(|l| {
                let amount = i64::try_from(l.amount).unwrap();
                if l.debit { -amount } else { amount }
            })
            .sum()
    }

    pub(crate) fn money(&self, account: u32) -> i64 {
        self.balance(&self.held.lock().unwrap(), &uuid(account))
    }
}

impl Engine for Cell {
    async fn restore(&self, values: &[Profile]) -> Result<(), Fault> {
        let after = self.call()?;
        values.clone_into(&mut self.values.lock().unwrap());
        if after { Err(Fault::Port) } else { Ok(()) }
    }

    async fn open(&self, accounts: &[Account]) -> Result<(), Fault> {
        let after = self.call()?;
        let mut all = self.accounts.lock().unwrap();
        for account in accounts {
            all.entry(account.id.clone())
                .or_insert_with(|| account.clone());
        }
        if after { Err(Fault::Port) } else { Ok(()) }
    }

    async fn apply(&self, batch: &[Restored]) -> Result<Vec<bool>, Fault> {
        tokio::task::yield_now().await;
        let after = self.call()?;
        let accounts = self.accounts.lock().unwrap();
        let mut held = self.held.lock().unwrap();
        let mut done = Vec::new();
        for movement in batch {
            if let Some(there) = held.get(&movement.key) {
                if there != movement {
                    return Err(Fault::Differs);
                }
                done.push(true);
                continue;
            }
            let short = movement.lines.iter().any(|line| {
                let owned = accounts.get(&line.account).unwrap().owner.is_some();
                let amount = i64::try_from(line.amount).unwrap();
                line.debit && owned && self.balance(&held, &line.account) < amount
            });
            if !short {
                held.insert(movement.key.clone(), movement.clone());
            }
            done.push(!short);
        }
        if after { Err(Fault::Port) } else { Ok(done) }
    }

    async fn held(&self) -> Result<Vec<String>, Fault> {
        Ok(self.held.lock().unwrap().keys().cloned().collect())
    }

    async fn balances(&self) -> Result<Vec<Account>, Fault> {
        let held = self.held.lock().unwrap();
        let accounts = self.accounts.lock().unwrap();
        Ok(accounts
            .values()
            .map(|a| Account {
                balance: self.balance(&held, &a.id),
                ..a.clone()
            })
            .collect())
    }
}

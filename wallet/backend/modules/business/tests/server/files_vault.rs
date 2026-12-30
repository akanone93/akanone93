// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stand-in for the scanner, the vault and `movement` of files.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard};

use business::{
    BusinessNameCheck, Container, FileWork, KnownLine, Payee, Price, RawLine, Scanned, Taken,
    Unavailable,
};
use kit_contract::KeptApproval;
use kit_contract::Masked;
use kit_db::Work;
use kit_ids::{PartyId, WalletId};
use kit_money::Money;

use crate::world::id;

/// The scanner, the vault and `movement` of files.
#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "switches of a stand-in")]
pub(crate) struct Said {
    pub(crate) down: bool,
    pub(crate) infected: bool,
    pub(crate) poor: bool,
    pub(crate) dearer: bool,
    pub(crate) refuses: bool,
    pub(crate) silent_names: bool,
    /// The vault shows the account numbers of the lines, masked.
    pub(crate) shows: bool,
    /// The containers that `movement` has taken, by the ID of the file.
    pub(crate) containers: BTreeSet<String>,
    pub(crate) submits: usize,
    /// The signed documents by the ID of their mandate.
    pub(crate) documents: BTreeMap<String, Vec<u8>>,
    pub(crate) invited: usize,
    pub(crate) neutral: bool,
    /// The rows that `movement` says it never sent.
    pub(crate) unsent: Vec<u32>,
}

#[derive(Default)]
pub(crate) struct Vault(Mutex<Said>);

impl Vault {
    pub(crate) fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap()
    }

    fn answer<'a, T: Send + 'a>(
        &self,
        with: impl FnOnce(&mut Said) -> T,
    ) -> Work<'a, T, Unavailable> {
        let mut said = self.said();
        let answered = if said.down {
            Err(Unavailable)
        } else {
            Ok(with(&mut said))
        };
        Box::pin(core::future::ready(answered))
    }
}

fn payee(row: u32, account: &str, said: &Said) -> Payee {
    Payee {
        row,
        target: Some(id("xac", account)),
        masked: said.shows.then(|| Masked::parse("****9999").unwrap()),
        hash: Some([account.as_bytes()[0]; 32]),
        reference_ref: None,
        name_check: if said.silent_names {
            BusinessNameCheck::NotAvailable
        } else {
            BusinessNameCheck::Match
        },
        over_limit: false,
        paid_recently: false,
        no_wallet: account == "n",
    }
}

impl FileWork for Vault {
    fn scan<'a>(&'a self, _: &'a [u8]) -> Work<'a, Scanned, Unavailable> {
        self.answer(|said| {
            if said.infected {
                Scanned::Infected
            } else {
                Scanned::Clean
            }
        })
    }

    fn keep_document<'a>(
        &'a self,
        _: PartyId,
        id: &'a str,
        document: &'a [u8],
    ) -> Work<'a, (), Unavailable> {
        self.answer(|said| {
            said.documents.insert(id.to_owned(), document.to_vec());
        })
    }

    fn read_document<'a>(&'a self, _: PartyId, id: &'a str) -> Work<'a, Vec<u8>, Unavailable> {
        self.answer(|said| said.documents.get(id).cloned().unwrap_or_default())
    }

    fn take_lines<'a>(
        &'a self,
        _: PartyId,
        _: WalletId,
        lines: &'a [RawLine],
    ) -> Work<'a, Vec<Payee>, Unavailable> {
        self.answer(|said| {
            lines
                .iter()
                .map(|line| payee(line.row, &line.account, said))
                .collect()
        })
    }

    fn check_known<'a>(
        &'a self,
        _: PartyId,
        _: WalletId,
        lines: &'a [KnownLine],
    ) -> Work<'a, Vec<Payee>, Unavailable> {
        self.answer(|said| {
            lines
                .iter()
                .map(|line| payee(line.row, &line.target[line.target.len() - 1..], said))
                .collect()
        })
    }

    fn price<'a>(&'a self, _: PartyId, c: &'a Container) -> Work<'a, Price, Unavailable> {
        self.answer(|said| Price {
            content_hash: "0".repeat(64),
            fee_total: Money::new(c.total.currency(), if said.dearer { 9 } else { 2 }),
        })
    }

    fn covered(&self, _: PartyId, _: WalletId, _: Money) -> Work<'_, bool, Unavailable> {
        self.answer(|said| !said.poor)
    }

    fn invite(&self, _: PartyId, _: PartyId) -> Work<'_, (), Unavailable> {
        self.answer(|said| said.invited += 1)
    }

    fn cancel_container<'a>(&'a self, _: PartyId, _: &'a str) -> Work<'a, Vec<u32>, Unavailable> {
        self.answer(|said| said.unsent.clone())
    }

    fn submit_container<'a>(
        &'a self,
        _: PartyId,
        c: &'a Container,
        approvals: &'a [KeptApproval],
    ) -> Work<'a, Taken, Unavailable> {
        assert_eq!(approvals.len(), 2);
        self.answer(|said| {
            said.submits += 1;
            said.neutral = c.neutral_text && c.items.iter().all(|i| i.reference_ref.is_none());
            if said.refuses {
                Taken::Refused
            } else {
                said.containers.insert(c.file_id.clone());
                Taken::Accepted
            }
        })
    }
}

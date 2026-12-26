// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The tests' own insurer: it remembers what it has sold, so that a repeat has no second
//! effect, and it can be silent, lose its answers or answer with another price.

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::{Date, date};
use kit_ids::{Instant, SavingsId};
use savings::{Cancellation, ClaimFacts, ClaimReport, Cover, CoverState, InsuranceProduct, Offer};

use crate::outside::xaf;

pub(crate) struct Insurer {
    pub(crate) products: Vec<InsuranceProduct>,
    pub(crate) offer: Offer,
    /// No answer, and nothing is carried out on a question.
    pub(crate) silent: bool,
    /// Changes are carried out, but their answer is lost.
    pub(crate) loses_answers: bool,
    pub(crate) buys_as: CoverState,
    pub(crate) premium_as: CoverState,
    pub(crate) price: i64,
    pub(crate) cancel_as: Cancellation,
    pub(crate) covers: BTreeMap<String, Cover>,
    pub(crate) premiums: BTreeSet<String>,
    pub(crate) claims: BTreeMap<String, ClaimFacts>,
    pub(crate) purchases: usize,
    pub(crate) files: usize,
    pub(crate) added: BTreeSet<String>,
}

impl Default for Insurer {
    fn default() -> Self {
        Self {
            products: vec![InsuranceProduct {
                insurer: "sample".to_owned(),
                product: "sample".to_owned(),
                currency: xaf(0).currency(),
                disclosure_version: 1,
                documents: vec!["00000000-0000-4000-8000-000000000001".to_owned()],
                cancellation_days: 1,
                renews: true,
            }],
            offer: Offer {
                quote_ref: "theirs".to_owned(),
                premium: xaf(5000),
                cover: xaf(100_000),
                frequency: "daily".to_owned(),
                starts_on: date(2026, 12, 1),
                ends_on: date(2027, 3, 1),
                exclusions: Vec::new(),
                expires_at: Instant::parse("2026-12-01T10:00:00.000Z").unwrap(),
            },
            silent: false,
            loses_answers: false,
            buys_as: CoverState::Active,
            premium_as: CoverState::Active,
            price: 5000,
            cancel_as: Cancellation::Done,
            covers: BTreeMap::new(),
            premiums: BTreeSet::new(),
            claims: BTreeMap::new(),
            purchases: 0,
            files: 0,
            added: BTreeSet::new(),
        }
    }
}

impl Insurer {
    pub(crate) fn cover(&self, state: CoverState, until: Date) -> Cover {
        Cover {
            state,
            premium: xaf(self.price),
            covered_until: until,
            next_premium_on: Some(until),
            free_cancel_until: date(2026, 12, 15),
        }
    }

    pub(crate) fn buy(&mut self, id: SavingsId) -> Cover {
        let cover = self.cover(self.buys_as, date(2027, 1, 1));
        if !self.covers.contains_key(&id.to_string()) {
            self.purchases += 1;
        }
        *self.covers.entry(id.to_string()).or_insert(cover)
    }

    pub(crate) fn get(&self, id: SavingsId) -> Cover {
        let absent = self.cover(CoverState::Absent, date(2027, 1, 1));
        self.covers.get(&id.to_string()).copied().unwrap_or(absent)
    }

    pub(crate) fn premium(&mut self, id: SavingsId, due: Date, key: &str) -> Cover {
        let until = due.checked_add(jiff::Span::new().months(1)).unwrap();
        let answer = self.cover(self.premium_as, until);
        if self.premium_as == CoverState::Active && self.premiums.insert(key.to_owned()) {
            self.covers.insert(id.to_string(), answer);
        }
        answer
    }

    pub(crate) fn cancel(&mut self, id: SavingsId) -> Cancellation {
        if self.cancel_as == Cancellation::Done
            && let Some(cover) = self.covers.get_mut(&id.to_string())
        {
            cover.state = CoverState::Cancelled;
        }
        self.cancel_as
    }

    pub(crate) fn file(&mut self, claim: &str) {
        self.files += 1;
        let received = ClaimFacts {
            state: ClaimReport::Received,
            amount: None,
        };
        self.claims.entry(claim.to_owned()).or_insert(received);
    }

    pub(crate) fn claim(&self, claim: &str) -> ClaimFacts {
        let absent = ClaimFacts {
            state: ClaimReport::Absent,
            amount: None,
        };
        self.claims.get(claim).copied().unwrap_or(absent)
    }

    pub(crate) fn decide(&mut self, claim: &str, state: ClaimReport, amount: Option<i64>) {
        let facts = ClaimFacts {
            state,
            amount: amount.map(xaf),
        };
        self.claims.insert(claim.to_owned(), facts);
    }
}

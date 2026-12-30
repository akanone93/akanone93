// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Banks, networks, ledger and staff as the comparison sees them.

use std::collections::{HashMap, VecDeque};

use kit_ids::Instant;
use settlement::*;

use crate::world::{Parts, days_ago, fresh_movement};

pub(crate) const BANK: &str = "core_banking_1";
pub(crate) const ACCOUNT_1000: &str = "lac_01m8qedc00e008000000000009";
pub(crate) const DAY: &str = "2026-11-30";

pub(crate) struct Far {
    pub(crate) statements: Vec<(Head, Vec<Entry>)>,
    pub(crate) crossings: Vec<Crossing>,
    /// Lines or movements of one part.
    pub(crate) part: usize,
    pub(crate) day: Day,
    pub(crate) watched: bool,
    pub(crate) signed_by_hand: bool,
    pub(crate) refuses_signing: bool,
    pub(crate) level: Option<Level>,
    pub(crate) exit_closed: bool,
    pub(crate) facts: Option<Facts>,
    pub(crate) needs: Vec<Needed>,
    pub(crate) owed: (i64, i64),
    pub(crate) own: Own,
    pub(crate) item: Option<Item>,
    pub(crate) no_business_day: bool,
    pub(crate) posted: Vec<Posting>,
    pub(crate) movements: HashMap<String, Payment>,
    pub(crate) script: VecDeque<Payment>,
    pub(crate) errands: Vec<(String, Errand)>,
    pub(crate) errands_fail: bool,
}

pub(crate) fn at(text: &str) -> Instant {
    Instant::parse(text).unwrap()
}

impl Default for Far {
    fn default() -> Self {
        Self {
            statements: Vec::new(),
            crossings: Vec::new(),
            part: 1000,
            day: Day {
                accounts: vec![(ACCOUNT_1000.to_owned(), "account_statement".to_owned())],
                rules: vec![1, 2, 3, 4, 5, 6],
                shift_days: 1,
                tolerance: 100,
                auto_match_max: 1_000_000,
                profile: Profile::Plain,
                booked: true,
                currency: "ETB".to_owned(),
                late_at: days_ago(-1),
                due: days_ago(-3),
                due_charged: days_ago(-1),
            },
            watched: false,
            signed_by_hand: true,
            refuses_signing: false,
            level: Some(Level::Normal),
            exit_closed: false,
            facts: None,
            needs: Vec::new(),
            owed: (1_200_000, 1_200_000),
            own: Own {
                covered: true,
                own_money: 500_000_000,
                proven_at: days_ago(1),
            },
            item: None,
            no_business_day: false,
            posted: Vec::new(),
            movements: HashMap::new(),
            script: VecDeque::new(),
            errands: Vec::new(),
            errands_fail: false,
        }
    }
}

impl Sides for Parts {
    async fn statement(&self, wanted: &Wanted, after: u32) -> Result<Option<Part>, NoAnswer> {
        let far = &self.state().far;
        let found = far.statements.iter().rev().find(|(head, _)| {
            head.source == wanted.source
                && head.account_id == wanted.account_id
                && head.business_date == wanted.business_date
        });
        Ok(found.map(|(head, entries)| {
            let rest = entries.iter().skip(after as usize);
            let entries: Vec<_> = rest.take(far.part).cloned().collect();
            let last = after as usize + entries.len() >= head.line_count as usize;
            let head = head.clone();
            Part {
                head,
                entries,
                last,
            }
        }))
    }
    async fn signed_by_hand(&self, file: &str, hash: &str, signers: (&str, &str)) -> bool {
        file == "file-1"
            && !hash.is_empty()
            && signers.0 != signers.1
            && self.state().far.signed_by_hand
    }
    async fn watch_receives(&self, _: &str, _: &str) -> bool {
        self.state().far.watched
    }
    async fn crossings(
        &self,
        _: &str,
        _: &str,
        after: Option<&str>,
    ) -> Result<Crossings, NoAnswer> {
        let far = &self.state().far;
        let from: usize = after.map_or(0, |a| a.parse().unwrap());
        let crossings: Vec<_> = far
            .crossings
            .iter()
            .skip(from)
            .take(far.part)
            .cloned()
            .collect();
        let next = from + crossings.len();
        let next = (next < far.crossings.len()).then(|| next.to_string());
        Ok(Crossings { crossings, next })
    }
    async fn day(&self, _: &str, _: &str) -> Option<Day> {
        Some(self.state().far.day.clone())
    }
    async fn position(&self, _: &str, _: &str) -> Result<Facts, NoAnswer> {
        self.state().far.facts.ok_or(NoAnswer)
    }
    async fn shares(&self) -> Option<Shares> {
        Some(Shares {
            first: 750_000,
            second: 900_000,
        })
    }
    async fn needs(&self) -> Result<Vec<Needed>, NoAnswer> {
        Ok(self.state().far.needs.clone())
    }
    async fn owed(&self, _: &str, _: &str) -> Result<(i64, i64), NoAnswer> {
        Ok(self.state().far.owed)
    }
    async fn own_money(&self, _: &str) -> Result<Own, NoAnswer> {
        Ok(self.state().far.own)
    }
    async fn level(&self) -> Option<Level> {
        self.state().far.level
    }
    async fn exit_open(&self, _: &str) -> bool {
        !self.state().far.exit_closed
    }
    async fn may_sign(&self, signing: &Signing<'_>) -> bool {
        signing.first != signing.second && !self.state().far.refuses_signing
    }
    async fn post(&self, posting: &Posting) -> Payment {
        let mut state = self.state();
        let far = &mut state.far;
        far.posted.push(posting.clone());
        if let Some(answer) = far.script.pop_front() {
            // `Unknown` moves nothing here; the movement comes when it is asked for again.
            if !matches!(answer, Payment::Unknown) {
                far.movements.insert(posting.name.clone(), answer.clone());
            }
            return answer;
        } else if let Some(Payment::Completed { .. }) = far.movements.get(&posting.name) {
            return far.movements[&posting.name].clone();
        }
        let done = Payment::Completed {
            movement_id: fresh_movement(),
            amount: posting.amount,
        };
        let kept = far.movements.entry(posting.name.clone()).or_insert(done);
        kept.clone()
    }
    async fn item(&self, _: &str) -> Result<Option<Item>, NoAnswer> {
        Ok(self.state().far.item.clone())
    }
    async fn business_day(&self) -> Option<String> {
        let state = self.state();
        (!state.far.no_business_day).then(|| state.today.clone())
    }
    async fn pdf(&self, content: &str, _: u32) -> Result<Option<FilePart>, NoAnswer> {
        kit_document::filled(&settlement::forms::BATCH, content).unwrap();
        Ok(Some(FilePart {
            content: "cGFnZQ==".to_owned(),
            parts: 1,
            file_hash: "0".repeat(64),
        }))
    }
    async fn errand(&self, name: &str, errand: &Errand) -> Result<(), NoAnswer> {
        let far = &mut self.state().far;
        if far.errands_fail {
            return Err(NoAnswer);
        }
        far.errands.push((name.to_owned(), errand.clone()));
        Ok(())
    }
}

/// A line of the bank account; an amount below zero has left it.
pub(crate) fn entry(position: u32, reference: &str, amount: i64) -> Entry {
    Entry {
        position,
        external_ref: format!("FT26334-{position}"),
        request_key: None,
        movement_reference: Some(reference.to_owned()).filter(|r| !r.is_empty()),
        structured_reference: None,
        debit: amount < 0,
        amount: amount.abs(),
        fee: None,
        named: None,
        booked_at: at("2026-11-30T14:00:00.000Z"),
        value_date: DAY.to_owned(),
        entry_code: None,
        reverses_entry_ref: None,
    }
}

/// The movement that a line of this amount and reference would show.
pub(crate) fn crossing(reference: &str, amount: i64) -> Crossing {
    Crossing {
        movement_id: fresh_movement(),
        debit: amount < 0,
        account_id: Some(ACCOUNT_1000.to_owned()),
        counterparty: Some("bil_01m8qedc00e008000000000001".to_owned()),
        amount: amount.abs(),
        currency: "ETB".to_owned(),
        expected: amount.abs(),
        expected_currency: "ETB".to_owned(),
        reference: Some(reference.to_owned()).filter(|r| !r.is_empty()),
        request_key: None,
        external_ref: None,
        structured_reference: None,
        part_of: None,
        business_date: DAY.to_owned(),
        sent_at: at("2026-11-30T09:00:00.000Z"),
        ends_at: at("2026-11-30T12:00:00.000Z"),
        completed: Some(true),
        customer_paid: amount < 0,
    }
}

/// A statement of the day that begins with this balance.
pub(crate) fn statement(opening: i64, entries: Vec<Entry>) -> (Head, Vec<Entry>) {
    let sum = |debit| {
        entries
            .iter()
            .filter(|e| e.debit == debit)
            .map(|e| e.amount)
            .sum::<i64>()
    };
    let (total_debit, total_credit) = (sum(true), sum(false));
    let head = Head {
        source: BANK.to_owned(),
        account_id: ACCOUNT_1000.to_owned(),
        kind: "account_statement".to_owned(),
        number: "2026-334".to_owned(),
        before: None,
        version: 1,
        business_date: DAY.to_owned(),
        currency: "ETB".to_owned(),
        opening,
        closing: opening + total_credit - total_debit,
        total_debit,
        total_credit,
        line_count: u32::try_from(entries.len()).unwrap(),
        covers_from: at("2026-11-29T21:00:00.000Z"),
        covers_to: at("2026-11-30T21:00:00.000Z"),
        calculated: Vec::new(),
        by_file: false,
        raw_hash: "d4".repeat(32),
        accepted_by: None,
    };
    (head, entries)
}

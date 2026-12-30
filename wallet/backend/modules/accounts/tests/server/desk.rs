// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other parts that papers, sharing and top-ups need, as the test controls them.

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use accounts::*;
use kit_class::{Personal, Purpose};
use kit_contract::{Caller, Language};
use kit_ids::{Instant, MovementId, PartyId, QuoteId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::world::*;

pub(crate) const QUOTE: &str = "qte_01m8qedc00e008000000000001";

/// The test reads what it has given itself.
pub(crate) struct Look;
impl Purpose for Look {
    fn name(&self) -> &'static str {
        "test"
    }
}

pub(crate) struct Table {
    /// The booked balance at the start and end of every period.
    pub(crate) opening: i64,
    pub(crate) closing: i64,
    pub(crate) currency: &'static str,
    pub(crate) most: u32,
    pub(crate) base: String,
    pub(crate) institution: String,
    pub(crate) number: String,
    pub(crate) receives: bool,
    /// The fee of a letter; zero is free.
    pub(crate) fee: i64,
    pub(crate) charged: Charged,
    /// The answer to the next orders about a fee.
    pub(crate) settles: bool,
    pub(crate) ends: Instant,
    /// The amount that a top-up quote names in place of the one asked for.
    pub(crate) other_amount: Option<i64>,
    /// The program stops before (odd) or after (even) this effect outside; each call has two.
    pub(crate) stop: Option<usize>,
    pub(crate) calls: usize,
    /// The ports that do not answer.
    pub(crate) down: Vec<&'static str>,
    pub(crate) files: BTreeMap<String, Vec<u8>>,
    pub(crate) pdf: Vec<u8>,
    /// What each made page printed, its address and its protection.
    pub(crate) pages: Vec<(Value, String, Option<Vec<u8>>)>,
    /// The calls that change something outside, with what they were about.
    pub(crate) done: Vec<String>,
}

pub(crate) struct Desk(Mutex<Table>);

impl Default for Desk {
    fn default() -> Self {
        Self(Mutex::new(Table {
            opening: 100_000,
            closing: 90_000,
            currency: "XAF",
            most: 100_000,
            base: "https://check.example".to_owned(),
            institution: "DEMO".to_owned(),
            number: "582930471655".to_owned(),
            receives: true,
            fee: 500,
            charged: Charged::Waiting,
            settles: true,
            ends: at("2026-12-01T09:20:04.120Z"),
            other_amount: None,
            stop: None,
            calls: 0,
            down: Vec::new(),
            files: BTreeMap::new(),
            pdf: b"%PDF-1".to_vec(),
            pages: Vec::new(),
            done: Vec::new(),
        }))
    }
}

impl Desk {
    pub(crate) fn state(&self) -> MutexGuard<'_, Table> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn say<T: Send + 'static>(
        &self,
        port: &'static str,
        answer: impl FnOnce(&mut Table) -> Option<T>,
    ) -> Asking<'_, T> {
        let mut table = self.state();
        table.calls += 1;
        let (before, after) = (table.calls * 2 - 1, table.calls * 2);
        let stop = table.stop;
        assert!(stop != Some(before), "a stop before {port}");
        let answer = if table.down.contains(&port) {
            None
        } else {
            answer(&mut table)
        };
        drop(table);
        assert!(stop != Some(after), "a stop after {port}");
        Box::pin(core::future::ready(answer.ok_or(SourceDown)))
    }
}

impl Papers for Desk {
    fn rules(&self) -> PaperRules {
        let table = self.state();
        PaperRules {
            languages: ["en", "fr"].map(|l| Language::parse(l).unwrap()).to_vec(),
            document_keep: Duration::from_secs(90 * 86_400),
            monthly_day: 1,
            mini_count: 5,
            mini_per_day: 3,
            most_entries: table.most,
            institution: table.institution.clone(),
            verify_base: table.base.clone(),
            work: Duration::from_secs(60),
            again: Duration::from_secs(60),
        }
    }
    fn bounds<'a>(&'a self, _: Target<'a>, _: Instant, _: Instant) -> Asking<'a, (Money, Money)> {
        self.say("bounds", |t| {
            Some((money(t.currency, t.opening), money(t.currency, t.closing)))
        })
    }
    fn holder<'a>(&'a self, _: PartyId, _: Target<'a>) -> Asking<'a, Holder> {
        self.say("holder", |t| {
            Some(Holder {
                number: Personal::new(t.number.clone()),
                name: Personal::new("Test Person".to_owned()),
                receives: t.receives,
            })
        })
    }
    fn protect<'a>(&'a self, password: &'a Personal<String>) -> Asking<'a, Vec<u8>> {
        let length = password.reveal_for(&Look).len();
        self.say("protect", |_| {
            Some(format!("made of {length}").into_bytes())
        })
    }
    fn make<'a>(&'a self, sheet: Sheet<'a>) -> Asking<'a, Vec<u8>> {
        let printed = sheet.content.to_string();
        kit_document::filled(&accounts::forms::form_of(sheet.kind), &printed).unwrap();
        let protection = sheet.protection.map(<[u8]>::to_vec);
        let page = (sheet.content.clone(), sheet.address.to_owned(), protection);
        self.say("make", |t| {
            t.pages.push(page);
            Some(t.pdf.clone())
        })
    }
    fn keep<'a>(&'a self, name: &'a str, file: &'a [u8]) -> Asking<'a, String> {
        self.say("keep", |t| {
            t.files.insert(name.to_owned(), file.to_vec());
            Some(name.to_owned())
        })
    }
    fn fetch<'a>(&'a self, object: &'a str) -> Asking<'a, Vec<u8>> {
        self.say("fetch", |t| t.files.get(object).cloned())
    }
    fn remove<'a>(&'a self, object: &'a str) -> Asking<'a, ()> {
        self.say("remove", |t| {
            t.files.remove(object);
            Some(())
        })
    }
    fn charge<'a>(
        &'a self,
        _: PartyId,
        _: Target<'a>,
        _: AccountDocumentKind,
        _: &'a str,
    ) -> Asking<'a, Option<Quoted>> {
        self.say("charge", |t| {
            t.done.push("charge".to_owned());
            // Every quote is one of its own.
            let end = t.done.iter().filter(|d| *d == "charge").count();
            Some((t.fee != 0).then(|| Quoted {
                quote: QuoteId::parse(&format!("qte_01m8qedc00e0080000000000{end:02}")).unwrap(),
                amount: money(t.currency, t.fee),
                fee: money(t.currency, 0),
                ends_at: t.ends,
            }))
        })
    }
    fn charged(&self, _: QuoteId) -> Asking<'_, Charged> {
        self.say("charged", |t| Some(t.charged))
    }
    fn settle<'a>(&'a self, _: &'a str, movement: MovementId, order: FeeOrder) -> Asking<'a, bool> {
        self.say("settle", |t| {
            t.done.push(format!("{order:?} {movement}"));
            Some(t.settles)
        })
    }
    fn top_up<'a>(&'a self, ask: TopUp<'a>) -> Asking<'a, Quoted> {
        let (amount, bank) = (ask.amount, ask.bank.to_owned());
        self.say("top_up", |t| {
            t.done.push(format!("top_up {bank}"));
            let named = t.other_amount.unwrap_or(amount.minor_units());
            Some(Quoted {
                quote: QuoteId::parse(QUOTE).unwrap(),
                amount: Money::new(amount.currency(), named),
                fee: money(t.currency, 0),
                ends_at: t.ends,
            })
        })
    }
    fn alert<'a>(&'a self, paper: &'a str) -> Asking<'a, ()> {
        self.say("alert", |t| {
            t.done.push(format!("alert {paper}"));
            Some(())
        })
    }
}

impl World {
    /// One run of the worker.
    pub(crate) async fn make(&self) -> usize {
        let mut context = self.context();
        self.module.make_papers(&mut context).await.unwrap()
    }

    /// Lets this many seconds pass.
    pub(crate) fn wait(&self, seconds: i64) {
        use kit_ids::Clock;
        let now = self.clock.now().unix_millis() + seconds * 1000;
        self.clock.set(Instant::from_unix_millis(now).unwrap());
    }

    /// A statement of November with this ID, as the module begins it.
    pub(crate) fn paper(&self, id: &str) {
        let asked = json!({"id": id, "party": kit_contract::testing::PERSON, "account": WALLET,
            "kind": "statement", "from": "2026-11-01", "to": "2026-11-30", "language": "en",
            "format": "pdf", "now": at(NOW).unix_millis()});
        let begin = format!("SELECT accounts.paper_change('begin_paper', '{asked}')");
        self.as_role(&begin).unwrap();
        self.desk.state().closing = 100_000;
    }

    /// A field of the only paper.
    pub(crate) fn of_paper(&self, field: &str) -> String {
        self.db.ask(&format!("SELECT {field} FROM accounts.paper"))
    }

    pub(crate) fn dormant(&self) {
        let limit = "UPDATE accounts.link SET status = 'limited', reason_class = 'dormant', \
            limited_at = now() WHERE kind = 'bank_account'";
        self.as_role(limit).unwrap();
    }

    /// The refusal of a mini statement of the wallet; empty if it was begun.
    pub(crate) async fn mini(&self, key: u32) -> String {
        let admitted = keyed_call::<op::RequestMiniStatement>(Caller::Customer, key);
        let request = RequestMiniStatementRequest {
            account_id: entity(WALLET),
        };
        let done = change!(self, request_mini_statement, admitted, request);
        done.err().unwrap_or_default()
    }
}

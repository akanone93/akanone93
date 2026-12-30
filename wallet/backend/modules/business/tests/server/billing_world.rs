// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What private texts, `wallets`, `movement`, `tax_documents` and messages are in the tests of
//! invoices and collections, and the rows that such a test starts from.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::{Mutex, MutexGuard};

use business::{
    Authority, Billing, Entry, Incoming, Notice, Parcel, Secrets, Statement, TaxRule, Unavailable,
};
use kit_db::Work;
use kit_ids::{CalendarDate, Instant, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};

use crate::world::{World, id, uuid};

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switches one stand-in off"
)]
pub(crate) struct Heard {
    /// Nobody answers.
    pub(crate) down: bool,
    /// The documents module does not answer.
    pub(crate) no_documents: bool,
    pub(crate) rule: Option<TaxRule>,
    pub(crate) payments: BTreeMap<String, Incoming>,
    pub(crate) registered: Vec<String>,
    pub(crate) handed_out: usize,
    pub(crate) last_document: String,
    pub(crate) notices: Vec<Notice>,
    /// The connector does not take a file.
    pub(crate) refuses_files: bool,
    pub(crate) delivered: BTreeMap<String, Vec<u8>>,
    pub(crate) told: Vec<String>,
    /// The statement does not add up.
    pub(crate) wrong_sum: bool,
    pub(crate) planned: Vec<(u16, i64)>,
}

#[derive(Default)]
pub(crate) struct Ledger(Mutex<Heard>);

impl Ledger {
    pub(crate) fn heard(&self) -> MutexGuard<'_, Heard> {
        self.0.lock().unwrap()
    }

    fn answer<'a, T: Send + 'a>(
        &self,
        with: impl FnOnce(&mut Heard) -> Option<T>,
    ) -> Work<'a, T, Unavailable> {
        let mut heard = self.heard();
        let done = if heard.down { None } else { with(&mut heard) };
        Box::pin(core::future::ready(done.ok_or(Unavailable)))
    }
}

impl Billing for Ledger {
    // What ends in `g` belongs to somebody else.
    fn owns<'a>(&'a self, _: PartyId, references: &'a [String]) -> Work<'a, bool, Unavailable> {
        self.answer(|_| Some(!references.iter().any(|r| r.ends_with('g'))))
    }
    fn currency_of(&self, _: WalletId) -> Work<'_, Currency, Unavailable> {
        self.answer(|_| Currency::parse("XAF").ok())
    }
    fn payment(&self, movement: MovementId) -> Work<'_, Incoming, Unavailable> {
        self.answer(|heard| heard.payments.get(&movement.to_string()).cloned())
    }
    fn tax_rule(&self, _: PartyId, _: &'static str) -> Work<'_, TaxRule, Unavailable> {
        self.answer(|heard| Some(heard.rule.unwrap_or(TaxRule::NotRequired)))
    }
    fn register<'a>(
        &'a self,
        _: PartyId,
        document: &'a str,
        _: &'a str,
    ) -> Work<'a, Authority, Unavailable> {
        self.answer(|heard| {
            if heard.no_documents {
                return None;
            }
            heard.registered.push(document.to_owned());
            Some(Authority {
                number: "n-1".to_owned(),
                signature: "sig".to_owned(),
                code: "code".to_owned(),
            })
        })
    }
    fn hand_out<'a>(&'a self, _: PartyId, invoice: &'a str, _: bool) -> Work<'a, (), Unavailable> {
        self.answer(|heard| {
            if heard.no_documents {
                return None;
            }
            kit_document::filled(&business::forms::INVOICE, invoice).unwrap();
            heard.handed_out += 1;
            invoice.clone_into(&mut heard.last_document);
            Some(())
        })
    }
    fn notify<'a>(&'a self, notice: &'a Notice) -> Work<'a, (), Unavailable> {
        self.answer(|heard| {
            heard.notices.push(notice.clone());
            Some(())
        })
    }
    fn statement(
        &self,
        _: WalletId,
        from: CalendarDate,
        _: CalendarDate,
    ) -> Work<'_, Statement, Unavailable> {
        self.answer(|heard| {
            Some(Statement {
                currency: Currency::parse("XAF").ok()?,
                opening: 100,
                closing: if heard.wrong_sum { 7 } else { 150 },
                entries: vec![Entry {
                    id: "entry".to_owned(),
                    date: from,
                    units: 50,
                    reference: "000000000001".to_owned(),
                    text: "=SUM(A1)".to_owned(),
                }],
            })
        })
    }
    fn pdf<'a>(&'a self, content: &'a str) -> Work<'a, Vec<u8>, Unavailable> {
        self.answer(|heard| {
            kit_document::filled(&business::forms::STATEMENT, content).unwrap();
            content.clone_into(&mut heard.last_document);
            Some(b"%PDF".to_vec())
        })
    }
    fn balance(&self, _: WalletId) -> Work<'_, Money, Unavailable> {
        self.answer(|_| Some(Money::new(Currency::parse("XAF").ok()?, 10_000)))
    }
    fn planned(&self, _: WalletId) -> Work<'_, Vec<(u16, i64)>, Unavailable> {
        self.answer(|heard| Some(heard.planned.clone()))
    }
    fn target_allowed<'a>(
        &'a self,
        _: PartyId,
        _: &'static str,
        address_ref: &'a str,
    ) -> Work<'a, bool, Unavailable> {
        self.answer(|_| Some(!address_ref.contains("internal")))
    }
    fn deliver<'a>(&'a self, parcel: &'a Parcel<'a>) -> Work<'a, (), Unavailable> {
        self.answer(|heard| {
            if heard.refuses_files {
                return None;
            }
            heard
                .delivered
                .insert(parcel.id.to_owned(), parcel.content.to_vec());
            Some(())
        })
    }
    fn tell_administrators<'a>(
        &'a self,
        _: PartyId,
        delivery: &'a str,
    ) -> Work<'a, (), Unavailable> {
        self.answer(|heard| {
            heard.told.push(delivery.to_owned());
            Some(())
        })
    }
}

pub(crate) fn keys() -> Secrets {
    Secrets::new(&[1; 32], &[2; 32]).unwrap()
}

pub(crate) fn money(units: i64) -> serde_json::Value {
    serde_json::json!({ "currencyCode": "XAF", "minorUnits": units.to_string() })
}

/// A movement that brought money to the first account of company `a`.
pub(crate) fn incoming(units: i64, reference: &str) -> Incoming {
    Incoming {
        wallet: WalletId::parse(&id("wal", "a")).unwrap(),
        amount: Money::new(Currency::parse("XAF").unwrap(), units),
        reference: Some(reference.to_owned()),
        received_at: Instant::parse(crate::world::NOW).unwrap(),
        returned: None,
    }
}

/// An invoice of company `a` with this number; `gross` without tax, one line.
pub(crate) fn invoice(end: &str, number: u32, state: &str, gross: i64) -> String {
    let (invoice, account, wallet) = (id("inv", end), id("biz", "a"), id("wal", "a"));
    let (customer, note) = (id("xac", "a"), id("nte", "a"));
    let lines = format!(
        r#"[{{"descriptionRef":"{note}","quantityMilli":"1000","unitPrice":{{"currencyCode":"XAF","minorUnits":"{gross}"}},"tax":{{"value":0}}}}]"#
    );
    let (number, reference) = if state == "draft" {
        ("NULL".to_owned(), "NULL".to_owned())
    } else {
        (number.to_string(), format!("'00000000000{number}'"))
    };
    let mut rows = format!(
        "INSERT INTO business.invoice (id, account_id, wallet_id, series, number, customer_ref,
            lines, currency, net, tax, gross, due_date, reference, state, created_by, cause_id)
         VALUES ('{invoice}', '{account}', '{wallet}', 'main', {number}, '{customer}', '{lines}',
            'XAF', {gross}, 0, {gross}, '2999-01-01', {reference}, '{state}',
            'pty_01jv000000e00800000000000a', gen_random_uuid());"
    );
    if state != "draft" {
        write!(
            rows,
            "INSERT INTO business.reference (account_id, reference, invoice_id, cause_id)
             VALUES ('{account}', {reference}, '{invoice}', gen_random_uuid());
             INSERT INTO business.series (account_id, kind, series, last, cause_id)
             VALUES ('{account}', 'invoice', 'main', {number}, gen_random_uuid())
             ON CONFLICT (account_id, kind, series) DO UPDATE SET last = {number};"
        )
        .unwrap();
    }
    rows
}

/// A collection of company `a` with one payer of 1000.
pub(crate) fn collection(number: u8, payer: &str) -> String {
    let (collection, account) = (uuid(number), id("biz", "a"));
    let (wallet, title, payer) = (id("wal", "a"), id("nte", "a"), id("xac", payer));
    format!(
        "INSERT INTO business.collection (id, account_id, wallet_id, title_ref, currency,
            due_date, state, created_by, cause_id)
         VALUES ('{collection}', '{account}', '{wallet}', '{title}', 'XAF', '2999-01-01',
            'open', 'pty_01jv000000e00800000000000a', gen_random_uuid());
         INSERT INTO business.line (collection_id, line, account_id, payer_ref, amount,
            reference, cause_id)
         VALUES ('{collection}', 1, '{account}', '{payer}', 1000, 'C0000000000{number}',
            gen_random_uuid());
         INSERT INTO business.reference (account_id, reference, collection_id, line, cause_id)
         VALUES ('{account}', 'C0000000000{number}', '{collection}', 1, gen_random_uuid());"
    )
}

/// An unmatched payment of company `a`.
pub(crate) fn unmatched(end: &str, units: i64) -> String {
    let (movement, account, wallet) = (id("mov", end), id("biz", "a"), id("wal", "a"));
    format!(
        "INSERT INTO business.payment (movement_id, account_id, wallet_id, amount, currency,
            received_at, cause_id)
         VALUES ('{movement}', '{account}', '{wallet}', {units}, 'XAF', now(),
            gen_random_uuid());"
    )
}

/// A made file of company `a` with this number, and a delivery target.
fn statements() -> String {
    let (export, account, wallet) = (uuid(1), id("biz", "a"), id("wal", "a"));
    let sealed = keys().seal(&export, b"date,entry").unwrap();
    let halves = sealed.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    let content: String = halves
        .filter_map(|half| char::from_digit(u32::from(half), 16))
        .collect();
    format!(
        "INSERT INTO business.export (id, account_id, wallet_id, from_date, to_date, format,
            content, content_hash, size_bytes, created_by, cause_id)
         VALUES ('{export}', '{account}', '{wallet}', '2026-12-01', '2026-12-01', 'csv',
            decode('{content}', 'hex'), repeat('a', 64), 10,
            'pty_01jv000000e00800000000000a', gen_random_uuid());
         INSERT INTO business.delivery (account_id, target, id, address_ref, key_ref, format,
            daily, since, cause_id)
         VALUES ('{account}', 'webhook', '{export}', 'ref.address', 'ref.key', 'camt053', true,
            current_date - 3, gen_random_uuid());"
    )
}

/// What the samples of invoices and collections name.
pub(crate) fn samples(given: &str) -> String {
    let gross = match given {
        "more than the invoice" => 1,
        _ => 5000,
    };
    let state = match given {
        "a sent invoice" | "more than the invoice" | "the invoice is sent" => "sent",
        _ => "draft",
    };
    let mut rows = invoice("a", 1, state, gross);
    let seen = keys().hash("business.invoiceHash", &[b"token1"]);
    let halves = seen.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    let hash: String = halves
        .filter_map(|half| char::from_digit(u32::from(half), 16))
        .collect();
    rows.push_str(&invoice("h", 3, state, gross));
    rows.push_str(&invoice("b", 2, "seen", 100));
    write!(
        rows,
        "UPDATE business.invoice SET link_hash = decode('{hash}', 'hex'), seen_at = now()
         WHERE id = '{}';",
        id("inv", "b")
    )
    .unwrap();
    rows.push_str(&collection(1, "a"));
    rows.push_str(&collection(2, "a"));
    rows.push_str(&unmatched("a", 100));
    rows.push_str(&statements());
    if given == "the payer has paid" {
        write!(
            rows,
            "{} UPDATE business.payment SET collection_id = '{collection}', line = 1
                WHERE movement_id = '{}';
             UPDATE business.line SET paid = 100 WHERE collection_id = '{collection}';",
            unmatched("h", 100),
            id("mov", "h"),
            collection = uuid(1)
        )
        .unwrap();
    }
    rows
}

impl World {
    /// The state of an invoice, what was paid on it and what was credited.
    pub(crate) fn invoice_of(&self, invoice: &str) -> String {
        self.one(&format!(
            "SELECT concat_ws(' ', state, paid, credited) FROM business.invoice
             WHERE id = '{invoice}'"
        ))
    }
}

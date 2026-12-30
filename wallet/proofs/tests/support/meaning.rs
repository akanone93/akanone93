// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What each statement means, as lines of `name=value`. This list of names and codes is written by
//! hand beside the contract and asks the library for nothing but the fields, so two exchanged
//! names or codes in the library are seen here.

use std::fmt::Debug;

use proofs::{
    Amount, Common, Connector, Cover, Gate, GateResult, Hash, Instant, Instruction, LiftProof,
    Object, Permit, PinProof, Root, Scope, Seen, ServiceLevel, Session, Software, StaffContent,
    StaffKeys, StaffSession, Stop, StopAction, UssdInput, Value, Witness, Word,
};

use super::base64url;

/// The members of a content, each with its value.
pub trait Meaning {
    fn meaning(&self) -> Vec<String>;
}

/// The code of a value in an enumeration: its name with small letters and underscores.
pub fn code(value: impl Debug) -> String {
    let mut code = String::new();
    for letter in format!("{value:?}").chars() {
        if letter.is_uppercase() && !code.is_empty() {
            code.push('_');
        }
        code.extend(letter.to_lowercase());
    }
    code
}

fn hash(value: Hash) -> String {
    base64url(value.as_bytes())
}

fn amount(value: Amount) -> String {
    value.minor_units().to_string()
}

/// The time of day is written from the milliseconds; all samples lie in one year.
fn instant(value: Instant) -> String {
    const YEAR: u64 = 1_767_225_600_000;
    const MONTHS: [u64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let rest = value.as_millis().checked_sub(YEAR).expect("a day of 2026");
    let (mut day, time) = (rest / 86_400_000, rest % 86_400_000);
    let mut month = 1;
    for days in MONTHS {
        if day < days {
            break;
        }
        day -= days;
        month += 1;
    }
    let (hour, minute, millis) = (time / 3_600_000, time / 60_000 % 60, time % 60_000);
    format!(
        "2026-{month:02}-{:02}T{hour:02}:{minute:02}:{:02}.{:03}Z",
        day + 1,
        millis / 1000,
        millis % 1000
    )
}

/// Puts the lines together; a member that is not there has no line.
#[derive(Default)]
struct Lines(Vec<String>);

impl Lines {
    fn with(mut self, name: &str, value: impl AsRef<str>) -> Self {
        self.0.push(format!("{name}={}", value.as_ref()));
        self
    }

    fn may(self, name: &str, value: Option<impl AsRef<str>>) -> Self {
        match value {
            Some(value) => self.with(name, value),
            None => self,
        }
    }

    fn list(self, name: &str, values: impl IntoIterator<Item = String>) -> Self {
        let mut lines = self;
        for (place, value) in values.into_iter().enumerate() {
            lines = lines.with(&format!("{name}[{place}]"), value);
        }
        lines
    }
}

impl Meaning for Common {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("iss", self.iss.as_str())
            .list("aud", self.aud.iter().map(|aud| aud.as_str().to_owned()))
            .with("cell", self.cell.write())
            .with("env", code(self.env))
            .with("iat", instant(self.iat))
            .with("exp", instant(self.exp))
            .with("jti", self.jti.as_str())
            .0
    }
}

impl Meaning for Instruction {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("movement", self.movement.write())
            .with("act", self.act.as_str())
            .with("exit", code(self.exit))
            .may(
                "connector",
                self.connector.as_ref().map(proofs::Text::as_str),
            )
            .may("op", self.op.as_ref().map(proofs::Text::as_str))
            .with("request_key", self.request_key.as_str())
            .with("amount", amount(self.amount))
            .with("currency", self.currency.write())
            .with("from", self.from.write())
            .with("to", self.to.as_str())
            .with("payer", self.payer.write())
            .with("class", code(self.class))
            .with("not_after", instant(self.not_after))
            .0
    }
}

impl Meaning for Permit {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("instruction", hash(self.instruction))
            .with("request_key", self.request_key.as_str())
            .may(
                "connector",
                self.connector.as_ref().map(proofs::Text::as_str),
            )
            .may("op", self.op.as_ref().map(proofs::Text::as_str))
            .with("amount", amount(self.amount))
            .with("currency", self.currency.write())
            .with("to_hash", hash(self.to_hash))
            .0
    }
}

impl Meaning for Gate {
    fn meaning(&self) -> Vec<String> {
        let lines = Lines::default()
            .with("instruction", hash(self.instruction))
            .with("permit", hash(self.permit))
            .with("request_hash", hash(self.request_hash))
            .with("sent_at", instant(self.sent_at));
        match &self.result {
            GateResult::NoAnswer => lines.with("result", "no_answer"),
            GateResult::Answered(answer) => lines
                .with("result", "answered")
                .with("answer_hash", hash(answer.answer_hash))
                .with("status", answer.status.as_str())
                .with("answered_at", instant(answer.answered_at)),
        }
        .0
    }
}

impl Meaning for Connector {
    fn meaning(&self) -> Vec<String> {
        let lines = Lines::default()
            .with("connector", self.connector.as_str())
            .with("external_ref", self.external_ref.as_str())
            .with("raw_hash", hash(self.raw_hash));
        match &self.seen {
            Seen::Inbound(seen) => lines
                .with("kind", "inbound")
                .with("amount", amount(seen.amount))
                .with("currency", seen.currency.write())
                .with("to", seen.to.as_str())
                .with("from_hash", hash(seen.from_hash))
                .with("network_time", instant(seen.network_time)),
            Seen::Payee(seen) => lines
                .with("kind", "payee")
                .with("to_hash", hash(seen.to_hash))
                .with("name_hash", hash(seen.name_hash))
                .with("match", code(seen.matched)),
            Seen::Outcome(seen) => lines
                .with("kind", "outcome")
                .with("instruction", hash(seen.instruction))
                .with("permit", hash(seen.permit))
                .with("result", code(seen.result))
                .with("network_time", instant(seen.network_time)),
            Seen::Hold(seen) => lines
                .with("kind", "hold")
                .with("account", seen.account.as_str())
                .with("movement", seen.movement.write())
                .with("amount", amount(seen.amount))
                .with("currency", seen.currency.write())
                .with("until", instant(seen.until)),
            Seen::Debit(seen) => lines
                .with("kind", "debit")
                .with("payee", seen.payee.as_str())
                .with("payee_id_hash", hash(seen.payee_id_hash))
                .with("mandate_ref", seen.mandate_ref.as_str())
                .with("account_hash", hash(seen.account_hash))
                .with("amount", amount(seen.amount))
                .with("currency", seen.currency.write())
                .with("day", seen.day.write()),
            Seen::Card(seen) => lines
                .with("kind", "card")
                .with("asks", code(seen.asks))
                .with("card", seen.card.as_str())
                .with("amount", amount(seen.amount))
                .with("currency", seen.currency.write())
                .with("merchant_code", seen.merchant_code.as_str())
                .with("merchant_hash", hash(seen.merchant_hash))
                .with("entry", seen.entry.as_str()),
            Seen::Person(seen) => lines
                .with("kind", "person")
                .with("subject", seen.subject.write())
                .may("content", seen.content.map(hash))
                .with("way", code(seen.way))
                .with("network_time", instant(seen.network_time)),
        }
        .0
    }
}

impl Meaning for Cover {
    fn meaning(&self) -> Vec<String> {
        let accounts = self.accounts.iter().map(|covered| {
            format!(
                "{}/{}/{}/{}/{}",
                covered.account.write(),
                covered.owner.write(),
                covered.currency.write(),
                covered.available.minor_units(),
                covered.last_line
            )
        });
        Lines::default()
            .with("n", self.n.to_string())
            .with("permits", self.permits.to_string())
            .list("accounts", accounts)
            .0
    }
}

fn scope(value: &Scope) -> String {
    match value {
        Scope::Cell => "cell".to_owned(),
        Scope::Exit(exit) => format!("exit:{}", code(exit)),
        Scope::Connector(name) => format!("connector:{}", name.as_str()),
        Scope::Part(name) => format!("part:{}", name.as_str()),
        Scope::Module(name) => format!("module:{}", name.as_str()),
        Scope::Party(id) => format!("party:{}", id.write()),
        Scope::Account(id) => format!("account:{}", id.write()),
        Scope::Key(name) => format!("key:{}", name.as_str()),
        Scope::Release(name) => format!("release:{}", name.as_str()),
    }
}

impl Meaning for Stop {
    fn meaning(&self) -> Vec<String> {
        let lines = Lines::default()
            .with("n", self.n.to_string())
            .with("reason", self.reason.as_str())
            .may("until", self.until.map(instant));
        let level = |level: Option<ServiceLevel>| level.map(code);
        match &self.action {
            StopAction::Restrict(order) => lines
                .with("action", code(order.restriction))
                .with("scope", scope(&order.scope))
                .may("level", level(order.level)),
            StopAction::Lift(order) => {
                let lines = lines
                    .with("action", "lift")
                    .with("scope", scope(&order.scope))
                    .may("level", level(order.level));
                match &order.needs {
                    LiftProof::TwoStaff => lines,
                    LiftProof::Person(proofs) => {
                        lines.list("evidence", proofs.iter().map(super::stops::evidence_text))
                    }
                }
            }
        }
        .0
    }
}

fn chain(names: &str, n: u64, count: u64, head: Hash, prev: Hash) -> Vec<String> {
    Lines::default()
        .with("chain", names)
        .with("n", n.to_string())
        .with("count", count.to_string())
        .with("head", hash(head))
        .with("prev", hash(prev))
        .0
}

impl Meaning for Root {
    fn meaning(&self) -> Vec<String> {
        chain(
            self.chain.as_str(),
            self.n,
            self.count,
            self.head,
            self.prev,
        )
    }
}

impl Meaning for Witness {
    fn meaning(&self) -> Vec<String> {
        chain(
            self.chain.as_str(),
            self.n,
            self.count,
            self.head,
            self.prev,
        )
    }
}

impl Meaning for Session {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("sub", self.subject.write())
            .with("sid", self.session.write())
            .with("role", code(self.role))
            .may("for", self.acting_for.as_ref().map(Word::write))
            .with("cnf", self.bound_to.as_str())
            .with("chan", code(self.channel))
            .with("way", code(self.way))
            .with("at", instant(self.at))
            .0
    }
}

impl Meaning for StaffSession {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("sub", self.subject.write())
            .with("sid", self.session.write())
            .with("cnf", hash(self.key))
            .0
    }
}

impl Meaning for PinProof {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("sub", self.subject.write())
            .with("purpose", code(self.purpose))
            .with("sh", hash(self.signed_hash))
            .with("channel", code(self.channel))
            .with("device", self.device.as_str())
            .with("pin_set", instant(self.set_at))
            .with("pin_way", code(self.set_by))
            .0
    }
}

impl Meaning for UssdInput {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("session", self.session.as_str())
            .with("kind", code(self.kind))
            .with("hash", hash(self.hash))
            .0
    }
}

impl Meaning for Software {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("from", self.from.write())
            .with("to", self.to.write())
            .with("to_name", self.to_name.as_str())
            .with("amount", amount(self.amount))
            .with("currency", self.currency.write())
            .with("reference", self.reference.write())
            .0
    }
}

impl Meaning for StaffKeys {
    fn meaning(&self) -> Vec<String> {
        let keys = self.keys.iter().map(|key| {
            format!(
                "{};{};{};{};{}",
                key.staff().write(),
                base64url(key.credential()),
                base64url(key.public()),
                key.first_day().write(),
                key.last_day().write()
            )
        });
        Lines::default()
            .with("n", self.n.to_string())
            .may("before", self.before.map(hash))
            .list("keys", keys)
            .0
    }
}

impl Meaning for StaffContent {
    fn meaning(&self) -> Vec<String> {
        Lines::default()
            .with("kind", code(self.kind))
            .with("op", self.op.as_str())
            .with("ref", self.reference.as_str())
            .with("digest", hash(self.digest))
            .with("effect", code(self.effect))
            .may("amount", self.amount.map(amount))
            .may("currency", self.currency.as_ref().map(Word::write))
            .may("to", self.to.as_ref().map(proofs::Text::as_str))
            .with("not_before", instant(self.not_before))
            .with("expires", instant(self.expires))
            .0
    }
}

/// The lines of a payload as it is written, read as a plain object. Members must stand in exactly
/// one line each.
pub fn assert_payload_says(payload: &[u8], lines: &[String], name: &str) {
    let mut object = Object::read(payload, 1024 * 1024).unwrap();
    let mut lists: Vec<(String, Vec<String>)> = Vec::new();
    for line in lines {
        let (member, value) = line.split_once('=').unwrap();
        match member.split_once('[') {
            Some((list, _)) => match lists.last_mut().filter(|(name, _)| name == list) {
                Some((_, values)) => values.push(value.to_owned()),
                None => lists.push((list.to_owned(), vec![value.to_owned()])),
            },
            None => assert!(
                object.take(member) == Some(Value::Text(value.to_owned())),
                "{name}: {member}"
            ),
        }
    }
    for (member, values) in lists {
        assert!(
            object.take(&member) == Some(Value::List(values)),
            "{name}: {member}"
        );
    }
    assert!(object.finish().is_ok(), "{name}: a member without a line");
}

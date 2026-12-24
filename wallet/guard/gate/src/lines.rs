// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One payment of a message against its instruction and permit (`GRD-070` to `GRD-072`,
//! `GRD-077`, `PRF-009`).

use proofs::{
    Amount, Asked, Currency, Exit, Hash, Instant, Instruction, Money, Outgoing, PartyId, Permit,
    Permitted, Scope, Statement, Text, Word as _,
};

use crate::reading::{Format, Record, Value};
use crate::register::{Cash, Kind, Operation, Piece, Value as Places};
use crate::{Installation, Part, Proof, Refusal};

const REFUSED: Refusal = Refusal::PermitInvalid;

/// What the finished message asks, as far as it can be read in it.
pub(crate) struct Read {
    connector: Option<Text>,
    op: Option<Text>,
    request_key: Text,
    amount: Amount,
    currency: Currency,
    to: Text,
}

impl Outgoing for Read {
    fn asks(&self) -> Asked<'_> {
        Asked {
            connector: self.connector.as_ref(),
            op: self.op.as_ref(),
            request_key: &self.request_key,
            amount: self.amount,
            currency: &self.currency,
            to: &self.to,
        }
    }
}

/// A statement of another part for this gate, now.
pub(crate) fn open<T: proofs::Single>(
    installation: &Installation,
    from: &Part,
    text: &str,
    now: Instant,
) -> Option<Statement<proofs::Checked<T>>> {
    let expected = proofs::Expected {
        issuer: &from.identity,
        audience: &installation.identity,
        cell: &installation.cell,
        env: installation.env,
        now,
        tolerance: installation.tolerance,
    };
    let received = Statement::received(text.to_owned());
    let unused = received.verify::<T>(&expected, &from.keys).ok()?;
    let entry = unused.entry();
    // The register of this gate is the database, which takes the permit before anything is sent.
    unused.use_once(entry.entered()).ok()
}

/// Whether this message carries money: each of its payments then needs a permit.
pub(crate) fn carries_money(operation: &Operation, records: &[Record]) -> Result<bool, Refusal> {
    match &operation.kind {
        Kind::Value(_) => Ok(true),
        Kind::Enquiry => Ok(false),
        Kind::Text(cash) => {
            let [record] = records else {
                return Err(Refusal::Message);
            };
            let sender = text(record, &cash.sender)?;
            // Only the exact name, or one that is registered; a look-alike is neither.
            if sender == cash.name {
                Ok(true)
            } else if cash.others.iter().any(|one| one == sender) {
                Ok(false)
            } else {
                Err(Refusal::Message)
            }
        }
    }
}

fn text<'a>(record: &'a Record, place: &str) -> Result<&'a str, Refusal> {
    match record.get(place) {
        Some(Value::Text(text)) => Ok(text),
        _ => Err(Refusal::Message),
    }
}

/// The one written form of an amount.
fn written(amount: Amount, currency: &Currency, decimals: bool) -> Option<String> {
    let money = Money::of(amount, currency).ok()?;
    if !decimals {
        return Some(amount.minor_units().to_string());
    }
    money
        .write()
        .split_once(' ')
        .map(|(number, _)| number.to_owned())
}

/// One payment with its instruction and permit, or the refusal.
pub(crate) fn line(
    installation: &Installation,
    operation: &Operation,
    record: &Record,
    proof: &Proof,
    now: Instant,
) -> Result<Permitted<Read>, Refusal> {
    let instruction: Statement<proofs::Checked<Instruction>> =
        open(installation, &installation.engine, &proof.instruction, now).ok_or(REFUSED)?;
    let permit: Statement<proofs::Checked<Permit>> =
        open(installation, &installation.guard, &proof.permit, now).ok_or(REFUSED)?;
    let wanted = instruction.body();
    let read = match &operation.kind {
        Kind::Value(places) => value(installation, operation, places, record, wanted)?,
        Kind::Text(cash) => hand_over(installation, cash, record, wanted)?,
        Kind::Enquiry => return Err(REFUSED),
    };
    Permitted::check(read, instruction, permit, now).map_err(|_| REFUSED)
}

fn value(
    installation: &Installation,
    operation: &Operation,
    places: &Places,
    record: &Record,
    wanted: &Instruction,
) -> Result<Read, Refusal> {
    let currency = Currency::read(text(record, &places.currency)?).map_err(|_| REFUSED)?;
    let mut expected = written(wanted.amount, &currency, places.decimals).ok_or(REFUSED)?;
    if let Format::Fixed(fields) = &operation.format {
        let field = fields.iter().find(|one| one.name == places.amount);
        let width = field.ok_or(Refusal::Message)?.width;
        expected = format!("{expected:0>width$}");
    }
    let found = match record.get(&places.amount) {
        Some(Value::Number(number)) if places.number => number,
        Some(Value::Text(text)) if !places.number => text,
        _ => return Err(Refusal::Message),
    };
    if *found != expected {
        return Err(REFUSED);
    }
    let mut to = String::new();
    for piece in &places.destination {
        to.push_str(match piece {
            Piece::Literal(literal) => literal,
            // A separator inside a part would move the border to the next one.
            Piece::At(place) => Some(text(record, place)?)
                .filter(|part| !part.contains(':'))
                .ok_or(Refusal::Message)?,
        });
    }
    Ok(Read {
        connector: Some(installation.system.clone()),
        op: Some(operation.name.clone()),
        request_key: Text::read(text(record, &places.reference)?).map_err(|_| REFUSED)?,
        amount: wanted.amount,
        currency,
        to: Text::read(&to).map_err(|_| REFUSED)?,
    })
}

/// The text for cash is the registered one with amount and reference of the instruction, and
/// nothing else.
fn hand_over(
    installation: &Installation,
    cash: &Cash,
    record: &Record,
    wanted: &Instruction,
) -> Result<Read, Refusal> {
    let other = wanted
        .connector
        .as_ref()
        .is_some_and(|one| *one != installation.system);
    let amount = written(wanted.amount, &wanted.currency, true).ok_or(REFUSED)?;
    let expected = cash
        .template
        .replace("{amount}", &amount)
        .replace("{currency}", &wanted.currency.write())
        .replace("{reference}", wanted.request_key.as_str());
    if wanted.exit != Exit::Cash || other || text(record, &cash.text)? != expected {
        return Err(REFUSED);
    }
    Ok(Read {
        connector: wanted.connector.clone(),
        op: wanted.op.clone(),
        request_key: wanted.request_key.clone(),
        amount: wanted.amount,
        currency: wanted.currency.clone(),
        to: wanted.to.clone(),
    })
}

/// What the database takes for the payments of one message.
#[derive(Default)]
pub(crate) struct Taken {
    pub(crate) permits: Vec<String>,
    pub(crate) hashes: Vec<Vec<u8>>,
    pub(crate) instructions: Vec<Vec<u8>>,
    pub(crate) keys: Vec<String>,
    pub(crate) amounts: Vec<i64>,
    pub(crate) currencies: Vec<String>,
    pub(crate) scopes: Vec<String>,
    /// When the oldest of the permits was made.
    pub(crate) made: Option<Instant>,
}

impl Taken {
    /// With the scopes that every request lies in.
    pub(crate) fn new(installation: &Installation) -> Self {
        let scopes = [
            Scope::Cell,
            Scope::Connector(installation.system.clone()),
            Scope::Part(installation.connector_part.clone()),
        ];
        Self {
            scopes: scopes.iter().map(proofs::Word::write).collect(),
            ..Self::default()
        }
    }

    pub(crate) fn add(&mut self, line: &Permitted<Read>) -> Result<(), Refusal> {
        let (permit, wanted) = (line.permit(), line.instruction().body());
        self.permits.push(permit.common().jti.as_str().to_owned());
        self.hashes.push(hash(permit.hash()));
        self.instructions.push(hash(line.instruction().hash()));
        self.keys.push(wanted.request_key.as_str().to_owned());
        let amount = i64::try_from(wanted.amount.minor_units()).map_err(|_| REFUSED)?;
        self.amounts.push(amount);
        self.currencies.push(wanted.currency.write());
        let party = PartyId::read(&wanted.payer.write()).ok().map(Scope::Party);
        let named = [
            Some(Scope::Exit(wanted.exit)),
            Some(Scope::Account(wanted.from.clone())),
            party,
        ];
        self.scopes
            .extend(named.into_iter().flatten().map(|one| one.write()));
        let made = permit.common().iat;
        self.made = Some(self.made.map_or(made, |one| one.min(made)));
        Ok(())
    }
}

fn hash(value: Hash) -> Vec<u8> {
    value.as_bytes().to_vec()
}

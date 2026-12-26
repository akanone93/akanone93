// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored classification as the interface shows it.

use kit_contract::{Code, Token, UuidText};
use kit_ids::CalendarDate;
use kit_money::{Currency, Money};

use crate::{Fault, InsightDirection, InsightEntry, InsightPart, InsightSource};

/// Entry, category, source, currency, amount, direction, day, kind, receiver, version, state.
pub(crate) type Row = (
    String,
    String,
    String,
    String,
    i64,
    String,
    String,
    String,
    Option<String>,
    i64,
    i16,
);

/// Entry, category and amount of a part.
pub(crate) type PartRow = (String, String, i64);

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

pub(crate) fn day(text: &str) -> Result<CalendarDate, Fault> {
    CalendarDate::parse(text).map_err(|_| Fault::Damaged("day"))
}

pub(crate) fn money(currency: &str, minor: i64) -> Result<Money, Fault> {
    let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, minor))
}

pub(crate) fn direction(text: &str) -> Result<InsightDirection, Fault> {
    match text {
        "in" => Ok(InsightDirection::In),
        "out" => Ok(InsightDirection::Out),
        _ => Err(Fault::Damaged("direction")),
    }
}

pub(crate) fn token(text: &str) -> Result<Token, Fault> {
    Token::parse(text).map_err(|_| Fault::Damaged("receiver"))
}

fn source(text: &str) -> Result<InsightSource, Fault> {
    Ok(match text {
        "type" => InsightSource::Type,
        "merchant_category" => InsightSource::MerchantCategory,
        "biller_kind" => InsightSource::BillerKind,
        "payee" => InsightSource::Payee,
        "words" => InsightSource::Words,
        "customer" => InsightSource::Customer,
        "default" => InsightSource::Default,
        _ => return Err(Fault::Damaged("source")),
    })
}

pub(crate) fn view(row: &Row, parts: &[PartRow]) -> Result<InsightEntry, Fault> {
    let (id, category, from, currency, amount, way, booked, kind, receiver, etag, _) = row;
    let parts = parts.iter().filter(|part| part.0 == *id).map(|part| {
        Ok::<_, Fault>(InsightPart {
            category: code(&part.1)?,
            amount: money(currency, part.2)?,
        })
    });
    Ok(InsightEntry {
        entry_id: UuidText::parse(id).map_err(|_| Fault::Damaged("entry"))?,
        category: code(category)?,
        source: source(from)?,
        amount: money(currency, *amount)?,
        direction: direction(way)?,
        booked_on: day(booked)?,
        excluded: matches!(kind.as_str(), "own" | "undo"),
        parts: parts.collect::<Result<_, _>>()?,
        etag: code(&etag.to_string())?,
        receiver_key: receiver.as_deref().map(token).transpose()?,
    })
}

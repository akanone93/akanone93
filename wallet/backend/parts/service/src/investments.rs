// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a custodian or broker outside holds for a person, for display only (`investments`,
//! connector-types §20). The custodian gets a name that no other system knows, never the number
//! of the party. A list that cannot be read completely is none: nobody is shown a part of what
//! is held as the whole. Papers of the custodian are not passed on, because nobody keeps them.

use jiff::civil::Date;
use kit_program::ask::NotDone;
use savings::{Holding, HoldingTransaction};
use serde_json::{Value, json};
use standing::House;

use crate::billers::{money, rows};
use crate::net::{Kind, Net, text, unread};

/// A person holds no more pages than these.
const PAGES: usize = 20;
/// So far back transactions are asked for.
const YEARS: i64 = 2;
/// A quantity or price has at most so many characters.
const LONGEST: usize = 30;

/// A decimal number as it is written, without a sign for what is held.
fn decimal(value: &Value, name: &str) -> Option<String> {
    let found = text(value, name)?;
    let (whole, part) = found.split_once('.').unwrap_or((&found, "0"));
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    (found.len() <= LONGEST && digits(whole) && digits(part)).then_some(found)
}

fn amount(value: &Value, name: &str) -> Option<kit_money::Money> {
    money(value, name).ok()?
}

fn holding(value: &Value, provider: &str, house: &House) -> Option<Holding> {
    // Without the moment of the price its age could not be shown.
    let priced = kit_ids::Instant::parse(&text(value, "priced_at")?).ok()?;
    Some(Holding {
        provider: provider.to_owned(),
        instrument: text(value, "instrument")?,
        quantity: decimal(value, "units")?,
        value: amount(value, "value")?,
        value_date: house.now(priced).0.to_string().parse().ok()?,
        source: provider.to_owned(),
        documents: Vec::new(),
    })
}

fn transaction(value: &Value, provider: &str) -> Option<HoldingTransaction> {
    let kind = text(value, "kind")?;
    let known = ["buy", "sell", "income", "fee"].contains(&kind.as_str());
    Some(HoldingTransaction {
        provider: provider.to_owned(),
        instrument: text(value, "instrument")?,
        kind: known.then_some(kind)?,
        traded_on: text(value, "traded_on")?.parse().ok()?,
        quantity: decimal(value, "units")?,
        amount: amount(value, "amount")?,
        documents: Vec::new(),
    })
}

/// Every row of a list about one party, each read whole.
async fn all<T: Send>(
    net: &Net,
    party: &str,
    (operation, list): (&str, &str),
    span: Option<(Date, Date)>,
    read: impl Fn(&Value, &str) -> Option<T> + Send,
) -> Result<Vec<T>, NotDone> {
    // An institution without a custodian shows no investments.
    let Some(provider) = net.connector(Kind::Investments) else {
        return Ok(Vec::new());
    };
    let customer = net.pseudonym(provider, party).ok_or(NotDone::NotSent)?;
    let mut content = json!({"customer_ref": customer, "page": {"page_size": 100}});
    if let (Some((from, to)), Some(fields)) = (span, content.as_object_mut()) {
        fields.insert("from".to_owned(), from.to_string().into());
        fields.insert("to".to_owned(), to.to_string().into());
    }
    let mut found = Vec::new();
    for _ in 0..PAGES {
        let answer = net.enquire(Kind::Investments, operation, "enquiry", &content);
        // The custodian does not know the person.
        let Some(answer) = answer.await? else {
            return Ok(Vec::new());
        };
        for row in rows(&answer, list).ok_or_else(unread)? {
            found.push(read(row, provider).ok_or_else(unread)?);
        }
        let page = answer.get("page");
        let Some(token) = page.and_then(|page| text(page, "next_page_token")) else {
            return Ok(found);
        };
        let page = content.get_mut("page").ok_or_else(unread)?;
        *page = json!({"page_size": 100, "page_token": token});
    }
    Err(unread())
}

/// What the custodian holds for this party.
pub(crate) async fn holdings(
    net: &Net,
    house: &House,
    party: &str,
) -> Result<Vec<Holding>, NotDone> {
    let read = |row: &Value, provider: &str| holding(row, provider, house);
    all(net, party, ("ListHoldings", "holdings"), None, read).await
}

/// What was traded for this party in the last years, newest first.
pub(crate) async fn transactions(
    net: &Net,
    today: Date,
    party: &str,
) -> Result<Vec<HoldingTransaction>, NotDone> {
    let from = today.checked_sub(jiff::Span::new().years(YEARS));
    let span = Some((from.map_err(|_| unread())?, today));
    let list = ("ListTransactions", "entries");
    let mut found = all(net, party, list, span, transaction).await?;
    found.sort_by_key(|one| core::cmp::Reverse(one.traded_on));
    Ok(found)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop")]

    use super::*;

    // Verifies: SAV-066, CNX-021.
    #[test]
    fn a_transaction_is_read_whole_or_not_at_all() {
        let row = json!({"entry_ref": "e", "traded_on": "2026-12-01", "settled_on": "2026-12-03",
            "kind": "buy", "instrument": "FUND-A", "units": "12.5", "unit_price": "4.00",
            "amount": {"currency_code": "USD", "minor_units": "5000"}, "documents": []});
        let read = transaction(&row, "broker").unwrap();
        assert_eq!(
            (read.quantity.as_str(), read.kind.as_str()),
            ("12.5", "buy")
        );
        assert_eq!(read.amount.minor_units(), 5_000);
        for (name, wrong) in [
            ("kind", json!("gift")),
            ("units", json!("-1")),
            ("units", json!("1e9")),
            ("units", json!(".5")),
            ("units", json!("1.")),
            (
                "amount",
                json!({"currency_code": "USD", "minor_units": "050"}),
            ),
            ("amount", Value::Null),
            ("traded_on", json!("2026-13-01")),
        ] {
            let mut row = row.clone();
            *row.get_mut(name).unwrap() = wrong.clone();
            assert!(transaction(&row, "broker").is_none(), "{name} {wrong}");
        }
    }
}

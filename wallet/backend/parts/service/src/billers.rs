// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The billers outside: their catalogue, and what they say about a reference and a bill. The
//! content is that of the connector type `biller`; what cannot be read is no answer.

use std::sync::{Mutex, PoisonError};

use kit_contract::{Value, Wire as _};
use kit_ids::Instant;
use kit_money::{Currency, Money};
use kit_program::ask::NotDone;
use payments::{Bill, BillFound, Holder, ImportedBiller, ImportedProduct, Operator, PaymentBiller};
use serde_json::json;

use crate::net::{Kind, Net, text, unread};

/// How long the biller that names operators is used before it is looked up again, in
/// milliseconds.
const FRESH: i64 = 3_600_000;
/// The most pages of a catalogue. A longer one is no answer.
const PAGES: usize = 100;
/// The place of an ID that `payments` gives.
const NO_ID: &str = "bil_01jv000000e00800000000000a";

/// The language of the institution and its main currency.
type Speaks<'a> = (&'a str, Currency);

/// A row that cannot be read.
pub(crate) struct Unread;

pub(crate) type Read<T> = Result<T, Unread>;

fn flag(value: &Value, name: &str) -> bool {
    value.get(name).and_then(Value::as_bool) == Some(true)
}

/// An amount as a connector writes it; nothing where there is none.
pub(crate) fn money(value: &Value, name: &str) -> Read<Option<Money>> {
    let found = match value.get(name) {
        None | Some(Value::Null) => return Ok(None),
        Some(found) => found,
    };
    let amount = || {
        let units = text(found, "minor_units")?;
        let units: i64 = units
            .parse()
            .ok()
            .filter(|n: &i64| n.to_string() == units)?;
        let currency = Currency::parse(&text(found, "currency_code")?).ok()?;
        Some(Money::new(currency, units))
    };
    amount().map(Some).ok_or(Unread)
}

pub(crate) fn rows<'a>(value: &'a Value, name: &str) -> Option<&'a Vec<Value>> {
    value.get(name)?.as_array()
}

/// A word of the connector as the interface of `payments` writes it.
fn word(prefix: &str, value: &Value, name: &str) -> Option<String> {
    Some(format!(
        "{prefix}_{}",
        text(value, name)?.to_ascii_uppercase()
    ))
}

/// A list of texts of one, in the language in which the institution speaks.
fn said(language: &str, text: &str) -> Value {
    json!([{"language": language, "text": text}])
}

fn field(row: &Value, language: &str) -> Option<Value> {
    let prefixes = rows(row, "prefixes").map_or(&[][..], Vec::as_slice);
    let mut field = json!({
        "key": text(row, "key")?,
        "labels": said(language, &text(row, "label")?),
        "type": word("PAYMENT_FIELD_TYPE", row, "type")?,
        "minLength": row.get("min_length")?,
        "maxLength": row.get("max_length")?,
        "checkRule": word("PAYMENT_CHECK_RULE", row, "check_rule")?,
        "choices": row.get("choices").cloned().unwrap_or_else(|| json!([])),
        "identifies": flag(row, "identifies"),
    });
    match prefixes {
        [] => {}
        [one] => {
            field
                .as_object_mut()?
                .insert("prefix".to_owned(), one.clone());
        }
        // `payments` knows one beginning. With several the biller itself has to say no.
        _ => {
            let rule = json!("PAYMENT_CHECK_RULE_NONE");
            field.as_object_mut()?.insert("checkRule".to_owned(), rule);
        }
    }
    Some(field)
}

/// A biller of the list.
fn biller(row: &Value, (language, main): Speaks<'_>) -> Option<ImportedBiller> {
    let fields = rows(row, "fields")?.iter();
    let fields = fields
        .map(|one| field(one, language))
        .collect::<Option<Vec<_>>>()?;
    let (minimum, maximum) = (money(row, "minimum").ok()?, money(row, "maximum").ok()?);
    let currency = minimum.or(maximum).map_or(main, Money::currency);
    let mut rule = json!({
        "kind": word("PAYMENT_AMOUNT_RULE_KIND", row, "amount_rule")?,
        "partialAllowed": flag(row, "partial_allowed"),
        "overpayAllowed": flag(row, "overpay_allowed"),
    });
    for (name, amount) in [("minimum", minimum), ("maximum", maximum)] {
        if let Some(amount) = amount {
            rule.as_object_mut()?
                .insert(name.to_owned(), amount.write());
        }
    }
    let state = match text(row, "state")?.as_str() {
        "open" => "PAYMENT_BILLER_STATE_ACTIVE",
        "closed" => "PAYMENT_BILLER_STATE_STOPPED",
        _ => return None,
    };
    let regions = rows(row, "regions").map_or(&[][..], Vec::as_slice);
    let region = match regions {
        [one] => one.as_str()?,
        _ => "all",
    };
    let shown = json!({
        "billerId": NO_ID,
        "source": "PAYMENT_BILLER_SOURCE_CONNECTOR",
        "kind": word("PAYMENT_KIND", row, "kind")?,
        "names": said(language, &text(row, "name")?),
        "category": text(row, "category")?,
        "region": region,
        "state": state,
        "amountRule": rule,
        "fields": fields,
        "readsBill": flag(row, "reads_bill"),
        "returnsToken": flag(row, "returns_token"),
        "returnsOfficialReceipt": flag(row, "returns_official_receipt"),
        "nameCheck": flag(row, "name_check"),
    });
    Some(ImportedBiller {
        external_code: text(row, "biller_code")?,
        fee_rule_ref: None,
        currency,
        shown: PaymentBiller::accept(shown).ok()?,
    })
}

/// A product with a price of its own; one whose amount is free is no fixed item.
fn product(row: &Value, biller: &str, language: &str) -> Read<Option<ImportedProduct>> {
    let Some(price) = money(row, "price")? else {
        return Ok(None);
    };
    Ok(Some(ImportedProduct {
        biller_code: biller.to_owned(),
        product_id: text(row, "product_code").ok_or(Unread)?,
        names: vec![(language.to_owned(), text(row, "name").ok_or(Unread)?)],
        price,
        validity: text(row, "valid_for"),
    }))
}

/// The entered values, which `payments` keeps as one line `key=value` for each.
fn values(reference: &str) -> Option<Vec<Value>> {
    let value = |line: &str| {
        let (key, value) = line.split_once('=')?;
        Some(json!({"key": key, "value": value}))
    };
    reference.lines().map(value).collect()
}

fn holder(answer: &Value, reference: &str) -> Read<Option<Holder>> {
    let valid = answer.get("valid").and_then(Value::as_bool).ok_or(Unread)?;
    Ok(valid.then(|| Holder {
        reference: reference.to_owned(),
        name: text(answer, "holder_name"),
    }))
}

/// The oldest of the open bills: who pays one after the other pays this one first.
fn bill(answer: &Value, reference: &str) -> Option<BillFound> {
    let mut open = Vec::new();
    for row in rows(answer, "bills")? {
        let due = match text(row, "state")?.as_str() {
            "open" | "overdue" => text(row, "due_on"),
            "paid" => continue,
            _ => return None,
        };
        open.push(Bill {
            reference: reference.to_owned(),
            bill_no: Some(text(row, "bill_ref")?),
            amount_due: money(row, "amount_due").ok()??,
            due_date: due,
        });
    }
    let first = open.into_iter().min_by(|one, other| {
        let order = |bill: &Bill| (bill.due_date.is_none(), bill.due_date.clone());
        order(one).cmp(&order(other))
    });
    Some(first.map_or(BillFound::NothingDue, BillFound::Due))
}

/// The billers of one connector.
#[derive(Default)]
pub(crate) struct Outdoors {
    /// The biller that names the operator of a number, with the field that takes the number.
    operators: Mutex<Option<(Instant, (String, String))>>,
}

impl Outdoors {
    async fn ask(net: &Net, operation: &str, content: &Value) -> Result<Option<Value>, NotDone> {
        let purpose = if operation == "ValidateReference" {
            "name_check"
        } else {
            "enquiry"
        };
        net.enquire(Kind::Biller, operation, purpose, content).await
    }

    /// Every row of the list. A list that did not come whole is none.
    async fn all(net: &Net) -> Result<Vec<Value>, NotDone> {
        let mut found = Vec::new();
        let mut content = json!({"page": {"page_size": 100}});
        for _ in 0..PAGES {
            let answer = Self::ask(net, "ListBillers", &content)
                .await?
                .ok_or_else(unread)?;
            found.extend(rows(&answer, "billers").ok_or_else(unread)?.iter().cloned());
            let token = answer
                .get("page")
                .and_then(|page| text(page, "next_page_token"));
            let Some(token) = token else {
                return Ok(found);
            };
            content = json!({"page": {"page_size": 100, "page_token": token}});
        }
        Err(unread())
    }

    pub(crate) async fn list(
        net: &Net,
        speaks: Speaks<'_>,
    ) -> Result<Vec<ImportedBiller>, NotDone> {
        let all = Self::all(net).await?;
        let read = all
            .iter()
            .map(|row| biller(row, speaks))
            .collect::<Option<_>>();
        read.ok_or_else(unread)
    }

    /// The fixed items of every biller that sells some.
    pub(crate) async fn products(
        net: &Net,
        language: &str,
    ) -> Result<Vec<ImportedProduct>, NotDone> {
        let mut found = Vec::new();
        for row in Self::all(net).await? {
            let kind = text(&row, "kind").ok_or_else(unread)?;
            if kind == "bill" {
                continue;
            }
            let code = text(&row, "biller_code").ok_or_else(unread)?;
            let content = json!({"biller_code": code, "values": []});
            let Some(answer) = Self::ask(net, "ListProducts", &content).await? else {
                continue;
            };
            for row in rows(&answer, "products").ok_or_else(unread)? {
                let read = product(row, &code, language);
                found.extend(read.map_err(|_| unread())?);
            }
        }
        Ok(found)
    }

    pub(crate) async fn holder(
        net: &Net,
        biller: &str,
        reference: &str,
    ) -> Result<Option<Holder>, NotDone> {
        let values = values(reference).ok_or(NotDone::NotSent)?;
        let content = json!({"biller_code": biller, "values": values});
        match Self::ask(net, "ValidateReference", &content).await? {
            None => Ok(None),
            Some(answer) => holder(&answer, reference).map_err(|_| unread()),
        }
    }

    pub(crate) async fn bill(
        net: &Net,
        biller: &str,
        reference: &str,
    ) -> Result<BillFound, NotDone> {
        let values = values(reference).ok_or(NotDone::NotSent)?;
        let content = json!({"biller_code": biller, "values": values});
        match Self::ask(net, "GetBill", &content).await? {
            None => Ok(BillFound::Unknown),
            Some(answer) => bill(&answer, reference).ok_or_else(unread),
        }
    }

    fn kept(&self, now: Instant) -> Option<(String, String)> {
        let kept = self
            .operators
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (read, found) = kept.as_ref()?;
        let age = now.unix_millis().checked_sub(read.unix_millis())?;
        (0..FRESH).contains(&age).then(|| found.clone())
    }

    /// The operator that serves a number, as the connector says it: never from the number itself.
    pub(crate) async fn operator(
        &self,
        net: &Net,
        number: &str,
        now: Instant,
    ) -> Result<Option<Operator>, NotDone> {
        let (biller, key) = if let Some(kept) = self.kept(now) {
            kept
        } else {
            let all = Self::all(net).await?;
            let found = all.iter().find_map(|row| {
                let airtime = text(row, "kind")? == "airtime" && text(row, "state")? == "open";
                let field = rows(row, "fields")?
                    .iter()
                    .find(|one| flag(one, "identifies"))?;
                airtime.then_some((text(row, "biller_code")?, text(field, "key")?))
            });
            let Some(found) = found else {
                return Ok(None);
            };
            let mut kept = self
                .operators
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            *kept = Some((now, found.clone()));
            found
        };
        let values = json!([{"key": key, "value": number}]);
        let content = json!({"biller_code": biller, "values": values});
        let Some(answer) = Self::ask(net, "ValidateReference", &content).await? else {
            return Ok(None);
        };
        if !answer
            .get("valid")
            .and_then(Value::as_bool)
            .ok_or_else(unread)?
        {
            return Ok(None);
        }
        Ok(text(&answer, "operator_code").map(|code| Operator {
            number: number.to_owned(),
            code,
        }))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    use payments::{PaymentBillerSource, PaymentCheckRule, check_biller};

    use super::*;

    fn speaks() -> Speaks<'static> {
        ("en", Currency::parse("ETB").unwrap())
    }

    fn listed() -> Value {
        json!({
            "biller_code": "power-1", "name": "Power", "kind": "prepaid",
            "category": "electricity", "regions": ["north", "south"], "amount_rule": "range",
            "minimum": {"currency_code": "ETB", "minor_units": "100"}, "state": "open",
            "returns_token": true, "fields": [{
                "key": "meter", "label": "Meter", "type": "digits", "min_length": 8,
                "max_length": 11, "check_rule": "prefix", "prefixes": ["04"], "identifies": true,
            }],
        })
    }

    // Verifies: PMT-001, PMT-003 (C).
    #[test]
    fn a_biller_of_the_connector_is_one_of_the_catalogue() {
        let read = biller(&listed(), speaks()).unwrap();
        let source = PaymentBillerSource::Connector;
        assert_eq!(check_biller(&read, source, &[]), Ok(()));
        assert_eq!(read.shown.region.as_str(), "all");
        assert!(read.shown.returns_token && !read.shown.reads_bill);
        let field = read.shown.fields.first().unwrap();
        assert_eq!(field.check_rule, PaymentCheckRule::Prefix);
        assert_eq!(field.prefix.as_ref().unwrap().as_str(), "04");
        // Several beginnings are no rule of ours, and a word that nobody knows spoils the row.
        let mut several = listed();
        *several.pointer_mut("/fields/0/prefixes").unwrap() = json!(["04", "05"]);
        let several = biller(&several, speaks()).unwrap();
        let rule = several.shown.fields.first().unwrap().check_rule;
        assert_eq!(rule, PaymentCheckRule::None);
        for (place, wrong) in [
            ("/kind", json!("loan")),
            ("/state", json!("maybe")),
            (
                "/minimum",
                json!({"currency_code": "ETB", "minor_units": "1.5"}),
            ),
            ("/fields/0/type", json!("picture")),
            ("/fields", Value::Null),
        ] {
            let mut row = listed();
            *row.pointer_mut(place).unwrap() = wrong;
            assert!(biller(&row, speaks()).is_none(), "{place}");
        }
    }

    // Verifies: PMT-012 (C).
    #[test]
    fn the_oldest_open_bill_is_read_and_a_paid_one_is_none() {
        let row = |number: &str, state: &str, due: &str| {
            json!({"bill_ref": number, "state": state, "due_on": due,
                "amount_due": {"currency_code": "ETB", "minor_units": "500"}})
        };
        let rows = [
            row("3", "open", "2026-05-01"),
            row("2", "overdue", "2026-03-01"),
            row("1", "paid", "2026-01-01"),
        ];
        let found = match bill(&json!({"bills": rows}), "meter=1") {
            Some(BillFound::Due(found)) => Some((found.bill_no, found.reference)),
            _ => None,
        };
        assert_eq!(found, Some((Some("2".to_owned()), "meter=1".to_owned())));
        let paid = json!({"bills": [row("1", "paid", "2026-01-01")]});
        assert!(matches!(bill(&paid, "x"), Some(BillFound::NothingDue)));
        for unread in [
            json!({}),
            json!({"bills": [row("1", "lost", "2026-01-01")]}),
        ] {
            assert!(bill(&unread, "x").is_none());
        }
    }

    // Verifies: PMT-011 (C).
    #[test]
    fn a_reference_goes_out_by_its_fields_and_only_a_clear_yes_counts() {
        let sent = values("meter=04123\ndistrict=a=b").unwrap();
        let expected = json!([{"key": "meter", "value": "04123"},
            {"key": "district", "value": "a=b"}]);
        assert_eq!(Value::Array(sent), expected);
        assert!(values("04123").is_none());
        let known = holder(&json!({"valid": true, "holder_name": "A B"}), "m=1");
        assert_eq!(known.ok().flatten().unwrap().name.as_deref(), Some("A B"));
        assert!(matches!(holder(&json!({"valid": false}), "m=1"), Ok(None)));
        assert!(holder(&json!({"valid": "yes"}), "m=1").is_err());
    }
}

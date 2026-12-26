// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database says of a file, and how checked lines go into it.

use std::collections::BTreeMap;

use kit_db::Tx;
use kit_ids::{PartyId, WalletId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::file_csv::Sheet;
use crate::file_ports::RawLine;
use crate::file_upload::hex;
use crate::module::said;
use crate::orders::parsed;
use crate::queries::{FileHead, FileItems};
use crate::{BusinessError, BusinessNameCheck, Container, Fault, Item, Payee};

/// What the module knows of a file.
pub(crate) struct Head(pub(crate) Value);

impl Head {
    pub(crate) fn word(&self, key: &str) -> &str {
        said(&self.0, key)
    }

    pub(crate) fn number(&self, key: &str) -> i64 {
        self.0.get(key).and_then(Value::as_i64).unwrap_or_default()
    }

    pub(crate) fn money(&self, key: &str) -> Result<Money, Fault> {
        let currency = Currency::parse(self.word("currency"));
        let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
        Ok(Money::new(currency, self.number(key)))
    }

    /// The service of §2.3 whose rights the file needs.
    pub(crate) fn service(&self) -> &'static str {
        if self.word("kind") == "salaries" {
            "salary"
        } else {
            "files"
        }
    }

    pub(crate) fn wallet(&self) -> Result<WalletId, Fault> {
        WalletId::parse(self.word("wallet")).map_err(|_| Fault::Damaged("wallet"))
    }

    pub(crate) fn organisation(&self) -> Result<PartyId, Fault> {
        PartyId::parse(self.word("organisation")).map_err(|_| Fault::Damaged("party"))
    }
}

/// The file of this ID, of this account if one is named.
pub(crate) async fn head(
    tx: &mut Tx<'_>,
    file: &str,
    account: Option<&str>,
) -> Result<Head, Fault> {
    let row = tx.optional::<FileHead>((file, account)).await?;
    let text = row.and_then(|row| row.0).ok_or(Fault::not_found())?;
    parsed(&text).map(Head)
}

/// The lines that are paid, as one container.
pub(crate) async fn container(
    tx: &mut Tx<'_>,
    file: &str,
    head: &Head,
) -> Result<Container, Fault> {
    let total = head.money("total")?;
    let neutral_text = head.service() == "salary";
    let row = tx.optional::<FileItems>((file,)).await?;
    let all = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
    let items = all.as_array().ok_or(Fault::Damaged("answer"))?.iter();
    let items = items.map(|one| {
        let amount = one.get("amount").and_then(Value::as_i64);
        let number = one.get("row").and_then(Value::as_u64);
        Ok(Item {
            row: number
                .and_then(|n| u32::try_from(n).ok())
                .ok_or(Fault::Damaged("row"))?,
            target: said(one, "target").to_owned(),
            amount: Money::new(total.currency(), amount.ok_or(Fault::Damaged("amount"))?),
            reference_ref: one
                .get("reference")
                .and_then(Value::as_str)
                .filter(|_| !neutral_text)
                .map(str::to_owned),
        })
    });
    Ok(Container {
        file_id: file.to_owned(),
        wallet: head.wallet()?,
        total,
        items: items.collect::<Result<_, Fault>>()?,
        neutral_text,
    })
}

/// A file that no check reads any more says why.
pub(crate) fn closed(head: &Head) -> Fault {
    match head.word("reason") {
        "WLT-2161" => BusinessError::FileUnsafe.into(),
        "WLT-2162" => {
            let rows = head.0.get("fault_rows").and_then(Value::as_array);
            let rows = rows.into_iter().flatten().filter_map(Value::as_u64);
            let rows = rows.filter_map(|row| u32::try_from(row).ok()).collect();
            BusinessError::FileUnreadable { rows }.into()
        }
        "WLT-2165" => BusinessError::FileNotCovered.into(),
        _ => BusinessError::OrderNotOpen.into(),
    }
}

/// Lines as the database takes them. No answer of the name check is never `good`.
pub(crate) fn marked(sheet: &Sheet, payees: &[Payee]) -> Vec<Value> {
    // Looked up by row: a file has many lines. Of two answers for one row the first counts.
    let found: BTreeMap<u32, &Payee> = payees.iter().rev().map(|p| (p.row, p)).collect();
    let lines = sheet.lines.iter();
    let line = |l: &RawLine| mark(l.row, l.amount, found.get(&l.row).copied(), None);
    lines.map(line).collect()
}

/// One line with what the checks found. A reference that is given stays.
pub(crate) fn mark(
    row: u32,
    amount: Option<Money>,
    found: Option<&Payee>,
    reference: Option<&str>,
) -> Value {
    let mut codes = Vec::new();
    let name = found.map_or(BusinessNameCheck::NotAvailable, |p| p.name_check);
    match name {
        BusinessNameCheck::Match => {}
        BusinessNameCheck::Close | BusinessNameCheck::NoMatch => codes.push("name_mismatch"),
        BusinessNameCheck::NotAvailable => codes.push("name_unavailable"),
    }
    let target = found.and_then(|p| p.target.as_deref());
    let no_wallet = found.is_some_and(|p| p.no_wallet);
    if target.is_none() || no_wallet {
        codes.push("account_invalid");
    }
    if amount.is_none() {
        codes.push("amount_invalid");
    }
    let over = found.is_some_and(|p| p.over_limit);
    if over {
        codes.push("limit");
    }
    if found.is_some_and(|p| p.paid_recently) {
        codes.push("paid_recently");
    }
    json!({ "row_no": row, "target_id": target,
        "masked": found.and_then(|p| p.masked.as_ref()).map(kit_contract::Masked::as_str),
        "target_hash": found.and_then(|p| p.hash).map(|h| hex(&h)),
        "amount_minor": amount.map(Money::minor_units),
        "reference_ref": reference.or_else(|| found.and_then(|p| p.reference_ref.as_deref())),
        "codes": codes, "faulty": over || no_wallet })
}

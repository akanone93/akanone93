// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements of an account as facts: `camt.053` here, MT940 beside it.

use kit_money::Money;

use crate::units::{day, plain};
use crate::xml::{FILE_ELEMENTS, Node, document};
use crate::{FILE_BYTES, FormatFault};

/// Which way an entry goes, seen from the owner of the account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Money came.
    Credit,
    /// Money went.
    Debit,
}

/// One booked entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Which way.
    pub side: Side,
    /// How much; never negative.
    pub amount: Money,
    /// Whether it takes back an earlier entry; `side` is already that of this entry.
    pub reversal: bool,
    /// The day of the booking.
    pub booked_on: String,
    /// The day from which it counts.
    pub value_date: String,
    /// The references that we gave, one for each payment inside.
    pub references: Vec<String>,
    /// The reference of the bank.
    pub external: Option<String>,
    /// Code of the kind of booking, as received.
    pub code: Option<String>,
}

/// One statement whose sums are right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// Its name at the bank.
    pub id: String,
    /// Its number, where the bank counts them.
    pub number: Option<u64>,
    /// The account, as the bank writes it.
    pub account: String,
    /// The booked balance before, below zero for a debit.
    pub opening: Money,
    /// The booked balance after.
    pub closing: Money,
    /// The entries in their order.
    pub entries: Vec<Entry>,
}

impl Statement {
    /// Whether the opening balance and the entries give the closing one, in one currency.
    pub(crate) fn adds_up(&self) -> bool {
        let currency = self.opening.currency();
        let mut balance = Some(self.opening.minor_units());
        for entry in &self.entries {
            let units = entry.amount.minor_units();
            if entry.amount.currency() != currency {
                return false;
            }
            balance = balance.and_then(|now| match entry.side {
                Side::Credit => now.checked_add(units),
                Side::Debit => now.checked_sub(units),
            });
        }
        self.closing.currency() == currency && balance == Some(self.closing.minor_units())
    }
}

fn side(node: &Node) -> Option<Side> {
    match node.text("CdtDbtInd")? {
        "CRDT" => Some(Side::Credit),
        "DBIT" => Some(Side::Debit),
        _ => None,
    }
}

/// The balance with this code; two of them are refused.
fn balance(statement: &Node, code: &str) -> Option<Money> {
    let of = |node: &&Node| node.text("Tp/CdOrPrtry/Cd") == Some(code);
    let mut found = statement.all("Bal").filter(of);
    let node = found.next().filter(|_| found.next().is_none())?;
    let amount = node.amount("Amt")?;
    let units = match side(node)? {
        Side::Credit => amount.minor_units(),
        Side::Debit => amount.minor_units().checked_neg()?,
    };
    Some(Money::new(amount.currency(), units))
}

fn date(node: &Node, name: &str) -> Option<String> {
    let node = node.one(name)?;
    day(node.text("Dt").or_else(|| node.text("DtTm"))?)
}

/// An entry with its details; nothing where something is missing or unknown. An entry that is
/// not booked yet is no fact and stands in the next statement again.
fn entry(node: &Node) -> Option<Vec<Entry>> {
    let booked = node.text("Sts").or_else(|| node.text("Sts/Cd"))?;
    if booked != "BOOK" {
        return matches!(booked, "PDNG" | "INFO" | "FUTR").then(Vec::new);
    }
    let booked_on = date(node, "BookgDt")?;
    let details = node.all("NtryDtls").flat_map(|inner| inner.all("TxDtls"));
    let mut references = Vec::new();
    for one in details {
        if let Some(reference) = one.text("Refs/EndToEndId").filter(|r| *r != "NOTPROVIDED") {
            references.push(plain(reference, 35)?.to_owned());
        }
    }
    let code = ["BkTxCd/Prtry/Cd", "BkTxCd/Domn/Cd"];
    let code = code.iter().find_map(|path| node.text(path));
    Some(vec![Entry {
        side: side(node)?,
        amount: node.amount("Amt")?,
        reversal: match node.text("RvslInd") {
            None | Some("false" | "0") => false,
            Some("true" | "1") => true,
            Some(_) => return None,
        },
        value_date: if node.has("ValDt") {
            date(node, "ValDt")?
        } else {
            booked_on.clone()
        },
        booked_on,
        references,
        external: node
            .text("AcctSvcrRef")
            .and_then(|found| plain(found, 35))
            .map(str::to_owned),
        code: code.and_then(|c| plain(c, 35)).map(str::to_owned),
    }])
}

fn one(node: &Node) -> Option<Statement> {
    let account = node.text("Acct/Id/IBAN");
    let account = account.or_else(|| node.text("Acct/Id/Othr/Id"))?;
    let entries = node.all("Ntry").map(entry).collect::<Option<Vec<_>>>()?;
    let number = match node.text("LglSeqNb").or_else(|| node.text("ElctrncSeqNb")) {
        None => None,
        Some(text) => Some(text.parse().ok()?),
    };
    Some(Statement {
        id: plain(node.text("Id")?, 35)?.to_owned(),
        number,
        account: plain(account, 34)?.to_owned(),
        opening: balance(node, "OPBD").or_else(|| balance(node, "PRCD"))?,
        closing: balance(node, "CLBD")?,
        entries: entries.into_iter().flatten().collect(),
    })
}

/// The statements of a `camt.053`.
///
/// # Errors
/// Too long, unreadable, or a balance that is not the sum of its entries.
pub fn camt053(bytes: &[u8]) -> Result<Vec<Statement>, FormatFault> {
    let body = document(
        bytes,
        FILE_BYTES,
        FILE_ELEMENTS,
        "camt.053",
        "BkToCstmrStmt",
    )?;
    let all = body.all("Stmt").map(one).collect::<Option<Vec<_>>>();
    let all = all.filter(|all| !all.is_empty());
    let all = all.ok_or(FormatFault::Unreadable)?;
    if !all.iter().all(Statement::adds_up) {
        return Err(FormatFault::Contradiction);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn bal(code: &str, amount: &str, side: &str) -> String {
        format!(
            "<Bal><Tp><CdOrPrtry><Cd>{code}</Cd></CdOrPrtry></Tp><Amt Ccy=\"EUR\">{amount}</Amt>\
             <CdtDbtInd>{side}</CdtDbtInd><Dt><Dt>2027-03-01</Dt></Dt></Bal>"
        )
    }

    fn ntry(amount: &str, side: &str, state: &str, reference: &str) -> String {
        format!(
            "<Ntry><Amt Ccy=\"EUR\">{amount}</Amt><CdtDbtInd>{side}</CdtDbtInd>\
             <Sts><Cd>{state}</Cd></Sts><BookgDt><Dt>2027-03-01</Dt></BookgDt>\
             <AcctSvcrRef>B-{reference}</AcctSvcrRef><NtryDtls><TxDtls><Refs><EndToEndId>{reference}\
             </EndToEndId></Refs></TxDtls></NtryDtls></Ntry>"
        )
    }

    fn file(inner: &str) -> Vec<u8> {
        format!(
            "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:camt.053.001.08\"><BkToCstmrStmt>\
             <Stmt><Id>S1</Id><LglSeqNb>7</LglSeqNb><Acct><Id><Othr><Id>XT001</Id></Othr></Id>\
             </Acct>{inner}</Stmt></BkToCstmrStmt></Document>"
        )
        .into_bytes()
    }

    // Verifies: CNX-051.
    #[test]
    fn a_statement_counts_only_when_its_balances_are_the_sum_of_its_entries() {
        let good = [
            bal("OPBD", "100.00", "CRDT"),
            bal("CLBD", "49.50", "DBIT"),
            ntry("0.50", "CRDT", "BOOK", "K1"),
            ntry("150.00", "DBIT", "BOOK", "K2"),
            ntry("999.00", "CRDT", "PDNG", "K3"),
        ];
        let read = camt053(&file(&good.concat())).unwrap();
        let read = read.first().unwrap();
        assert_eq!((read.number, read.entries.len()), (Some(7), 2));
        assert_eq!(read.closing.minor_units(), -4_950);
        let second = read.entries.last().unwrap();
        assert_eq!(
            (second.side, second.references.as_slice()),
            (Side::Debit, &["K2".to_owned()][..])
        );
        let wrong = good.concat().replace("49.50", "49.51");
        assert_eq!(camt053(&file(&wrong)), Err(FormatFault::Contradiction));
    }

    #[test]
    fn a_statement_with_something_missing_or_twice_is_refused() {
        let open = bal("OPBD", "1.00", "CRDT");
        let close = bal("CLBD", "1.00", "CRDT");
        for wrong in [
            open.clone(),
            format!("{open}{close}{close}"),
            format!("{open}{close}{}", ntry("1.00", "BOTH", "BOOK", "K1")),
            format!("{open}{close}{}", ntry("1.005", "CRDT", "BOOK", "K1")),
            format!("{open}{close}{}", ntry("1.00", "CRDT", "ODD", "K1")),
        ] {
            assert_eq!(camt053(&file(&wrong)), Err(FormatFault::Unreadable));
        }
    }
}

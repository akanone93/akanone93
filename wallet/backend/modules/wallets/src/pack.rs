// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The resolution pack: everything that somebody needs to pay the customers back without the
//! institution and without this system (WAL-093). It is a set of plain tables with a line of
//! names first and amounts with the decimals of their currency. Customers stand in it with their
//! ID; the names come from the system of record of the persons.

use kit_db::Context;
use kit_ids::BusinessDate;
use kit_money::{Currency, Money};

use crate::queries::{PackClaims, PackProofs, PackShared};
use crate::{Fault, WalletProofKind, WalletSafeguardProof, Wallets};

/// One table of the pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PackFile {
    /// The claim of each customer.
    Claims,
    /// The safeguarded accounts with bank and balance.
    Accounts,
    /// Money on its way, by account of the chart.
    OnItsWay,
    /// The last proofs with their differences.
    Proofs,
    /// Contracts.
    Contracts,
    /// Agents.
    Agents,
    /// Suppliers.
    Suppliers,
    /// The responsible persons.
    Persons,
}

impl PackFile {
    /// Every table.
    pub const ALL: [Self; 8] = [
        Self::Claims,
        Self::Accounts,
        Self::OnItsWay,
        Self::Proofs,
        Self::Contracts,
        Self::Agents,
        Self::Suppliers,
        Self::Persons,
    ];

    /// The name of the file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Claims => "claims.csv",
            Self::Accounts => "accounts.csv",
            Self::OnItsWay => "on_its_way.csv",
            Self::Proofs => "proofs.csv",
            Self::Contracts => "contracts.csv",
            Self::Agents => "agents.csv",
            Self::Suppliers => "suppliers.csv",
            Self::Persons => "persons.csv",
        }
    }
}

/// The lists that other modules and the institution keep: each with its line of names first.
/// They can name persons, so they have no `Debug`.
#[derive(Clone)]
pub struct PackLists {
    /// Contracts.
    pub contracts: Vec<Vec<String>>,
    /// Agents.
    pub agents: Vec<Vec<String>>,
    /// Suppliers.
    pub suppliers: Vec<Vec<String>>,
    /// The responsible persons.
    pub persons: Vec<Vec<String>>,
}

/// Where the pack goes, line by line: what takes it encrypts it (WAL-094).
pub trait PackSink: Send {
    /// Takes one line of a file, with its end. Nothing is a pack before `write_pack` returned
    /// without a fault.
    ///
    /// # Errors
    /// Any fault; the pack ends with it.
    fn line(&mut self, file: PackFile, line: &str) -> Result<(), Fault>;
}

/// A cell that no program reads as a formula or as two cells.
fn cell(text: &str) -> String {
    let harmful = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let guard = if harmful { "'" } else { "" };
    format!("\"{guard}{}\"", text.replace('"', "\"\""))
}

fn line(sink: &mut dyn PackSink, file: PackFile, cells: &[&str]) -> Result<(), Fault> {
    let cells: Vec<String> = cells.iter().map(|text| cell(text)).collect();
    sink.line(file, &format!("{}\r\n", cells.join(",")))
}

fn damaged() -> Fault {
    Fault::Damaged("pack")
}

/// An amount as text. It is a number and never a formula, so a minus sign stays.
fn decimal(currency: Currency, units: i64) -> String {
    Money::new(currency, units).to_decimal_text()
}

fn numbers(
    sink: &mut dyn PackSink,
    file: PackFile,
    names: &[&str],
    amounts: &[String],
) -> Result<(), Fault> {
    let names = names.iter().map(|text| cell(text));
    let amounts = amounts.iter().map(|text| format!("\"{text}\""));
    let cells: Vec<String> = names.chain(amounts).collect();
    sink.line(file, &format!("{}\r\n", cells.join(",")))
}

impl Wallets {
    /// Writes the pack of a closed day from its latest proof. The claims in it, by name and
    /// together, and the interest that belongs to others are exactly what the proof requires.
    ///
    /// # Errors
    /// `NotFound` without a proof of the day, `InvalidRequest` naming a list that is empty,
    /// `Damaged` if the claims do not add up to the proof: then there is no pack.
    pub async fn write_pack(
        &self,
        context: &mut Context,
        currency: Currency,
        day: BusinessDate,
        lists: &PackLists,
        sink: &mut dyn PackSink,
    ) -> Result<WalletSafeguardProof, Fault> {
        let given = [
            (PackFile::Contracts, &lists.contracts, "contracts"),
            (PackFile::Agents, &lists.agents, "agents"),
            (PackFile::Suppliers, &lists.suppliers, "suppliers"),
            (PackFile::Persons, &lists.persons, "persons"),
        ];
        for (_, rows, name) in given {
            // An empty list and one that nobody could give look the same: both have a first line.
            if rows.first().is_none_or(Vec::is_empty) {
                return Err(Fault::invalid(name));
            }
        }
        let (proof, _) = context
            .transaction_boxed::<_, Fault, _>(kit_db::Cause::operation("wallet.ReadProof"), |tx| {
                Box::pin(async move { self.stored_proof(tx, currency, Some(day), None).await })
            })
            .await?;
        if proof.kind != WalletProofKind::Daily {
            return Err(Fault::not_found());
        }
        let shared = self.shared(context, sink, &proof).await?;
        let wallets = self.claims(context, sink, &proof, false).await?;
        let others = self.claims(context, sink, &proof, true).await?;
        let all = wallets
            .checked_add(others)
            .and_then(|sum| sum.checked_add(shared))
            .and_then(|sum| sum.checked_add(proof.interest_owed.minor_units()));
        if all != Some(proof.required.minor_units()) {
            return Err(damaged());
        }
        self.accounts_and_proofs(context, sink, &proof).await?;
        for (file, rows, _) in given {
            for row in rows {
                let cells: Vec<&str> = row.iter().map(String::as_str).collect();
                line(sink, file, &cells)?;
            }
        }
        Ok(proof)
    }

    /// The claims that stand to a name, a thousand owners at a time: those of wallets, or those of
    /// all other accounts. Answers their sum.
    async fn claims(
        &self,
        context: &mut Context,
        sink: &mut dyn PackSink,
        proof: &WalletSafeguardProof,
        others: bool,
    ) -> Result<i64, Fault> {
        let (currency, day) = (proof.currency, proof.business_date.to_string());
        let (mut after, mut sum) = (String::new(), 0_i64);
        loop {
            let rows = context
                .read_boxed::<_, Fault, _>(|rx| {
                    let (day, after) = (day.clone(), after.clone());
                    Box::pin(async move {
                        let params = (currency.code(), &*day, &*after, others);
                        Ok(rx.all::<PackClaims>(params).await?)
                    })
                })
                .await?;
            let Some((last, ..)) = rows.last() else {
                return Ok(sum);
            };
            after.clone_from(last);
            for (owner, units, holders) in &rows {
                sum = sum.checked_add(*units).ok_or_else(damaged)?;
                if *units != 0 {
                    let names = [owner.as_str(), holders, currency.code()];
                    let amounts = [decimal(currency, *units)];
                    numbers(sink, PackFile::Claims, &names, &amounts)?;
                }
            }
        }
    }

    /// Money of customers that stands to no name, and money on its way; answers the sum of the
    /// first.
    async fn shared(
        &self,
        context: &mut Context,
        sink: &mut dyn PackSink,
        proof: &WalletSafeguardProof,
    ) -> Result<i64, Fault> {
        let (currency, day) = (proof.currency, proof.business_date.to_string());
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                let day = day.clone();
                Box::pin(async move { Ok(rx.all::<PackShared>((currency.code(), &*day)).await?) })
            })
            .await?;
        let claims = ["customer", "other_holders", "currency", "amount"];
        line(sink, PackFile::Claims, &claims)?;
        let way = ["direction", "account_code", "currency", "amount"];
        line(sink, PackFile::OnItsWay, &way)?;
        let mut sum = 0_i64;
        for (kind, code, units) in &rows {
            let (file, first, second) = if kind == "claim" {
                sum = sum.checked_add(*units).ok_or_else(damaged)?;
                (PackFile::Claims, format!("together:{code}"), "")
            } else {
                (PackFile::OnItsWay, kind.clone(), code.as_str())
            };
            if *units != 0 {
                let amounts = [decimal(currency, *units)];
                numbers(sink, file, &[&first, second, currency.code()], &amounts)?;
            }
        }
        let interest = proof.interest_owed.minor_units();
        if interest != 0 {
            let names = ["together:interest", "", currency.code()];
            numbers(
                sink,
                PackFile::Claims,
                &names,
                &[decimal(currency, interest)],
            )?;
        }
        Ok(sum)
    }

    async fn accounts_and_proofs(
        &self,
        context: &mut Context,
        sink: &mut dyn PackSink,
        proof: &WalletSafeguardProof,
    ) -> Result<(), Fault> {
        let (currency, day) = (proof.currency, proof.business_date.to_string());
        let head = "account bank statement currency bank_balance ledger_balance unexplained";
        let head: Vec<&str> = head.split(' ').collect();
        line(sink, PackFile::Accounts, &head)?;
        for account in &proof.accounts {
            let banks = &self.settings.safeguard_banks;
            let bank = banks.iter().find(|(id, _)| *id == account.account_id);
            let id = account.account_id.to_string();
            let bank = bank.map_or("not named", |(_, bank)| bank.as_str());
            let names = [
                &*id,
                bank,
                account.statement_number.as_str(),
                currency.code(),
            ];
            let amounts = [
                account.statement_balance,
                account.ledger_balance,
                account.unexplained,
            ];
            let amounts = amounts.map(Money::to_decimal_text);
            numbers(sink, PackFile::Accounts, &names, &amounts)?;
        }
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                let day = day.clone();
                Box::pin(async move { Ok(rx.all::<PackProofs>((currency.code(), &*day)).await?) })
            })
            .await?;
        let head = "day version kind result currency cover required own_money largest_unexplained";
        let head: Vec<&str> = head.split(' ').collect();
        line(sink, PackFile::Proofs, &head)?;
        for (day, version, kind, result, cover, required, own, largest) in &rows {
            let version = version.to_string();
            let names = [&**day, &version, kind, result, currency.code()];
            let amounts = [cover, required, own, largest].map(|units| decimal(currency, *units));
            numbers(sink, PackFile::Proofs, &names, &amounts)?;
        }
        Ok(())
    }
}

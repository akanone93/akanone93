// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The proof that the money of customers is covered (WAL-050 to WAL-053, WAL-055). The database
//! computes it from the ledger and the statements; this file reads it and tells the result.

use core::future::Future;
use core::pin::Pin;
use std::collections::BTreeMap;

use kit_contract::Wire;
use kit_db::{DbError, IdempotencyKey, RowId, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{BusinessDate, Instant, LedgerAccountId};
use kit_money::{Currency, Money};
use serde_json::Value;

use crate::queries::{FreeOwnMoney, Proof, Prove, ProvenDays};
use crate::{
    Fault, WalletEvent, WalletProofKind, WalletProofResult, WalletSafeguardAccount,
    WalletSafeguardProof, WalletSafeguardingChecked, WalletSafeguardingDiffers,
    WalletStatementItem, Wallets,
};

/// The balance of one safeguarded bank account, as the bank states it now.
#[derive(Clone, Debug)]
pub struct BankBalance {
    /// The account of the ledger that stands for the bank account asked for.
    pub account: LedgerAccountId,
    /// The balance at the bank.
    pub balance: Money,
}

/// Reads the balance of a safeguarded bank account (`core_banking.GetBalance`).
pub trait Banks: Send + Sync {
    /// Nothing when nobody can tell.
    fn balance<'a>(
        &'a self,
        account: LedgerAccountId,
    ) -> Pin<Box<dyn Future<Output = Option<BankBalance>> + Send + 'a>>;
}

/// Until the banks are connected no balance is known.
pub(crate) struct NoBanks;

impl Banks for NoBanks {
    fn balance<'a>(
        &'a self,
        _: LedgerAccountId,
    ) -> Pin<Box<dyn Future<Output = Option<BankBalance>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

/// Alerts finance and compliance at the highest level (`WAL-052`).
pub trait Alarm: Send + Sync {
    /// `Some(true)` only when the alert is certainly on its way.
    fn cover_missing<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        currency: Currency,
        day: BusinessDate,
    ) -> Work<'t, Option<bool>, DbError>;
    /// Tells finance that too much of the money of customers lies at one bank (`WAL-096`).
    /// `Some(true)` only when the alert is certainly on its way.
    fn bank_share<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: &'t BankShare,
        _: BusinessDate,
    ) -> Work<'t, Option<bool>, DbError> {
        Box::pin(core::future::ready(Ok(None)))
    }
}

/// How much of the money of customers lies at one bank.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BankShare {
    /// The code of the bank; nothing for all accounts whose bank nobody has named.
    pub bank: Option<String>,
    /// What the accounts there hold.
    pub held: Money,
    /// Of this much at all banks.
    pub of: Money,
}

impl BankShare {
    /// Whether the share is above so many percent.
    #[must_use]
    pub fn above(&self, percent: u8) -> bool {
        let part = i128::from(self.held.minor_units()).saturating_mul(100);
        part > i128::from(self.of.minor_units()).saturating_mul(i128::from(percent))
    }
}

/// Until an alarm is connected no alert leaves.
pub(crate) struct NoAlarm;

impl Alarm for NoAlarm {
    fn cover_missing<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: Currency,
        _: BusinessDate,
    ) -> Work<'t, Option<bool>, DbError> {
        Box::pin(async { Ok(None) })
    }
}

/// The balances of the banks, as far as they could be read; see [`Wallets::read_banks`].
#[derive(Clone, Debug, Default)]
pub struct BankBalances {
    pub(crate) read: Vec<(LedgerAccountId, i64)>,
    pub(crate) unread: Vec<LedgerAccountId>,
}

impl BankBalances {
    /// Whether every account of the currency has answered.
    #[must_use]
    pub const fn complete(&self) -> bool {
        self.unread.is_empty()
    }
}

/// What the database is asked to prove.
struct Asked<'a> {
    currency: Currency,
    day: Option<BusinessDate>,
    kind: WalletProofKind,
    balances: Option<&'a BankBalances>,
}

fn damaged() -> Fault {
    Fault::Damaged("proof")
}

fn account_id(value: &Value) -> Result<LedgerAccountId, Fault> {
    let text = value.as_str().ok_or_else(damaged)?;
    let row = IdempotencyKey::parse(text).map_err(|_| damaged())?.row();
    LedgerAccountId::from_bytes(*row.as_bytes()).map_err(|_| damaged())
}

fn list(text: &str) -> Result<Vec<Value>, Fault> {
    match serde_json::from_str(text) {
        Ok(Value::Array(list)) => Ok(list),
        _ => Err(damaged()),
    }
}

/// One account as the database stores it: ID, statement number and version, balance of the
/// statement, balance of the ledger, unexplained difference.
fn account(value: &Value, currency: Currency) -> Result<WalletSafeguardAccount, Fault> {
    let field = |place: usize| value.get(place).ok_or_else(damaged);
    let units = |place| field(place)?.as_i64().ok_or_else(damaged);
    let version = field(2)?.as_u64().and_then(|v| u32::try_from(v).ok());
    let number = field(1)?
        .as_str()
        .and_then(|t| kit_contract::Code::parse(t).ok());
    Ok(WalletSafeguardAccount {
        account_id: account_id(field(0)?)?,
        statement_number: number.ok_or_else(damaged)?,
        statement_version: version.ok_or_else(damaged)?,
        statement_balance: Money::new(currency, units(3)?),
        ledger_balance: Money::new(currency, units(4)?),
        unexplained: Money::new(currency, units(5)?),
    })
}

impl Wallets {
    /// The proof of a closed day from its closing balances and statements (`WAL-050`). The same
    /// inputs give the proof that exists; changed inputs give a further version (`WAL-053`).
    ///
    /// # Errors
    /// `InvalidRequest` for a day that is not closed or a currency without safeguarded account.
    pub async fn prove_day(
        &self,
        tx: &mut Tx<'_>,
        currency: Currency,
        day: BusinessDate,
    ) -> Result<WalletSafeguardProof, Fault> {
        let asked = Asked {
            currency,
            day: Some(day),
            kind: WalletProofKind::Daily,
            balances: None,
        };
        Ok(self.prove(tx, &asked).await?.0)
    }

    /// Reads the balance of every safeguarded account of the currency, outside any transaction.
    /// An answer for another account or in another currency counts as none.
    pub async fn read_banks(&self, currency: Currency) -> BankBalances {
        let mut balances = BankBalances::default();
        let listed = self.settings.safeguard_accounts.iter();
        for (_, account) in listed.filter(|(of, _)| *of == currency) {
            match self.banks.balance(*account).await {
                Some(answer)
                    if answer.account == *account && answer.balance.currency() == currency =>
                {
                    balances.read.push((*account, answer.balance.minor_units()));
                }
                _ => balances.unread.push(*account),
            }
        }
        balances
    }

    /// A proof of the open day with present balances: at the start of the day or on demand. An
    /// account whose balance could not be read makes it `incomplete`.
    ///
    /// # Errors
    /// `InvalidRequest` for a currency without safeguarded account.
    pub async fn prove_now(
        &self,
        tx: &mut Tx<'_>,
        currency: Currency,
        kind: WalletProofKind,
        balances: &BankBalances,
    ) -> Result<WalletSafeguardProof, Fault> {
        if kind == WalletProofKind::Daily {
            return Err(Fault::invalid("kind"));
        }
        let asked = Asked {
            currency,
            day: None,
            kind,
            balances: Some(balances),
        };
        Ok(self.prove(tx, &asked).await?.0)
    }

    /// The check at `wallet.coverDeadline`: a proof with present balances and, unless the money
    /// is certainly covered, the alert of the highest level (`WAL-052`).
    ///
    /// # Errors
    /// `FeatureDisabled` if money is missing and no alert can be sent; the job runs again.
    pub async fn cover_deadline(
        &self,
        tx: &mut Tx<'_>,
        currency: Currency,
        balances: &BankBalances,
    ) -> Result<WalletSafeguardProof, Fault> {
        let kind = WalletProofKind::StartOfDay;
        let proof = self.prove_now(tx, currency, kind, balances).await?;
        if proof.result != WalletProofResult::Covered {
            let sent = self.alarm.cover_missing(tx, currency, proof.business_date);
            if sent.await? != Some(true) {
                return Err(Fault::General(GeneralError::FeatureDisabled));
            }
        }
        if let Some(most) = self.settings.bank_share_max {
            for share in self.bank_shares(&proof)? {
                if share.above(most)
                    && self
                        .alarm
                        .bank_share(tx, &share, proof.business_date)
                        .await?
                        != Some(true)
                {
                    return Err(Fault::General(GeneralError::FeatureDisabled));
                }
            }
        }
        Ok(proof)
    }

    /// The share of each bank in the balances of a proof (`WAL-096`). Accounts without a named
    /// bank count together as one, and an account below zero holds nothing.
    ///
    /// # Errors
    /// `Damaged` if the balances do not add up to an amount.
    pub fn bank_shares(&self, proof: &WalletSafeguardProof) -> Result<Vec<BankShare>, Fault> {
        let mut banks: BTreeMap<Option<String>, i64> = BTreeMap::new();
        let mut all = 0_i64;
        for account in &proof.accounts {
            let named = self.settings.safeguard_banks.iter();
            let bank = named.clone().find(|(id, _)| *id == account.account_id);
            let held = account.statement_balance.minor_units().max(0);
            let sum = banks.entry(bank.map(|(_, name)| name.clone())).or_default();
            *sum = sum.checked_add(held).ok_or_else(damaged)?;
            all = all.checked_add(held).ok_or_else(damaged)?;
        }
        let share = |(bank, held)| BankShare {
            bank,
            held: Money::new(proof.currency, held),
            of: Money::new(proof.currency, all),
        };
        Ok(banks.into_iter().map(share).collect())
    }

    /// What of the institution's money the latest proofs report as free: nothing unless the
    /// latest proof made and that of the latest day are both `covered` (`WAL-051`).
    ///
    /// # Errors
    /// Those of the database.
    pub async fn free_own_money(
        &self,
        tx: &mut Tx<'_>,
        currency: Currency,
    ) -> Result<Money, Fault> {
        let free = tx.optional::<FreeOwnMoney>((currency.code(),)).await?;
        let free = free.and_then(|(units,)| units).unwrap_or(0);
        Ok(Money::new(currency, free.max(0)))
    }

    /// Whether the latest proof is `covered`, the institution's own money that is free, and when
    /// the proof was made, all from one state (`WAL-051`).
    ///
    /// # Errors
    /// `NotFound` before the first proof, and those of the database.
    pub async fn proven_own_money(
        &self,
        tx: &mut Tx<'_>,
        currency: Currency,
    ) -> Result<(bool, Money, Instant), Fault> {
        let (proof, _) = self.stored_proof(tx, currency, None, None).await?;
        let free = self.free_own_money(tx, currency).await?;
        Ok((
            proof.result == WalletProofResult::Covered,
            free,
            proof.made_at,
        ))
    }

    /// Proves again the days that a new statement version changes and that were proven before.
    pub(crate) async fn prove_again(
        &self,
        tx: &mut Tx<'_>,
        currency: Currency,
        account: LedgerAccountId,
        day: BusinessDate,
    ) -> Result<(), Fault> {
        let params = (
            currency.code(),
            RowId::new(account.to_bytes()),
            &*day.to_string(),
        );
        for (day,) in tx.all::<ProvenDays>(params).await? {
            let day = day.ok_or_else(damaged)?;
            let day = BusinessDate::parse(&day).map_err(|_| damaged())?;
            self.prove_day(tx, currency, day).await?;
        }
        Ok(())
    }

    /// Lets the database prove and tells a new result.
    async fn prove(
        &self,
        tx: &mut Tx<'_>,
        asked: &Asked<'_>,
    ) -> Result<(WalletSafeguardProof, bool), Fault> {
        let currency = asked.currency;
        let (accounts, bank): (Vec<RowId>, Vec<i64>) = match asked.balances {
            Some(balances) => {
                let read = balances.read.as_slice();
                let all = read.iter().map(|(id, _)| id).chain(&balances.unread);
                (
                    all.map(|id| RowId::new(id.to_bytes())).collect(),
                    read.iter().map(|(_, units)| *units).collect(),
                )
            }
            None => (self.safeguarded(currency), Vec::new()),
        };
        if accounts.is_empty() {
            return Err(Fault::invalid("currency"));
        }
        let counting = &self.settings.safeguard_counting;
        let codes = ["1100", "1110", "1120", "1200"].map(str::to_owned);
        let days = [
            counting.networks,
            counting.cards,
            counting.billers,
            counting.transit,
        ]
        .map(i32::from);
        let day = asked.day.map(|day| day.to_string());
        let params = (
            currency.code(),
            day.as_deref(),
            asked.kind.code(),
            accounts.as_slice(),
            bank.as_slice(),
            codes.as_slice(),
            days.as_slice(),
            i32::from(self.settings.safeguard_tolerance_ppm),
            i32::try_from(self.settings.safeguard_interest_ppm).map_err(|_| damaged())?,
        );
        let made = tx.optional::<Prove>(params).await?.ok_or_else(damaged)?;
        match made {
            (Some(word), Some(day), Some(version), Some(fresh)) if word == "done" => {
                let day = BusinessDate::parse(&day).map_err(|_| damaged())?;
                let version = u32::try_from(version).map_err(|_| damaged())?;
                let (proof, tolerance) = self
                    .stored_proof(tx, currency, Some(day), Some(version))
                    .await?;
                if fresh {
                    self.tell_proof(tx, &proof, tolerance).await?;
                }
                Ok((proof, fresh))
            }
            (Some(word), ..) if word == "not_closed" => Err(Fault::invalid("business_date")),
            (Some(word), ..) if word == "bad_account" => Err(Fault::invalid("account_ids")),
            _ => Err(damaged()),
        }
    }

    fn safeguarded(&self, currency: Currency) -> Vec<RowId> {
        let listed = self.settings.safeguard_accounts.iter();
        listed
            .filter(|(of, _)| *of == currency)
            .map(|(_, id)| RowId::new(id.to_bytes()))
            .collect()
    }

    /// A stored proof with the tolerance that it was made with; the latest without a day or a
    /// version. Own money is reported only of a `covered` proof (`WAL-051`).
    pub(crate) async fn stored_proof(
        &self,
        tx: &mut Tx<'_>,
        currency: Currency,
        day: Option<BusinessDate>,
        version: Option<u32>,
    ) -> Result<(WalletSafeguardProof, i64), Fault> {
        let day = day.map(|day| day.to_string());
        let version = version.map(i32::try_from).transpose();
        let version = version.map_err(|_| Fault::not_found())?;
        let params = (currency.code(), day.as_deref(), version);
        let row = tx.optional::<Proof>(params).await?;
        let row = row.ok_or_else(Fault::not_found)?;
        let (day, version, kind, result, way_in, way_out, cover, interest, required, own) = (
            row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9,
        );
        let money = |units| Money::new(currency, units);
        let result = WalletProofResult::ALL
            .iter()
            .find(|known| Some(known.code()) == result.as_deref());
        let result = *result.ok_or_else(damaged)?;
        let kind = WalletProofKind::ALL
            .iter()
            .find(|known| known.code() == kind);
        let accounts = list(&row.10)?;
        let items = list(&row.11)?;
        let missing = list(&row.12)?;
        let own = if result == WalletProofResult::Covered {
            own
        } else {
            own.min(0)
        };
        let proof = WalletSafeguardProof {
            business_date: day
                .and_then(|d| BusinessDate::parse(&d).ok())
                .ok_or_else(damaged)?,
            currency,
            version: u32::try_from(version).map_err(|_| damaged())?,
            kind: *kind.ok_or_else(damaged)?,
            accounts: accounts
                .iter()
                .map(|value| account(value, currency))
                .collect::<Result<_, _>>()?,
            items: items
                .into_iter()
                .map(|item| WalletStatementItem::accept(item).map_err(|_| damaged()))
                .collect::<Result<_, _>>()?,
            on_its_way_in: money(way_in),
            on_its_way_out: money(way_out),
            cover: money(cover),
            interest_owed: money(interest),
            required: money(required),
            own_money: money(own),
            result,
            missing: missing.iter().map(account_id).collect::<Result<_, _>>()?,
            made_at: Instant::from_unix_millis(row.14.ok_or_else(damaged)?)
                .map_err(|_| damaged())?,
        };
        Ok((proof, row.13))
    }

    /// `wallet.safeguardingChecked`, and `wallet.safeguardingDiffers` with what is missing or
    /// unexplained.
    async fn tell_proof(
        &self,
        tx: &mut Tx<'_>,
        proof: &WalletSafeguardProof,
        tolerance: i64,
    ) -> Result<(), Fault> {
        let checked = WalletSafeguardingChecked {
            currency: proof.currency,
            business_date: proof.business_date,
            version: proof.version,
            result: proof.result,
            own_money: proof.own_money,
        };
        let subject = proof.currency.code();
        self.tell(tx, subject, WalletEvent::SafeguardingChecked(checked))
            .await?;
        let off = |account: &&WalletSafeguardAccount| {
            account.unexplained.minor_units().unsigned_abs() > tolerance.unsigned_abs()
        };
        let (units, account_ids) = match proof.result {
            WalletProofResult::Short => {
                let all = proof.accounts.iter().map(|a| a.account_id).collect();
                (proof.own_money.minor_units().checked_neg(), all)
            }
            WalletProofResult::Differs => {
                let differing = proof.accounts.iter().filter(off);
                let total = differing.clone().try_fold(0_i64, |total, a| {
                    total.checked_add(a.unexplained.minor_units().checked_abs()?)
                });
                (total, differing.map(|a| a.account_id).collect())
            }
            _ => return Ok(()),
        };
        let event = WalletSafeguardingDiffers {
            currency: proof.currency,
            business_date: proof.business_date,
            amount: Money::new(proof.currency, units.ok_or_else(damaged)?),
            account_ids,
        };
        self.tell(tx, subject, WalletEvent::SafeguardingDiffers(event))
            .await
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Balances, now and at an earlier moment, and single journals.

use kit_db::RowId;
use kit_errors::GeneralError;
use kit_ids::LedgerAccountId;

use crate::queries::{Balances, BalancesAt, BalancesOfDay, FindDay, IsPastMoment};
use crate::source::Source;
use crate::stored::journal;
use crate::values::{Key, count, instant, money};
use crate::{
    Fault, GetBalanceAtRequest, GetBalanceAtResponse, GetBalanceRequest, GetBalanceResponse,
    GetBalancesRequest, GetBalancesResponse, GetJournalRequest, Ledger, LedgerBalance, LedgerError,
    LedgerMoment, LedgerPastBalance, StoredJournal,
};

impl Ledger {
    /// The balance of one account, all of it from one state.
    ///
    /// # Errors
    /// `AccountNotFound`.
    pub async fn get_balance<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        request: &GetBalanceRequest,
    ) -> Result<GetBalanceResponse, Fault> {
        let mut balances = balances(source.into(), &[request.account_id]).await?;
        let balance = balances.pop().ok_or(LedgerError::AccountNotFound)?;
        Ok(GetBalanceResponse { balance })
    }

    /// The balances of 1 to 100 accounts in the order of the request, all from one state.
    ///
    /// # Errors
    /// `AccountNotFound` if one of them does not exist; `InvalidRequest` for another number.
    pub async fn get_balances<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        request: &GetBalancesRequest,
    ) -> Result<GetBalancesResponse, Fault> {
        let balances = balances(source.into(), &request.account_ids).await?;
        Ok(GetBalancesResponse { balances })
    }

    /// Booked balances of 1 to 100 accounts at the end of a closed business day, or at a moment
    /// of the last 13 months by the time of posting.
    ///
    /// # Errors
    /// `AccountNotFound`; `InvalidRequest` for a day that is not closed, for a moment that is
    /// older or not yet past, and for another number of accounts.
    pub async fn get_balance_at<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        request: &GetBalanceAtRequest,
    ) -> Result<GetBalanceAtResponse, Fault> {
        let mut source = source.into();
        let accounts = accounts(&request.account_ids)?;
        let rows = match &request.moment {
            LedgerMoment::BusinessDate(day) => {
                let day = day.to_string();
                let found = source.optional::<FindDay>((&day,)).await?;
                if found.is_none_or(|(_, state, ..)| state != "closed") {
                    return Err(Fault::invalid("business_date"));
                }
                source.all::<BalancesOfDay>((&accounts, &day)).await?
            }
            LedgerMoment::Instant(moment) => {
                let moment = moment.unix_millis();
                let past = source.optional::<IsPastMoment>((moment,)).await?;
                if past != Some((true,)) {
                    return Err(Fault::invalid("instant"));
                }
                source.all::<BalancesAt>((&accounts, moment)).await?
            }
        };
        complete(rows.len(), &accounts)?;
        let balances = rows
            .iter()
            .map(|(id, unit, booked)| {
                Ok(LedgerPastBalance {
                    account_id: LedgerAccountId::read(*id)?,
                    booked: money(unit, *booked)?,
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(GetBalanceAtResponse { balances })
    }

    /// A journal with its lines.
    ///
    /// # Errors
    /// `NotFound`.
    pub async fn get_journal<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        request: &GetJournalRequest,
    ) -> Result<StoredJournal, Fault> {
        journal(&mut source.into(), request.journal_id.row())
            .await?
            .ok_or(Fault::General(GeneralError::NotFound))
    }
}

fn accounts(ids: &[LedgerAccountId]) -> Result<Vec<RowId>, Fault> {
    if (1..=100).contains(&ids.len()) {
        Ok(ids.iter().map(|id| id.row()).collect())
    } else {
        Err(Fault::invalid("account_ids"))
    }
}

/// Every account that was asked for has its row.
fn complete(found: usize, accounts: &[RowId]) -> Result<(), Fault> {
    if found == accounts.len() {
        Ok(())
    } else {
        Err(Fault::Refused(LedgerError::AccountNotFound))
    }
}

async fn balances(
    mut source: Source<'_, '_>,
    ids: &[LedgerAccountId],
) -> Result<Vec<LedgerBalance>, Fault> {
    let accounts = accounts(ids)?;
    let rows = source.all::<Balances>((&accounts,)).await?;
    complete(rows.len(), &accounts)?;
    rows.iter()
        .map(|(id, unit, booked, held, available, last_seq, at)| {
            Ok(LedgerBalance {
                account_id: LedgerAccountId::read(*id)?,
                booked: money(unit, *booked)?,
                held: money(unit, *held)?,
                available: money(unit, *available)?,
                last_seq: count(*last_seq)?,
                as_of: instant(*at)?,
            })
        })
        .collect()
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The life of an account.

use kit_db::{RowId, Tx};
use kit_ids::LedgerAccountId;
use kit_money::Money;

use crate::intent::ModuleName;
use crate::queries::{CloseAccount, FindAccounts, OpenAccount, RollUp, SetBusy, SetStatus};
use crate::refusal::{Done, outcome};
use crate::source::Source;
use crate::values::{Key, code, count, currency, entity, instant, known, money};
use crate::{
    CloseAccountRequest, CloseAccountResponse, Fault, Ledger, LedgerAccount, LedgerAccountClass,
    LedgerAccountPolicy, LedgerAccountStatus, LedgerAccountStatusChanged, LedgerError, LedgerEvent,
    LedgerSide, OpenAccountRequest, OpenAccountResponse, SetAccountStatusRequest,
    SetAccountStatusResponse,
};

/// ID, code, class, side, currency, owner, policy, limit, busy, status, opened, closed.
pub(crate) type AccountRow = (
    RowId,
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    Option<i64>,
    bool,
    String,
    i64,
    Option<i64>,
);

pub(crate) fn account(row: &AccountRow) -> Result<LedgerAccount, Fault> {
    let (id, chart, class, side, unit, owner, policy, limit, busy, status, opened, closed) = row;
    Ok(LedgerAccount {
        id: LedgerAccountId::read(*id)?,
        code: code(chart)?,
        class: known(LedgerAccountClass::of(class))?,
        normal_side: known(LedgerSide::of(side))?,
        currency: currency(unit)?,
        owner_ref: owner.as_deref().map(entity).transpose()?,
        policy: known(LedgerAccountPolicy::of(policy))?,
        overdraft_limit: limit.map(|units| money(unit, units)).transpose()?,
        busy: *busy,
        status: known(LedgerAccountStatus::of(status))?,
        opened_at: instant(*opened)?,
        closed_at: closed.map(instant).transpose()?,
    })
}

async fn find(tx: &mut Tx<'_>, id: RowId) -> Result<LedgerAccount, Fault> {
    let row = Source::Writing(tx)
        .optional::<FindAccounts>((&[id],))
        .await?;
    account(&row.ok_or(LedgerError::AccountNotFound)?)
}

impl Ledger {
    /// Opens an account with a code of the active chart. The same owner, code and currency
    /// always get the same account, whatever else the request says. A closed
    /// account is not returned: a new one is opened beside it.
    ///
    /// # Errors
    /// `UnknownAccountCode`, and `InvalidRequest` for a limit that does not fit the policy.
    pub async fn open_account(
        &self,
        tx: &mut Tx<'_>,
        request: &OpenAccountRequest,
    ) -> Result<OpenAccountResponse, Fault> {
        let entry = self
            .settings()
            .chart()
            .get(&request.code)
            .ok_or(LedgerError::UnknownAccountCode)?;
        let policy = request.policy.unwrap_or(entry.policy);
        let limit = limit(request, policy)?;
        let owner = request.owner_ref.as_ref().map(ToString::to_string);
        let id = LedgerAccountId::new(&*self.clock, &*self.random).row();
        let opened = tx
            .optional::<OpenAccount>((
                id,
                request.code.as_str(),
                entry.class.code(),
                entry.normal_side.code(),
                request.currency.code(),
                owner.as_deref(),
                policy.code(),
                limit,
                request.busy,
            ))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        let account = find(tx, opened.0).await?;
        Ok(OpenAccountResponse { account })
    }

    /// Blocks an account, or lifts the block that the same module has set. The present status
    /// again changes nothing.
    ///
    /// # Errors
    /// `InvalidRequest` for `closed` and for a status that cannot follow, `AccountClosed`,
    /// `AccountNotFound`, and `AccountBlocked` where the block belongs to another module, or to
    /// a proof that no later full proof has cleared.
    pub async fn set_account_status(
        &self,
        tx: &mut Tx<'_>,
        by: &ModuleName,
        request: &SetAccountStatusRequest,
    ) -> Result<SetAccountStatusResponse, Fault> {
        let id = request.account_id.row();
        let reason = &request.reason_code;
        let (word, old) = tx
            .optional::<SetStatus>((id, request.status.code(), reason.as_str(), by.as_str()))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        if outcome(&word, Some(id), None)? == Done::Now {
            let old = known(old.as_deref().and_then(LedgerAccountStatus::of))?;
            let event = LedgerAccountStatusChanged {
                account_id: request.account_id,
                old_status: old,
                new_status: request.status,
                reason_code: reason.clone(),
            };
            self.tell(tx, LedgerEvent::AccountStatusChanged(event))
                .await?;
        }
        let account = find(tx, id).await?;
        Ok(SetAccountStatusResponse { account })
    }

    /// Closes an account for good.
    ///
    /// # Errors
    /// `AccountNotEmpty` with money or an active hold, `AccountBlocked`, `AccountNotFound`, and
    /// `AccountClosed` where it is closed already.
    pub async fn close_account(
        &self,
        tx: &mut Tx<'_>,
        by: &ModuleName,
        request: &CloseAccountRequest,
    ) -> Result<CloseAccountResponse, Fault> {
        let id = request.account_id.row();
        let (word,) = tx
            .optional::<CloseAccount>((id, by.as_str()))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        outcome(&word, Some(id), None)?;
        let event = LedgerAccountStatusChanged {
            account_id: request.account_id,
            old_status: LedgerAccountStatus::Open,
            new_status: LedgerAccountStatus::Closed,
            reason_code: code("closed")?,
        };
        self.tell(tx, LedgerEvent::AccountStatusChanged(event))
            .await?;
        let account = find(tx, id).await?;
        Ok(CloseAccountResponse { account })
    }

    /// Marks an account as busy, or no longer, while it is used. Its balance stays the same.
    ///
    /// # Errors
    /// `AccountNotFound` and `AccountClosed`.
    pub async fn set_busy(
        &self,
        tx: &mut Tx<'_>,
        account_id: LedgerAccountId,
        busy: bool,
    ) -> Result<LedgerAccount, Fault> {
        let id = account_id.row();
        let (word,) = tx
            .optional::<SetBusy>((id, busy))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        outcome(&word, Some(id), None)?;
        find(tx, id).await
    }

    /// Adds the waiting lines of these accounts, or of all, to their balances and answers how
    /// many there were. To be done every `ledger.rollupInterval`.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn roll_up(
        &self,
        tx: &mut Tx<'_>,
        accounts: Option<&[LedgerAccountId]>,
    ) -> Result<u64, Fault> {
        let rows: Option<Vec<RowId>> = accounts.map(|ids| ids.iter().map(|id| id.row()).collect());
        let (lines,) = tx
            .optional::<RollUp>((rows.as_deref(),))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        count(lines)
    }
}

/// The limit in minor units; only the policy `overdraft` has one, and always has.
fn limit(request: &OpenAccountRequest, policy: LedgerAccountPolicy) -> Result<Option<i64>, Fault> {
    let fits = |limit: &Money| limit.currency() == request.currency && limit.minor_units() > 0;
    match (&request.overdraft_limit, policy) {
        (Some(limit), LedgerAccountPolicy::Overdraft) if fits(limit) => {
            Ok(Some(limit.minor_units()))
        }
        (None, LedgerAccountPolicy::NoOverdraft | LedgerAccountPolicy::Unbounded) => Ok(None),
        _ => Err(Fault::invalid("overdraft_limit")),
    }
}

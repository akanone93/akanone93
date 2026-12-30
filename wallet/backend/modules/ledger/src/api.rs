// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! [`LedgerApi`] on [`Ledger`].
//!
//! Every change answers the same key of a caller and an operation with its first answer.
//! `RunProof` starts a proof; a job of the ledger gives it its result.

use core::time::Duration;

use kit_contract::{Admitted, Code, DbStore, Declared, Refusal, Store};
use kit_db::Context;
use kit_errors::GeneralError;

use crate::forms::{change, hold, journal, line, placement, result};
use crate::once::Once;
use crate::{
    CaptureHoldRequest, CaptureHoldResponse, Change, CloseAccountRequest, CloseAccountResponse,
    ExportDayRequest, ExportDayResponse, ExtendHoldRequest, ExtendHoldResponse, Fault,
    GetBalanceAtRequest, GetBalanceAtResponse, GetBalanceRequest, GetBalanceResponse,
    GetBalancesRequest, GetBalancesResponse, GetDayRequest, GetDayResponse, GetJournalRequest,
    GetJournalResponse, GetProofRequest, GetProofResponse, Intent, Ledger, LedgerApi, LedgerError,
    ListAccountsRequest, ListAccountsResponse, ListDaysRequest, ListDaysResponse, ListLinesRequest,
    ListLinesResponse, ModuleName, OpenAccountRequest, OpenAccountResponse, PlaceHoldRequest,
    PlaceHoldResponse, PostAllRequest, PostAllResponse, PostRequest, PostResponse,
    ReleaseHoldRequest, ReleaseHoldResponse, RunProofRequest, RunProofResponse,
    SetAccountStatusRequest, SetAccountStatusResponse, op,
};

fn refusal(fault: Fault) -> Refusal<LedgerError> {
    match fault {
        Fault::Refused(error) => error.into(),
        Fault::General(error) => error.into(),
        // Nothing is known about the reason, and nothing was made final.
        Fault::Database(_) => GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        }
        .into(),
        Fault::Damaged(_) => GeneralError::StoppedForSafety.into(),
    }
}

/// The module that asks. Only modules change the ledger.
fn module_of<O: Declared>(admitted: &Admitted<O>) -> Result<ModuleName, Fault> {
    let module = admitted.principal().calling_module();
    let module = module.ok_or(Fault::General(GeneralError::NotAllowed))?;
    ModuleName::parse(module.name()).map_err(|_| Fault::General(GeneralError::NotAllowed))
}

/// The key of a change of holds: the module, the operation and the key of the call, so that no
/// other module and no other operation meets it.
fn intent<O: Declared>(admitted: &Admitted<O>) -> Result<Intent, Fault> {
    let module = module_of(admitted)?;
    let key = admitted.key().ok_or(Fault::invalid("key"))?;
    let key = format!("{}:{}:{key}", module.as_str(), O::OPERATION.name);
    let key = Code::parse(&key).map_err(|_| Fault::invalid("key"))?;
    Ok(Intent { module, key })
}

/// Answers a key once: the first answer again, or the work and its answer kept with it.
macro_rules! once {
    ($ledger:expr, $tx:expr, $admitted:expr, $request:expr, $work:block) => {{
        let ledger = $ledger;
        let answered = async {
            let key = Once::of($admitted, &$request)?;
            if let Some(first) = ledger.first_answer($tx, &key).await? {
                return Ok(first);
            }
            let answer = $work;
            ledger.keep_answer($tx, &key, &answer).await?;
            Ok::<_, Fault>(answer)
        };
        answered.await.map_err(refusal)
    }};
}

/// One function that reads, with a transaction of its own that only reads.
macro_rules! read {
    ($ledger:expr, $ctx:expr, |$rx:ident| $work:expr) => {
        $ctx.read_boxed(|$rx| Box::pin(async move { $work }))
            .await
            .map_err(refusal)
    };
}

impl LedgerApi for Ledger {
    type Store = DbStore;

    async fn open_account(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::OpenAccount>,
        request: OpenAccountRequest,
    ) -> Result<OpenAccountResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            self.open_account(tx, &request).await?
        })
    }

    async fn set_account_status(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetAccountStatus>,
        request: SetAccountStatusRequest,
    ) -> Result<SetAccountStatusResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let by = module_of(admitted)?;
            self.set_account_status(tx, &by, &request).await?
        })
    }

    async fn close_account(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CloseAccount>,
        request: CloseAccountRequest,
    ) -> Result<CloseAccountResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let by = module_of(admitted)?;
            self.close_account(tx, &by, &request).await?
        })
    }

    async fn post(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Post>,
        request: PostRequest,
    ) -> Result<PostResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            PostResponse {
                journal: journal(self.post(tx, &request).await?),
            }
        })
    }

    async fn post_all(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PostAll>,
        request: PostAllRequest,
    ) -> Result<PostAllResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let intent = intent(admitted)?;
            let changes: Vec<Change> = request.changes.iter().cloned().map(change).collect();
            let results = self.post_all(tx, &intent, &changes).await?;
            PostAllResponse {
                results: results.into_iter().map(result).collect(),
            }
        })
    }

    async fn place_hold(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::PlaceHold>,
        request: PlaceHoldRequest,
    ) -> Result<PlaceHoldResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let intent = intent(admitted)?;
            let new = placement(&request.placement);
            let placed = self.place_hold(tx, &intent, &new).await?;
            PlaceHoldResponse {
                hold: hold(&placed.hold),
                balance: placed.balance,
            }
        })
    }

    async fn capture_hold(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CaptureHold>,
        request: CaptureHoldRequest,
    ) -> Result<CaptureHoldResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let (captured, stored) = self.capture_hold(tx, &request).await?;
            CaptureHoldResponse {
                hold: hold(&captured),
                journal: journal(stored),
            }
        })
    }

    async fn release_hold(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ReleaseHold>,
        request: ReleaseHoldRequest,
    ) -> Result<ReleaseHoldResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let intent = intent(admitted)?;
            let released = self.release_hold(tx, &intent, &request).await?;
            ReleaseHoldResponse {
                hold: hold(&released.hold),
                balance: released.balance,
            }
        })
    }

    async fn extend_hold(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::ExtendHold>,
        request: ExtendHoldRequest,
    ) -> Result<ExtendHoldResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let intent = intent(admitted)?;
            ExtendHoldResponse {
                hold: hold(&self.extend_hold(tx, &intent, &request).await?),
            }
        })
    }

    async fn get_balance(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetBalance>,
        request: GetBalanceRequest,
    ) -> Result<GetBalanceResponse, Refusal<LedgerError>> {
        let request = &request;
        read!(self, ctx, |rx| self.get_balance(rx, request).await)
    }

    async fn get_balances(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetBalances>,
        request: GetBalancesRequest,
    ) -> Result<GetBalancesResponse, Refusal<LedgerError>> {
        let request = &request;
        read!(self, ctx, |rx| self.get_balances(rx, request).await)
    }

    async fn get_balance_at(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetBalanceAt>,
        request: GetBalanceAtRequest,
    ) -> Result<GetBalanceAtResponse, Refusal<LedgerError>> {
        let request = &request;
        read!(self, ctx, |rx| self.get_balance_at(rx, request).await)
    }

    async fn list_accounts(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListAccounts>,
        request: ListAccountsRequest,
    ) -> Result<ListAccountsResponse, Refusal<LedgerError>> {
        let request = &request;
        read!(self, ctx, |rx| self.list_accounts(rx, request).await)
    }

    async fn list_lines(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListLines>,
        request: ListLinesRequest,
    ) -> Result<ListLinesResponse, Refusal<LedgerError>> {
        let request = &request;
        let page = read!(self, ctx, |rx| self.list_lines(rx, request).await)?;
        Ok(ListLinesResponse {
            lines: page.lines.iter().map(line).collect(),
            next_page_token: page.next_page_token,
            as_of: page.as_of,
        })
    }

    async fn get_journal(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetJournal>,
        request: GetJournalRequest,
    ) -> Result<GetJournalResponse, Refusal<LedgerError>> {
        let request = &request;
        let stored = read!(self, ctx, |rx| self.get_journal(rx, request).await)?;
        Ok(GetJournalResponse {
            journal: journal(stored),
        })
    }

    async fn run_proof(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RunProof>,
        request: RunProofRequest,
    ) -> Result<RunProofResponse, Refusal<LedgerError>> {
        once!(self, tx, admitted, request, {
            let (from, to) = (request.from_date, request.to_date);
            let number = self.start_proof(tx, request.kind, from, to).await?;
            let proof = self.get_proof(&mut *tx, number).await?;
            RunProofResponse { proof }
        })
    }

    async fn get_proof(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetProof>,
        request: GetProofRequest,
    ) -> Result<GetProofResponse, Refusal<LedgerError>> {
        let proof = read!(self, ctx, |rx| {
            let number = match request.number {
                0 => self.newest_proof(&mut *rx).await?,
                number => number,
            };
            self.get_proof(rx, number).await
        })?;
        Ok(GetProofResponse { proof })
    }

    async fn get_day(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetDay>,
        request: GetDayRequest,
    ) -> Result<GetDayResponse, Refusal<LedgerError>> {
        let day = request.business_date;
        let day = read!(self, ctx, |rx| self.get_day(rx, day).await)?;
        Ok(GetDayResponse { day })
    }

    async fn list_days(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListDays>,
        request: ListDaysRequest,
    ) -> Result<ListDaysResponse, Refusal<LedgerError>> {
        let request = &request;
        read!(self, ctx, |rx| self.list_days(rx, request).await)
    }

    async fn export_day(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ExportDay>,
        request: ExportDayRequest,
    ) -> Result<ExportDayResponse, Refusal<LedgerError>> {
        let day = request.business_date;
        read!(self, ctx, |rx| self.export_day(rx, day).await)
    }
}

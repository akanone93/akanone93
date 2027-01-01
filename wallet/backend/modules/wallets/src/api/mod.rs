// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface of the wallets on the database. A change is carried out once for each caller,
//! operation and key, in one transaction with its answer.

mod acts;
mod closure;
mod reads;
mod views;

use kit_contract::{Admitted, DbStore, Declared, Halt, Refusal, Refused, Store, Wire};
use kit_db::{Cause, Context, IdempotencyKey, RowId, Tx};
use kit_errors::{Failure, GeneralError, RecordId, ToRead, UnknownCode, Unresolved};
use kit_flow::{Boundary, Moment};

use crate::native::once::{Stop, passed, stop};
use crate::native::refusal;
use crate::queries::{KeepAnswer, TakeKey};
use crate::{
    AnswerInvitationRequest, AnswerInvitationResponse, ClaimRequest, ClaimResponse, CloseRequest,
    CloseResponse, DecideClaimRequest, DecideClaimResponse, Fault, GetBalanceRequest,
    GetBalanceResponse, GetEstateRequest, GetEstateResponse, GetRequest, GetResponse,
    GetSafeguardingRequest, GetSafeguardingResponse, GetUnclaimedRequest, GetUnclaimedResponse,
    LiftRestrictionRequest, LiftRestrictionResponse, ListEntriesRequest, ListEntriesResponse,
    ListRequest, ListResponse, ListUnclaimedRequest, ListUnclaimedResponse, OpenRequest,
    OpenResponse, PutStatementRequest, PutStatementResponse, ReactivateRequest, ReactivateResponse,
    ReleaseEstateRequest, ReleaseEstateResponse, ReleaseHandOverRequest, ReleaseHandOverResponse,
    RunSafeguardingRequest, RunSafeguardingResponse, SetHoldersRequest, SetHoldersResponse,
    SetRestrictionRequest, SetRestrictionResponse, WalletApi, WalletError, WalletProofKind,
    Wallets, op,
};

/// [`WalletApi`] over the wallets and their database. Parts that are not built answer
/// `FeatureDisabled`.
#[derive(Clone)]
pub struct NativeWallets {
    wallets: Wallets,
}

impl NativeWallets {
    /// The interface over these wallets; the context of a call opens its transaction.
    #[must_use]
    pub const fn new(wallets: Wallets) -> Self {
        Self { wallets }
    }
}

/// Under what the first answer of a request stands.
struct Key {
    caller: String,
    operation: &'static str,
    id: RowId,
    content: String,
}

impl Key {
    fn of<O: Declared>(admitted: &Admitted<O>, request: &impl Wire) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or_else(|| Fault::invalid("key"))?;
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.full_name,
            id: IdempotencyKey::parse(key.as_str())
                .map_err(Fault::General)?
                .row(),
            content: request.write().to_string(),
        })
    }

    async fn first<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, self.id, &*self.content);
        let found = tx.optional::<TakeKey>(params).await?;
        match found.ok_or(Fault::Damaged("answer"))? {
            (word, None) if word == "new" => Ok(None),
            (word, Some(kept)) if word == "same" => {
                let value = serde_json::from_str(&kept).map_err(|_| Fault::Damaged("answer"))?;
                let answer = A::accept(value).map_err(|_| Fault::Damaged("answer"))?;
                Ok(Some(answer))
            }
            (word, _) if word == "key_reused" => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(Fault::Damaged("answer")),
        }
    }

    async fn keep(&self, tx: &mut Tx<'_>, answer: &impl Wire) -> Result<(), Fault> {
        let kept = answer.write().to_string();
        let params = (
            &*self.caller,
            self.operation,
            self.id,
            &*self.content,
            &*kept,
        );
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }
}

/// Carries a change out unless its key has an answer already.
macro_rules! once {
    ($tx:expr, $admitted:expr, $request:expr, $work:expr) => {
        async {
            let key = Key::of($admitted, $request)?;
            if let Some(first) = key.first($tx).await? {
                return Ok(first);
            }
            let answer = $work.await?;
            key.keep($tx, &answer).await?;
            Ok::<_, Fault>(answer)
        }
        .await
        .map_err(stop)
    };
}

/// What a change of effect `acts` answers when its transaction did not end well. What nobody
/// knows stays unknown.
fn halted(stopped: Stop, to_read: Option<ToRead>) -> Halt<WalletError> {
    match stopped {
        Stop::Refused(refused) => Halt::Passed(*refused),
        Stop::Database(error @ kit_db::DbError::OutcomeUnknown { .. }) => match to_read {
            Some(read) => Halt::Unknown(
                Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, read).with_cause(error),
            ),
            None => Halt::Passed(Refused::from(Failure::internal(error))),
        },
        Stop::Database(error) => Halt::Passed(Refused::from(passed(error))),
        // The interface has no first part.
        Stop::First(_) => Halt::Passed(Refused::from(Failure::from(GeneralError::NotAllowed))),
    }
}

fn record(id: &impl ToString) -> Option<ToRead> {
    RecordId::parse(&id.to_string()).map(ToRead::from)
}

type Writing<'a> = <DbStore as Store>::Transaction<'a>;

macro_rules! read {
    ($me:ident, $ctx:ident, $name:literal, |$tx:ident| $work:expr) => {{
        let cause = Cause::operation($name);
        let boundary = Boundary::new($name, "read", Moment::BeforeChange);
        $me.wallets.boundaries.step_boundary(boundary);
        let done = $ctx.transaction_boxed(cause, |$tx| {
            Box::pin(async move { $work.await.map_err(stop) })
        });
        done.await.map_err(refusal)
    }};
}

macro_rules! act {
    ($me:ident, $ctx:ident, $admitted:ident, $request:ident, $method:ident, $read:expr
        $(, $more:expr)?) => {{
        let to_read = $read;
        let cause_name = concat!("wallet.", stringify!($method));
        let cause = Cause::operation(cause_name);
        let wallets = &$me.wallets;
        let request = &$request;
        let boundary = Boundary::new(cause_name, "store", Moment::BeforeChange);
        $me.wallets.boundaries.step_boundary(boundary);
        let done = $ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move {
                once!(
                    tx,
                    $admitted,
                    request,
                    wallets.$method(tx, $admitted, request $(, $more)?)
                )
            })
        });
        done.await.map_err(|stopped| halted(stopped, to_read))
    }};
}

impl WalletApi for NativeWallets {
    type Store = DbStore;

    async fn open(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Open>,
        request: OpenRequest,
    ) -> Result<OpenResponse, Halt<WalletError>> {
        let owner = request.owner_ref.as_ref().and_then(record);
        act!(self, ctx, admitted, request, open_for, owner)
    }

    async fn answer_invitation(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::AnswerInvitation>,
        request: AnswerInvitationRequest,
    ) -> Result<AnswerInvitationResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.invitation_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn set_holders(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::SetHolders>,
        request: SetHoldersRequest,
    ) -> Result<SetHoldersResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.holders_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn get(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Get>,
        request: GetRequest,
    ) -> Result<GetResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.Get", |tx| wallets
            .get_for(tx, admitted, request))
    }

    async fn list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::List>,
        request: ListRequest,
    ) -> Result<ListResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.List", |tx| wallets
            .list_for(tx, admitted, request))
    }

    async fn get_balance(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetBalance>,
        request: GetBalanceRequest,
    ) -> Result<GetBalanceResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.GetBalance", |tx| wallets
            .get_balance_for(tx, admitted, request))
    }

    async fn list_entries(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListEntries>,
        request: ListEntriesRequest,
    ) -> Result<ListEntriesResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.ListEntries", |tx| wallets
            .list_entries_for(tx, admitted, request))
    }

    async fn set_restriction(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetRestriction>,
        request: SetRestrictionRequest,
    ) -> Result<SetRestrictionResponse, Halt<WalletError>> {
        let read = record(&request.wallet_id);
        act!(self, ctx, admitted, request, restriction_for, read)
    }

    async fn lift_restriction(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::LiftRestriction>,
        request: LiftRestrictionRequest,
    ) -> Result<LiftRestrictionResponse, Halt<WalletError>> {
        let read = record(&request.restriction_id.as_str());
        act!(self, ctx, admitted, request, lifting_for, read)
    }

    async fn reactivate(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::Reactivate>,
        request: ReactivateRequest,
    ) -> Result<ReactivateResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.reactivating_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn claim(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::Claim>,
        request: ClaimRequest,
    ) -> Result<ClaimResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.claiming_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn decide_claim(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::DecideClaim>,
        request: DecideClaimRequest,
    ) -> Result<DecideClaimResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.deciding_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn release_estate(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::ReleaseEstate>,
        request: ReleaseEstateRequest,
    ) -> Result<ReleaseEstateResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.releasing_estate_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn release_hand_over(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::ReleaseHandOver>,
        request: ReleaseHandOverRequest,
    ) -> Result<ReleaseHandOverResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.releasing_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn list_unclaimed(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListUnclaimed>,
        request: ListUnclaimedRequest,
    ) -> Result<ListUnclaimedResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.ListUnclaimed", |tx| wallets
            .unclaimed_list(tx, request))
    }

    async fn get_unclaimed(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetUnclaimed>,
        request: GetUnclaimedRequest,
    ) -> Result<GetUnclaimedResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.GetUnclaimed", |tx| async {
            let item = wallets.unclaimed_item(tx, &request.item_id).await?;
            Ok::<_, Fault>(GetUnclaimedResponse { item })
        })
    }

    async fn get_estate(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetEstate>,
        request: GetEstateRequest,
    ) -> Result<GetEstateResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.GetEstate", |tx| async {
            let estate = wallets.estate(tx, &request.estate_id).await?;
            Ok::<_, Fault>(GetEstateResponse { estate })
        })
    }

    async fn close(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Close>,
        request: CloseRequest,
    ) -> Result<CloseResponse, Halt<WalletError>> {
        let read = record(&request.wallet_id);
        // A repeat gets its first answer also while another module is silent.
        let closing = admitted.principal().calling_module();
        let ties = &self.wallets.ties(&[request.wallet_id], closing).await;
        act!(self, ctx, admitted, request, closing_for, read, ties)
    }

    async fn put_statement(
        &self,
        tx: &mut Writing<'_>,
        admitted: &Admitted<op::PutStatement>,
        request: PutStatementRequest,
    ) -> Result<PutStatementResponse, Refusal<WalletError>> {
        once!(
            tx,
            admitted,
            &request,
            self.wallets.statement_for(tx, admitted, &request)
        )
        .map_err(refusal)
    }

    async fn get_safeguarding(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetSafeguarding>,
        request: GetSafeguardingRequest,
    ) -> Result<GetSafeguardingResponse, Refusal<WalletError>> {
        let (wallets, request) = (&self.wallets, &request);
        read!(self, ctx, "wallet.GetSafeguarding", |tx| async {
            let found = wallets
                .stored_proof(tx, request.currency, request.business_date, request.version)
                .await?;
            Ok::<_, Fault>(GetSafeguardingResponse { proof: found.0 })
        })
    }

    async fn run_safeguarding(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RunSafeguarding>,
        request: RunSafeguardingRequest,
    ) -> Result<RunSafeguardingResponse, Halt<WalletError>> {
        // The banks are asked outside the transaction.
        let balances = self.wallets.read_banks(request.currency).await;
        let (wallets, request, balances) = (&self.wallets, &request, &balances);
        let cause = Cause::operation("wallet.RunSafeguarding");
        let boundary = Boundary::new("wallet.RunSafeguarding", "store", Moment::BeforeChange);
        self.wallets.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move {
                once!(tx, admitted, request, async {
                    if !balances.complete() {
                        let after = core::time::Duration::from_secs(60);
                        return Err(Fault::General(GeneralError::DependencyUnavailable {
                            after,
                        }));
                    }
                    let kind = WalletProofKind::OnDemand;
                    let proof = wallets
                        .prove_now(tx, request.currency, kind, balances)
                        .await?;
                    Ok::<_, Fault>(RunSafeguardingResponse { proof })
                })
            })
        });
        done.await.map_err(|stopped| halted(stopped, None))
    }
}

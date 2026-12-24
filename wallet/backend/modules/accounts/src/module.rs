// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. One that is not built yet answers `FeatureDisabled`: its line leaves
//! the list when its function is written.

//! The operations of the interface. Those of later steps answer `FeatureDisabled`.

use kit_contract::{Admitted, DbStore, Declared, Halt, Refusal, Store};
use kit_db::{Cause, Context};

use crate::{
    AccountApi, AccountError, AccountModule, GetEntryRequest, GetEntryResponse,
    GetPreferencesRequest, GetPreferencesResponse, GetReceiptRequest, GetReceiptResponse,
    GetRequest, GetResponse, GetStatementRequest, GetStatementResponse, ImportEntriesRequest,
    ImportEntriesResponse, LinkBankAccountRequest, LinkBankAccountResponse,
    ListBankAccountsRequest, ListBankAccountsResponse, ListDocumentsRequest, ListDocumentsResponse,
    ListEntriesRequest, ListEntriesResponse, ListRequest, ListResponse, PrepareDocumentRequest,
    PrepareDocumentResponse, PrepareTopUpRequest, PrepareTopUpResponse, RebuildIndexRequest,
    RebuildIndexResponse, RequestMiniStatementRequest, RequestMiniStatementResponse,
    RequestStatementRequest, RequestStatementResponse, SearchRequest, SearchResponse,
    SetHiddenRequest, SetHiddenResponse, SetNicknameRequest, SetNicknameResponse, SetNoteRequest,
    SetNoteResponse, SetOrderRequest, SetOrderResponse, SetPreferencesRequest,
    SetPreferencesResponse, ShareRequest, ShareResponse, UnlinkBankAccountRequest,
    UnlinkBankAccountResponse, VerifyDocumentRequest, VerifyDocumentResponse, op,
};

use crate::fault::Fault;
use crate::store::Once;
use crate::view::{Use, link_in, not_viewer, whose};

type Tx<'t> = <DbStore as Store>::Transaction<'t>;

/// The party of a change that only a customer asks for.
fn own<O: Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    whose(admitted)?.ok_or_else(Fault::not_found)
}

/// Runs a change once for its key: the first answer is given again.
macro_rules! once {
    ($self:ident, $tx:ident, $admitted:ident, $request:ident, $work:expr) => {{
        let key = Once::of($self, $admitted, &$request)?;
        if let Some(first) = key.first($self, $tx).await? {
            return Ok(first);
        }
        let answer = $work;
        key.keep($self, $tx, &answer).await?;
        Ok(answer)
    }};
}

/// An operation of a later step. A viewer is refused first, and another's account does not
/// exist.
async fn later<A>(tx: &mut Tx<'_>, account: &str, party: Option<String>) -> Result<A, Fault> {
    let link = link_in(tx, account, party.as_deref()).await?;
    not_viewer(&link)?;
    Err(Fault::unbuilt())
}

impl AccountApi for AccountModule {
    type Store = DbStore;

    async fn list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::List>,
        request: ListRequest,
    ) -> Result<ListResponse, Refusal<AccountError>> {
        Ok(self.view(ctx, whose(admitted)?, request).await?)
    }

    async fn get(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Get>,
        request: GetRequest,
    ) -> Result<GetResponse, Refusal<AccountError>> {
        let party = whose(admitted)?;
        let account = request.account_id.to_string();
        let (account, holds) = self.one(ctx, &account, party.as_deref()).await?;
        Ok(GetResponse { account, holds })
    }

    async fn list_entries(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListEntries>,
        request: ListEntriesRequest,
    ) -> Result<ListEntriesResponse, Refusal<AccountError>> {
        Ok(self.history(ctx, whose(admitted)?, request).await?)
    }

    async fn get_entry(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetEntry>,
        request: GetEntryRequest,
    ) -> Result<GetEntryResponse, Refusal<AccountError>> {
        Ok(self
            .one_entry(ctx, whose(admitted)?, &request.entry_id)
            .await?)
    }

    async fn search(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Search>,
        request: SearchRequest,
    ) -> Result<SearchResponse, Refusal<AccountError>> {
        Ok(self.find(ctx, whose(admitted)?, request).await?)
    }

    async fn get_receipt(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetReceipt>,
        request: GetReceiptRequest,
    ) -> Result<GetReceiptResponse, Refusal<AccountError>> {
        Ok(self.receipt(ctx, whose(admitted)?, request).await?)
    }

    async fn verify_document(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::VerifyDocument>,
        request: VerifyDocumentRequest,
    ) -> Result<VerifyDocumentResponse, Refusal<AccountError>> {
        Ok(self.verify(ctx, request).await?)
    }

    async fn request_statement(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestStatement>,
        request: RequestStatementRequest,
    ) -> Result<RequestStatementResponse, Refusal<AccountError>> {
        let account = request.account_id.to_string();
        Ok(later(tx, &account, whose(admitted)?).await?)
    }

    #[expect(clippy::unused_async_trait_impl, reason = "the trait is asynchronous")]
    async fn get_statement(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetStatement>,
        request: GetStatementRequest,
    ) -> Result<GetStatementResponse, Refusal<AccountError>> {
        let _ = (ctx, admitted, request);
        Err(Fault::unbuilt().into())
    }

    async fn prepare_document(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareDocument>,
        request: PrepareDocumentRequest,
    ) -> Result<PrepareDocumentResponse, Refusal<AccountError>> {
        let account = request.account_id.to_string();
        Ok(later(tx, &account, whose(admitted)?).await?)
    }

    /// Refused: the approval names a hash of a content that the module cannot make from the
    /// request, so it cannot tell whether the person has approved this account.
    #[expect(clippy::unused_async_trait_impl, reason = "the trait is asynchronous")]
    async fn link_bank_account(
        &self,
        _: &mut Context,
        _: &Admitted<op::LinkBankAccount>,
        _: LinkBankAccountRequest,
    ) -> Result<LinkBankAccountResponse, Halt<AccountError>> {
        Err(Fault::unbuilt().into())
    }

    async fn unlink_bank_account(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::UnlinkBankAccount>,
        request: UnlinkBankAccountRequest,
    ) -> Result<UnlinkBankAccountResponse, Refusal<AccountError>> {
        let party = own(admitted)?;
        once!(self, tx, admitted, request, {
            let account = request.account_id.to_string();
            let account = self.unlink(tx, &party, &account).await?;
            UnlinkBankAccountResponse { account }
        })
    }

    async fn set_nickname(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetNickname>,
        request: SetNicknameRequest,
    ) -> Result<SetNicknameResponse, Refusal<AccountError>> {
        let party = own(admitted)?;
        once!(self, tx, admitted, request, {
            let account = request.account_id.to_string();
            let name = request.nickname.as_ref();
            let account = self.nickname(tx, &party, &account, name).await?;
            SetNicknameResponse { account }
        })
    }

    async fn set_hidden(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetHidden>,
        request: SetHiddenRequest,
    ) -> Result<SetHiddenResponse, Refusal<AccountError>> {
        let party = own(admitted)?;
        once!(self, tx, admitted, request, {
            let account = request.account_id.to_string();
            let account = self.hide(tx, &party, &account, request.hidden).await?;
            SetHiddenResponse { account }
        })
    }

    async fn set_order(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetOrder>,
        request: SetOrderRequest,
    ) -> Result<SetOrderResponse, Refusal<AccountError>> {
        let party = own(admitted)?;
        once!(self, tx, admitted, request, {
            self.order(tx, &party, &request).await?;
            SetOrderResponse {
                account_ids: request.account_ids.clone(),
            }
        })
    }

    async fn set_note(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetNote>,
        request: SetNoteRequest,
    ) -> Result<SetNoteResponse, Halt<AccountError>> {
        let party = own(admitted)?;
        let once = Once::of(self, admitted, &request)?;
        let answer = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.SetNote"), |tx| {
                let (once, party, request) = (&once, &party, &request);
                Box::pin(async move {
                    if let Some(first) = once.first(self, tx).await? {
                        return Ok(first);
                    }
                    let note = request.note.as_ref().map(|n| n.reveal_for(&Use).as_str());
                    self.note(tx, party, &request.entry_id, note).await?;
                    let answer = SetNoteResponse {
                        entry_id: request.entry_id.clone(),
                    };
                    once.keep(self, tx, &answer).await?;
                    Ok(answer)
                })
            })
            .await?;
        Ok(answer)
    }

    async fn get_preferences(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPreferences>,
        request: GetPreferencesRequest,
    ) -> Result<GetPreferencesResponse, Refusal<AccountError>> {
        let _ = request;
        let preferences = self.preferences(ctx, own(admitted)?).await?;
        Ok(GetPreferencesResponse { preferences })
    }

    async fn set_preferences(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetPreferences>,
        request: SetPreferencesRequest,
    ) -> Result<SetPreferencesResponse, Refusal<AccountError>> {
        let party = own(admitted)?;
        once!(self, tx, admitted, request, {
            self.prefer(tx, &party, &request.preferences).await?;
            SetPreferencesResponse {
                preferences: request.preferences.clone(),
            }
        })
    }

    async fn share(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Share>,
        request: ShareRequest,
    ) -> Result<ShareResponse, Refusal<AccountError>> {
        let party = whose(admitted)?;
        let account = request.account_id.to_string();
        let link = crate::view::link_of(ctx, &account, party.as_deref()).await?;
        not_viewer(&link)?;
        Err(Fault::unbuilt().into())
    }

    async fn prepare_top_up(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareTopUp>,
        request: PrepareTopUpRequest,
    ) -> Result<PrepareTopUpResponse, Refusal<AccountError>> {
        let account = request.bank_account_id.to_string();
        Ok(later(tx, &account, whose(admitted)?).await?)
    }

    async fn request_mini_statement(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestMiniStatement>,
        request: RequestMiniStatementRequest,
    ) -> Result<RequestMiniStatementResponse, Refusal<AccountError>> {
        let account = request.account_id.to_string();
        Ok(later(tx, &account, whose(admitted)?).await?)
    }

    async fn list_documents(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDocuments>,
        request: ListDocumentsRequest,
    ) -> Result<ListDocumentsResponse, Refusal<AccountError>> {
        Ok(self.documents(ctx, whose(admitted)?, request).await?)
    }

    async fn list_bank_accounts(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListBankAccounts>,
        request: ListBankAccountsRequest,
    ) -> Result<ListBankAccountsResponse, Refusal<AccountError>> {
        let _ = request;
        let party = admitted.principal().party().ok_or_else(Fault::not_found)?;
        Ok(self.linkable(ctx, party).await?)
    }

    async fn import_entries(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ImportEntries>,
        request: ImportEntriesRequest,
    ) -> Result<ImportEntriesResponse, Refusal<AccountError>> {
        once!(
            self,
            tx,
            admitted,
            request,
            self.import(tx, &request).await?
        )
    }

    async fn rebuild_index(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RebuildIndex>,
        request: RebuildIndexRequest,
    ) -> Result<RebuildIndexResponse, Halt<AccountError>> {
        let once = Once::of(self, admitted, &request)?;
        let first = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.RebuildIndex"), |tx| {
                let once = &once;
                Box::pin(async move { once.first::<RebuildIndexResponse>(self, tx).await })
            })
            .await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let account = request.account_id.to_string();
        let link = crate::view::link_of(ctx, &account, None).await?;
        let answer = RebuildIndexResponse {
            as_of: self.repair(ctx, &link, None).await?,
            account_id: request.account_id,
        };
        let answer = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.RebuildIndex"), |tx| {
                let (once, answer) = (&once, &answer);
                Box::pin(async move {
                    // Building twice at once changes nothing more; the first answer stands.
                    if let Some(first) = once.first(self, tx).await? {
                        return Ok(first);
                    }
                    once.keep(self, tx, answer).await?;
                    Ok(answer.clone())
                })
            })
            .await?;
        Ok(answer)
    }
}

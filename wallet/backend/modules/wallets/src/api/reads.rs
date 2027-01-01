// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The reads of the interface. A person sees only what this person holds; for everything else
//! the answer is that of a wallet that does not exist (WAL-011).

use kit_contract::{Admitted, Caller, Declared, Token};
use kit_db::{RowId, Tx};
use kit_ids::{PartyId, WalletId};

use super::views::quiet;
use crate::provider::ProviderEntriesRequest;
use crate::queries::{ByHolder, ByNumber, ByOwner, IsHolder};
use crate::{
    Fault, GetBalanceRequest, GetBalanceResponse, GetRequest, GetResponse, ListEntriesRequest,
    ListEntriesResponse, ListRequest, ListResponse, WalletKind, WalletState, Wallets,
};

/// The right of an adult to look for another adult (PTY-121).
const HELPS: &str = "help.view";

/// The person whose wallets the call reads; nothing for a module or a member of staff. An adult
/// who acts for another adult sees the wallets of that one instead of the own; whoever acts for
/// somebody with another right sees the own ones only.
///
/// # Errors
/// `NotFound` for somebody helped who is no person: the own wallets are not shown instead.
fn customer<O: Declared>(admitted: &Admitted<O>) -> Result<Option<PartyId>, Fault> {
    let principal = admitted.principal();
    let helped = principal.acting_for().filter(|acting| acting.holds(HELPS));
    match helped.map(|acting| PartyId::parse(acting.whom().as_str())) {
        Some(Ok(whom)) => Ok(Some(whom)),
        Some(Err(_)) => Err(Fault::not_found()),
        None => Ok(principal.party()),
    }
}

impl Wallets {
    async fn may_see<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        wallet: WalletId,
    ) -> Result<(), Fault> {
        let Some(party) = customer(admitted)? else {
            return Ok(());
        };
        let id = RowId::new(wallet.to_bytes());
        let held = tx.optional::<IsHolder>((id, &party.to_string())).await?;
        held.map(|_| ()).ok_or_else(Fault::not_found)
    }

    pub(super) async fn get_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &GetRequest,
    ) -> Result<GetResponse, Fault> {
        self.may_see(tx, admitted, request.wallet_id).await?;
        let wallet = self.view(tx, request.wallet_id).await?;
        let mut restrictions = self.restrictions_of(tx, &wallet).await?;
        // Only staff learn more than the side and the class.
        if admitted.principal().staff_id().is_none() {
            restrictions = restrictions.into_iter().map(quiet).collect();
        }
        Ok(GetResponse {
            holders: self.holders_of(tx, wallet.id).await?,
            wallet,
            restrictions,
        })
    }

    pub(super) async fn get_balance_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &GetBalanceRequest,
    ) -> Result<GetBalanceResponse, Fault> {
        self.may_see(tx, admitted, request.wallet_id).await?;
        Ok(GetBalanceResponse {
            balance: self.balance_view(tx, request.wallet_id).await?,
        })
    }

    pub(super) async fn list_entries_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &ListEntriesRequest,
    ) -> Result<ListEntriesResponse, Fault> {
        self.may_see(tx, admitted, request.wallet_id).await?;
        let asked = ProviderEntriesRequest {
            wallet_id: request.wallet_id,
            from_date: request.from_date,
            to_date: request.to_date,
            page_size: request.page_size,
            page_token: request.page_token.clone(),
        };
        let page = self.entries(tx, &asked).await?;
        Ok(ListEntriesResponse {
            entries: page.entries,
            next_page_token: page.next_page_token,
            as_of: self.clock.now(),
        })
    }

    pub(super) async fn list_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &ListRequest,
    ) -> Result<ListResponse, Fault> {
        let size = request.page_size.unwrap_or(20).clamp(1, 100);
        let size = usize::try_from(size).map_err(|_| Fault::invalid("page_size"))?;
        let limit = i64::try_from(size.saturating_add(1)).map_err(|_| Fault::Damaged("size"))?;
        let kind = request.kind.map(WalletKind::code);
        let currency = request.currency.map(|currency| currency.code().to_owned());
        let state = request.state.map(WalletState::code);
        let after = request
            .page_token
            .as_ref()
            .map(|token| WalletId::parse(token.as_str()).map_err(|_| Fault::invalid("page_token")));
        let after = after.transpose()?.map(|id| RowId::new(id.to_bytes()));
        let owner = request.owner_ref.as_ref().map(ToString::to_string);
        let party = request.party_id.map(|party| party.to_string());
        if let Some(own) = customer(admitted)?.map(|own| own.to_string()) {
            let named = party.iter().chain(owner.iter());
            if named.into_iter().any(|other| *other != own) {
                return Err(Fault::not_found());
            }
        }
        if let Some(number) = &request.number {
            // Who only holds a number may not learn from it whose it is: people do not search so.
            let others = party.is_some() || owner.is_some() || kind.is_some();
            let others = others || currency.is_some() || state.is_some() || after.is_some();
            if others || admitted.principal().caller() != Caller::System {
                return Err(Fault::invalid("number"));
            }
            let found = tx.optional::<ByNumber>((number.as_str(),)).await?;
            let ids: Vec<RowId> = found.into_iter().map(|(id,)| id).collect();
            return Ok(ListResponse {
                wallets: self.views(tx, &ids).await?,
                next_page_token: None,
                as_of: self.clock.now(),
            });
        }
        let filter = (kind, currency.as_deref(), state, after, limit);
        let found = match (party, owner) {
            (Some(party), None) => {
                let params = (&*party, filter.0, filter.1, filter.2, filter.3, filter.4);
                tx.all::<ByHolder>(params).await?
            }
            (None, Some(owner)) => {
                let params = (&*owner, filter.0, filter.1, filter.2, filter.3, filter.4);
                tx.all::<ByOwner>(params).await?
            }
            _ => return Err(Fault::invalid("party_id")),
        };
        let ids: Vec<RowId> = found.iter().take(size).map(|(id,)| *id).collect();
        let wallets = self.views(tx, &ids).await?;
        let more = found.len() > size;
        let last = wallets.last().filter(|_| more);
        let next = last.map(|wallet| Token::parse(&wallet.id.to_string()));
        let next = next.transpose().map_err(|_| Fault::Damaged("token"))?;
        Ok(ListResponse {
            wallets,
            next_page_token: next,
            as_of: self.clock.now(),
        })
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What each change of the provider does, inside the transaction of its stored answer.

use core::future::Future;

use kit_contract::Wire;
use kit_db::Tx;
use kit_errors::{GeneralError, RecordId, ToRead};
use kit_ids::{PartyId, WalletId};
use ledger::{Intent, LedgerPosting, ListAccountsRequest, StoredJournal};

use super::NativeProvider;
use crate::provider::{
    CaptureHoldRequest, PlaceHoldRequest, PlaceHoldResponse, PostRequest, ProviderBalance,
    ProviderHoldFor, ProviderLine, ProviderPlace, ProviderPosting, ProviderRelease,
    ReleaseHoldRequest, ReleaseHoldResponse, ReverseRequest,
};
use crate::{Fault, Line, Place};

/// One change of the provider.
pub(super) trait Change: Wire + Send + Sync {
    /// Its answer.
    type Answer: Wire + Send + Sync;

    /// Checks and changes.
    fn carry(
        &self,
        provider: &NativeProvider,
        tx: &mut Tx<'_>,
        intent: &Intent,
        confirmed: &[PartyId],
    ) -> impl Future<Output = Result<Self::Answer, Fault>> + Send;

    /// What the caller reads if nobody knows the outcome.
    fn to_read(&self) -> Option<ToRead>;
}

impl NativeProvider {
    /// The account that a line names by its code and owner; exactly one must fit.
    pub(crate) async fn line(&self, tx: &mut Tx<'_>, line: &ProviderLine) -> Result<Line, Fault> {
        let place = match &line.place {
            ProviderPlace::Wallet(wallet) => Place::Wallet(*wallet),
            ProviderPlace::Account(named) => {
                let request = ListAccountsRequest {
                    code: Some(named.account_code.clone()),
                    class: None,
                    owner_ref: named.owner_ref.clone(),
                    currency: Some(line.amount.currency()),
                    status: None,
                    page_size: Some(100),
                    page_token: None,
                    order_by: None,
                };
                let ledger = &self.wallets.ledger;
                let listed = ledger.list_accounts(&mut *tx, &request).await?;
                let mut fit = listed.accounts.iter();
                let mut fit = fit.by_ref().filter(|a| a.owner_ref == named.owner_ref);
                match (fit.next(), fit.next(), &listed.next_page_token) {
                    (Some(account), None, None) => Place::Account(account.id),
                    _ => return Err(Fault::invalid("lines")),
                }
            }
        };
        Ok(Line {
            place,
            side: line.side,
            amount: line.amount,
        })
    }

    async fn lines(&self, tx: &mut Tx<'_>, lines: &[ProviderLine]) -> Result<Vec<Line>, Fault> {
        let mut all = Vec::with_capacity(lines.len());
        for line in lines {
            all.push(self.line(tx, line).await?);
        }
        Ok(all)
    }

    /// The posting with the balances of the wallets that it has changed.
    async fn posted(
        &self,
        tx: &mut Tx<'_>,
        journal: &StoredJournal,
        lines: &[Line],
    ) -> Result<ProviderPosting, Fault> {
        let mut wallets: Vec<WalletId> = Vec::new();
        for line in lines {
            if let Place::Wallet(wallet) = line.place
                && !wallets.contains(&wallet)
            {
                wallets.push(wallet);
            }
        }
        let mut balances = Vec::with_capacity(wallets.len());
        for wallet_id in wallets {
            let balance = self.wallets.balance(tx, wallet_id).await?;
            balances.push(ProviderBalance {
                wallet_id,
                booked: balance.booked,
                available: balance.available,
            });
        }
        Ok(ProviderPosting {
            posting_id: journal.id,
            booked_at: journal.posted_at,
            balances,
        })
    }
}

/// The request names no rule: it is the first version of the rule of its type.
fn rule_of(kind: &kit_contract::Code) -> Result<kit_contract::Code, Fault> {
    let rule = format!("{}:1", kind.as_str());
    kit_contract::Code::parse(&rule).map_err(|_| Fault::invalid("type"))
}

fn posting(
    movement_id: kit_ids::MovementId,
    kind: &kit_contract::Code,
    intent: &Intent,
    value_date: Option<kit_ids::BusinessDate>,
) -> Result<LedgerPosting, Fault> {
    Ok(LedgerPosting {
        source_key: intent.key.clone(),
        movement_id,
        rule: rule_of(kind)?,
        kind: kind.clone(),
        reverses: None,
        business_date: None,
        value_date,
        lines: Vec::new(),
        captures: Vec::new(),
    })
}

impl Change for PlaceHoldRequest {
    type Answer = PlaceHoldResponse;

    async fn carry(
        &self,
        provider: &NativeProvider,
        tx: &mut Tx<'_>,
        intent: &Intent,
        confirmed: &[PartyId],
    ) -> Result<PlaceHoldResponse, Fault> {
        // Prolonging and holds for a restriction are not offered yet.
        if self.hold_id.is_some() {
            return Err(Fault::invalid("hold_id"));
        }
        let ProviderHoldFor::Movement(movement) = self.held_for else {
            return Err(Fault::invalid("held_for"));
        };
        let hold_id = provider
            .wallets
            .place_hold(
                tx,
                intent,
                self.wallet_id,
                self.amount,
                movement,
                self.reason_code,
                self.expires_at,
                confirmed,
            )
            .await?;
        let balance = provider.wallets.balance(tx, self.wallet_id).await?;
        Ok(PlaceHoldResponse {
            hold_id,
            available: balance.available,
        })
    }

    fn to_read(&self) -> Option<ToRead> {
        match self.held_for {
            ProviderHoldFor::Movement(movement) => Some(movement.into()),
            ProviderHoldFor::Restriction(_) => None,
        }
    }
}

impl Change for CaptureHoldRequest {
    type Answer = ProviderPosting;

    async fn carry(
        &self,
        provider: &NativeProvider,
        tx: &mut Tx<'_>,
        intent: &Intent,
        _: &[PartyId],
    ) -> Result<ProviderPosting, Fault> {
        let lines = provider.lines(tx, &self.lines).await?;
        let new = posting(self.movement_id, &self.r#type, intent, None)?;
        let journal = provider
            .wallets
            .capture_hold(tx, intent, self.hold_id, new, &lines, self.release_rest)
            .await?;
        provider.posted(tx, &journal, &lines).await
    }

    fn to_read(&self) -> Option<ToRead> {
        Some(self.movement_id.into())
    }
}

impl Change for ReleaseHoldRequest {
    type Answer = ReleaseHoldResponse;

    async fn carry(
        &self,
        provider: &NativeProvider,
        tx: &mut Tx<'_>,
        intent: &Intent,
        _: &[PartyId],
    ) -> Result<ReleaseHoldResponse, Fault> {
        let amount = match self.part {
            ProviderRelease::Amount(amount) => Some(amount),
            ProviderRelease::All(true) => None,
            ProviderRelease::All(false) => return Err(Fault::invalid("part")),
        };
        let wallet = provider.wallets.wallet_of(tx, self.hold_id).await?;
        provider
            .wallets
            .release_hold(tx, intent, self.hold_id, amount)
            .await?;
        let balance = provider.wallets.balance(tx, wallet).await?;
        Ok(ReleaseHoldResponse {
            available: balance.available,
        })
    }

    fn to_read(&self) -> Option<ToRead> {
        RecordId::parse(&self.hold_id.to_string()).map(ToRead::from)
    }
}

impl Change for PostRequest {
    type Answer = ProviderPosting;

    async fn carry(
        &self,
        provider: &NativeProvider,
        tx: &mut Tx<'_>,
        intent: &Intent,
        confirmed: &[PartyId],
    ) -> Result<ProviderPosting, Fault> {
        let lines = provider.lines(tx, &self.lines).await?;
        let new = posting(
            self.movement_id,
            &self.r#type,
            intent,
            Some(self.value_date),
        )?;
        let journal = provider
            .wallets
            .post(tx, intent, new, &lines, confirmed)
            .await?;
        provider.posted(tx, &journal, &lines).await
    }

    fn to_read(&self) -> Option<ToRead> {
        Some(self.movement_id.into())
    }
}

/// Only a whole posting is taken back: the ledger knows no part of a reversal. The reason is
/// part of the content under the key and is kept by the caller.
impl Change for ReverseRequest {
    type Answer = ProviderPosting;

    async fn carry(
        &self,
        provider: &NativeProvider,
        tx: &mut Tx<'_>,
        intent: &Intent,
        _: &[PartyId],
    ) -> Result<ProviderPosting, Fault> {
        if !self.lines.is_empty() {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        }
        let wallets = &provider.wallets;
        let (journal, lines) = wallets.reverse(tx, intent, self.posting_id).await?;
        provider.posted(tx, &journal, &lines).await
    }

    fn to_read(&self) -> Option<ToRead> {
        RecordId::parse(&self.posting_id.to_string()).map(ToRead::from)
    }
}

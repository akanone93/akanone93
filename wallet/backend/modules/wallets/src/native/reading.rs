// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the provider reads: the entries of a wallet and what became of a change.

use super::once::split;
use core::time::Duration;

use kit_contract::{Code, Wire};
use kit_db::{IdempotencyKey, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{BusinessDate, LedgerAccountId};
use ledger::{GetJournalRequest, LedgerOrder, LedgerSide, ListLinesRequest, StoredJournal};

use crate::provider::{ProviderEntriesRequest, ProviderEntriesResponse, ProviderResult};
use crate::queries::{ProbeRequest, StoredAnswers};
use crate::{Fault, WalletEntry, WalletEntrySide, Wallets};

/// When a caller may ask again while a first request is still running.
const ASK_AGAIN: Duration = Duration::from_secs(5);

/// The one day that the dates of a request name. A range of several days cannot be listed yet.
fn day(request: &ProviderEntriesRequest) -> Result<Option<BusinessDate>, Fault> {
    match (request.from_date, request.to_date) {
        (None, None) => Ok(None),
        (Some(from), Some(to)) if from == to => Ok(Some(from)),
        _ => Err(Fault::General(GeneralError::FeatureDisabled)),
    }
}

fn answer<A: Wire>(kept: &[u8]) -> Result<A, Fault> {
    let value = serde_json::from_slice(kept).map_err(|_| Fault::Damaged("answer"))?;
    A::read(value).map_err(|_| Fault::Damaged("answer"))
}

impl Wallets {
    /// The entries of a wallet, newest first.
    pub(crate) async fn entries(
        &self,
        tx: &mut Tx<'_>,
        request: &ProviderEntriesRequest,
    ) -> Result<ProviderEntriesResponse, Fault> {
        let business_date = day(request)?;
        let row = self
            .find(tx, RowId::new(request.wallet_id.to_bytes()))
            .await?;
        let account_id = LedgerAccountId::from_bytes(*row.account.as_bytes())
            .map_err(|_| Fault::Damaged("account"))?;
        let asked = ListLinesRequest {
            account_id: Some(account_id),
            movement_id: None,
            code: None,
            business_date,
            page_size: request.page_size,
            page_token: request.page_token.clone(),
            order_by: Some(LedgerOrder::NewestFirst),
        };
        let page = self.ledger.list_lines(&mut *tx, &asked).await?;
        let mut entries = Vec::with_capacity(page.lines.len());
        let mut last: Option<StoredJournal> = None;
        // At most one page of at most 100 journals; the ledger reads them one by one.
        for line in page.lines {
            let journal = match last.take() {
                Some(journal) if journal.id == line.journal_id => journal,
                _ => {
                    let journal_id = line.journal_id;
                    let asked = GetJournalRequest { journal_id };
                    self.ledger.get_journal(&mut *tx, &asked).await?
                }
            };
            let entry_id = Code::parse(&format!("{}:{}", line.journal_id, line.line_no))
                .map_err(|_| Fault::Damaged("entry"))?;
            entries.push(WalletEntry {
                entry_id,
                movement_id: Some(journal.movement_id),
                r#type: journal.kind.clone(),
                side: match line.side {
                    LedgerSide::Debit => WalletEntrySide::Outgoing,
                    LedgerSide::Credit => WalletEntrySide::Incoming,
                },
                amount: line.amount,
                booked_after: line.balance_after.ok_or(Fault::Damaged("balance"))?,
                business_date: journal.business_date,
                value_date: journal.value_date,
                origin: Code::parse("own").map_err(|_| Fault::Damaged("code"))?,
            });
            last = Some(journal);
        }
        Ok(ProviderEntriesResponse {
            entries,
            next_page_token: page.next_page_token,
        })
    }

    /// What became of the change of this module with this key. `NotKnown` only while no first
    /// request with the key is running.
    pub(super) async fn outcome(
        &self,
        tx: &mut Tx<'_>,
        key: &IdempotencyKey,
        module: &str,
    ) -> Result<ProviderResult, Fault> {
        let probe = tx.optional::<ProbeRequest>((key.row(), module)).await?;
        if probe.is_none_or(|(word,)| word != "clear") {
            let after = ASK_AGAIN;
            return Err(Fault::General(GeneralError::DependencyUnavailable {
                after,
            }));
        }
        let mut stored = tx.all::<StoredAnswers>((key.row(), module)).await?;
        if stored.len() > 1 {
            // One key for two different changes names neither of them.
            return Err(Fault::invalid("key"));
        }
        let Some((operation, kept, refused)) = stored.pop() else {
            return Ok(ProviderResult::NotKnown(true));
        };
        let kept = kept.ok_or(Fault::Damaged("answer"))?;
        if refused == Some(true) {
            let code = split(&kept).and_then(|(code, _)| Code::parse(code).ok());
            let code = code.ok_or(Fault::Damaged("refusal"))?;
            return Ok(ProviderResult::Refused(code));
        }
        Ok(match operation.as_str() {
            "wallet.PlaceHold" => ProviderResult::Held(answer(&kept)?),
            "wallet.ReleaseHold" => ProviderResult::Released(answer(&kept)?),
            "wallet.CaptureHold" | "wallet.Post" | "wallet.Reverse" => {
                ProviderResult::Posted(answer(&kept)?)
            }
            _ => return Err(Fault::Damaged("operation")),
        })
    }
}

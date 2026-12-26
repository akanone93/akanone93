// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The last step (wallets.md §4.2, no. 5): own journal on the mirror account, the end of the
//! movement, its events and the changes of the caller in one transaction.

use kit_contract::Code;
use kit_db::{Context, RowId, Tx};
use kit_ids::{Instant, LedgerAccountId, MovementId, WalletId};
use kit_money::{Currency, Money};
use ledger::{LedgerPosting, LedgerPostingLine, LedgerSide, PostRequest};

use super::Connected;
use super::transfer::{ConnectedReversal, ConnectedTransfer, Progress};
use crate::queries::{LastBalance, RunEnd};
use crate::{Fault, WalletBalanceChanged, WalletEvent};

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

fn booking(account_id: LedgerAccountId, side: LedgerSide, amount: Money) -> LedgerPostingLine {
    LedgerPostingLine {
        account_id,
        side,
        amount,
    }
}

impl Connected {
    pub(crate) async fn finish_transfer(
        &self,
        ctx: &mut Context,
        transfer: &ConnectedTransfer,
        parked: Vec<usize>,
    ) -> Result<Progress, Fault> {
        let mirror = self.accounts.mirror;
        let mut lines = Vec::new();
        let mut paid: Option<(Currency, i64)> = None;
        let receivers = transfer
            .receivers
            .iter()
            .enumerate()
            .map(|(nth, (_, amount))| {
                let account = if parked.contains(&nth) {
                    self.accounts.unsettled
                } else {
                    mirror
                };
                (account, *amount)
            });
        for (account, amount) in receivers.chain(transfer.others.iter().copied()) {
            let before = paid.map_or(0, |(_, units)| units);
            let sum = before.checked_add(amount.minor_units());
            paid = Some((amount.currency(), sum.ok_or(Fault::Damaged("amount"))?));
            lines.push(booking(account, LedgerSide::Credit, amount));
        }
        let (currency, units) = paid.ok_or(Fault::Damaged("lines"))?;
        lines.push(booking(
            mirror,
            LedgerSide::Debit,
            Money::new(currency, units),
        ));
        let mut wallets = vec![transfer.payer];
        wallets.extend(transfer.receivers.iter().map(|(wallet, _)| *wallet));
        self.complete(ctx, transfer.movement, &transfer.kind, lines, wallets)
            .await
    }

    pub(crate) async fn finish_reversal(
        &self,
        ctx: &mut Context,
        reversal: &ConnectedReversal,
    ) -> Result<Progress, Fault> {
        let mirror = self.accounts.mirror;
        let lines = vec![
            booking(mirror, LedgerSide::Debit, reversal.amount),
            booking(mirror, LedgerSide::Credit, reversal.amount),
        ];
        let wallets = vec![reversal.from, reversal.to];
        self.complete(ctx, reversal.movement, &reversal.kind, lines, wallets)
            .await
    }

    async fn complete(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        kind: &Code,
        lines: Vec<LedgerPostingLine>,
        wallets: Vec<WalletId>,
    ) -> Result<Progress, Fault> {
        let posting = LedgerPosting {
            source_key: code(&format!("connected:{movement}"))?,
            movement_id: movement,
            rule: code("connected:1")?,
            kind: kind.clone(),
            reverses: None,
            business_date: None,
            value_date: None,
            lines,
            captures: Vec::new(),
        };
        let service = self.clone();
        self.commit(ctx, "complete", move |tx| {
            let (service, posting, wallets) = (service.clone(), posting.clone(), wallets.clone());
            Box::pin(async move {
                let params = (RowId::new(movement.to_bytes()), "completed", None);
                match tx.optional::<RunEnd>(params).await? {
                    Some((word,)) if word == "ended" => return Ok(()),
                    Some((word,)) if word == "done" => {}
                    _ => return Err(Fault::Damaged("run")),
                }
                let request = PostRequest { posting };
                service.wallets.ledger.post(tx, &request).await?;
                for wallet in wallets {
                    let origin = movement.to_string();
                    service.balance_changed(tx, wallet, &origin).await?;
                }
                service.owner.completed(tx, movement).await?;
                Ok(())
            })
        })
        .await?;
        Ok(Progress::Completed)
    }

    /// `wallet.balanceChanged` with the last balance that the provider has stated.
    pub(crate) async fn balance_changed(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        origin: &str,
    ) -> Result<(), Fault> {
        let last = tx
            .optional::<LastBalance>((RowId::new(wallet.to_bytes()),))
            .await?;
        let Some((currency, booked, available, as_of)) = last else {
            return Ok(());
        };
        let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
        let event = WalletBalanceChanged {
            wallet_id: wallet,
            booked: Money::new(currency, booked),
            available: Money::new(currency, available),
            as_of: Instant::from_unix_millis(as_of).map_err(|_| Fault::Damaged("time"))?,
            origin: code(origin)?,
        };
        self.wallets
            .tell(tx, wallet, WalletEvent::BalanceChanged(event))
            .await
    }
}

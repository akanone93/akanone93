// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The posting that uses the hold and the one to each further receiver (`WAL-028`,
//! `WAL-029`).

use kit_db::Context;
use kit_ids::{MovementId, WalletId};
use kit_money::Money;
use ledger::LedgerSide;

use super::steps::{Outcome, Step};
use super::transfer::{ConnectedTransfer, Progress, Refs, line, row, run_row, total};
use super::{Connected, ExitInstruction, RemoteChange, RemoteLine};
use crate::Fault;
use crate::money::Use;
use crate::queries::StepPark;

impl Connected {
    /// From the payer to the single receiver with the rest to the collecting wallet, or all of
    /// it to the collecting wallet.
    fn capture_lines<'a>(
        &'a self,
        refs: &'a Refs,
        amount: Money,
        single: Option<(WalletId, &'a str, Money)>,
    ) -> (Vec<RemoteLine>, &'a str, Money) {
        let collecting = self.accounts.collecting_ref.as_str();
        let mut lines = vec![line(&refs.payer, LedgerSide::Debit, amount)];
        let (to, permitted) = if let Some((_, receiver, part)) = single {
            lines.push(line(receiver, LedgerSide::Credit, part));
            let rest = amount.minor_units().saturating_sub(part.minor_units());
            if rest > 0 {
                let rest = Money::new(amount.currency(), rest);
                lines.push(line(collecting, LedgerSide::Credit, rest));
            }
            (receiver, part)
        } else {
            lines.push(line(collecting, LedgerSide::Credit, amount));
            (collecting, amount)
        };
        (lines, to, permitted)
    }

    /// Step 3: the one posting that uses the hold.
    pub(crate) async fn capture_step(
        &self,
        ctx: &mut Context,
        transfer: &ConnectedTransfer,
        refs: &Refs,
    ) -> Result<Option<Progress>, Fault> {
        let amount = total(transfer)?;
        let movement = transfer.movement;
        let hold = self.hold(ctx, movement).await?;
        let single = match (&transfer.receivers[..], &refs.receivers[..]) {
            ([(wallet, amount)], [receiver]) if !transfer.outside => {
                Some((*wallet, receiver.as_str(), *amount))
            }
            _ => None,
        };
        let (lines, to, permitted) = self.capture_lines(refs, amount, single);
        if let Some((wallet, ..)) = single
            && hold.state == "active"
            && !self.may_receive(ctx, wallet).await?
        {
            return self
                .release_and_fail(ctx, movement, "WLT-1051")
                .await
                .map(Some);
        }
        let change = RemoteChange::Capture {
            hold_ref: hold.reference,
            lines,
        };
        let instruction = ExitInstruction {
            movement,
            step: 3,
            from: refs.payer.clone(),
            to: to.to_owned(),
            amount: permitted,
        };
        let step = Step {
            subject: run_row(movement),
            no: 3,
            operation: "capture",
            content: change.content(),
        };
        match self.drive(ctx, &step, &change, Some(&instruction)).await? {
            Outcome::Done(None) => Ok(None),
            Outcome::Done(Some(answer)) => {
                let wallets = Self::known(transfer, refs);
                self.store_posting(ctx, (step.subject, 3), answer, wallets)
                    .await
                    .map(|()| None)
            }
            Outcome::Denied if !transfer.outside => self
                .release_and_fail(ctx, movement, "GUARD_REFUSED")
                .await
                .map(Some),
            // The hold stays and staff look: the money is promised or has gone outside.
            Outcome::Denied | Outcome::Refused => {
                self.alert(ctx, movement, "capture_refused").await?;
                Ok(Some(Progress::InProgress))
            }
            Outcome::Unknown => Ok(Some(Progress::InProgress)),
        }
    }

    fn known(transfer: &ConnectedTransfer, refs: &Refs) -> Vec<(String, WalletId)> {
        let receivers = transfer.receivers.iter().map(|(wallet, _)| *wallet);
        let mut known: Vec<_> = refs.receivers.iter().cloned().zip(receivers).collect();
        known.push((refs.payer.clone(), transfer.payer));
        known
    }

    /// Step 4: from the collecting wallet to each receiver. Returns the parts that stay
    /// there, or nothing while one outcome is unknown.
    pub(crate) async fn post_steps(
        &self,
        ctx: &mut Context,
        transfer: &ConnectedTransfer,
        refs: &Refs,
    ) -> Result<Option<Vec<usize>>, Fault> {
        let several = transfer.outside || transfer.receivers.len() > 1;
        let (mut parked, mut open) = (Vec::new(), false);
        let receivers = transfer.receivers.iter().zip(&refs.receivers);
        for (nth, ((wallet, amount), receiver)) in receivers.enumerate() {
            if !several {
                break;
            }
            let no = i32::try_from(nth.saturating_add(10)).map_err(|_| Fault::invalid("lines"))?;
            let collecting = self.accounts.collecting_ref.as_str();
            let change = RemoteChange::Post {
                lines: vec![
                    line(collecting, LedgerSide::Debit, *amount),
                    line(receiver, LedgerSide::Credit, *amount),
                ],
            };
            let step = Step {
                subject: run_row(transfer.movement),
                no,
                operation: "post",
                content: change.content(),
            };
            let instruction = ExitInstruction {
                movement: transfer.movement,
                step: no,
                from: collecting.to_owned(),
                to: receiver.clone(),
                amount: *amount,
            };
            self.refuse_blocked(ctx, &step, *wallet).await?;
            match self.drive(ctx, &step, &change, Some(&instruction)).await? {
                Outcome::Done(None) => {}
                Outcome::Done(Some(answer)) => {
                    let known = Self::known(transfer, refs);
                    self.store_posting(ctx, (step.subject, no), answer, known)
                        .await?;
                }
                Outcome::Denied | Outcome::Refused => {
                    self.park(ctx, transfer.movement, no).await?;
                    parked.push(nth);
                }
                Outcome::Unknown => open = true,
            }
        }
        Ok((!open).then_some(parked))
    }

    /// A receiver that was blocked since step 1 gets no posting; a posting already sent is
    /// not stopped any more.
    async fn refuse_blocked(
        &self,
        ctx: &mut Context,
        step: &Step,
        wallet: WalletId,
    ) -> Result<(), Fault> {
        let (subject, no, content) = (step.subject, step.no, step.content.clone());
        let service = self.clone();
        let state = self
            .commit(ctx, "receiver", move |tx| {
                let (service, content) = (service.clone(), content.clone());
                Box::pin(async move {
                    let step = Step {
                        subject,
                        no,
                        operation: "post",
                        content,
                    };
                    Ok(service.record(tx, &step).await?.state)
                })
            })
            .await?;
        if state == "recorded" && !self.may_receive(ctx, wallet).await? {
            self.mark_one(ctx, (subject, no), "refused").await?;
        }
        Ok(())
    }

    async fn may_receive(&self, ctx: &mut Context, wallet: WalletId) -> Result<bool, Fault> {
        let service = self.clone();
        let checked = self
            .commit(ctx, "check receiver", move |tx| {
                let service = service.clone();
                Box::pin(async move {
                    let receiving = Use {
                        wallet: row(wallet),
                        out: false,
                        into: true,
                    };
                    service.wallets.check(tx, &[receiving], &[], true).await
                })
            })
            .await;
        match checked {
            Ok(()) => Ok(true),
            Err(Fault::Refused(_)) => Ok(false),
            Err(fault) => Err(fault),
        }
    }

    async fn park(&self, ctx: &mut Context, movement: MovementId, no: i32) -> Result<(), Fault> {
        let owner = self.owner.clone();
        self.commit(ctx, "park", move |tx| {
            let owner = owner.clone();
            Box::pin(async move {
                tx.optional::<StepPark>((run_row(movement), no)).await?;
                owner.exception(tx, movement, "receiver_refused").await?;
                Ok(())
            })
        })
        .await
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The order of the steps of a movement in connected mode (wallets.md §4.2, WAL-025, WAL-029):
//! hold, payment outside, one posting that uses the hold, one posting for each further receiver,
//! then the own journal. From the first posting on the movement only goes forward.

use kit_contract::Code;
use kit_db::{Context, RowId, Tx};
use kit_ids::{Instant, LedgerAccountId, MovementId, PartyId, WalletId};
use kit_money::Money;
use ledger::LedgerSide;

use super::steps::{Outcome, Step};
use super::{Connected, ExitInstruction, RemoteAnswer, RemoteChange, RemoteLine};
use crate::money::Use;
use crate::queries::{HoldAsk, HoldMove, RemoteWallet, RunBegin, RunEnd};
use crate::{Fault, WalletError};

/// Receivers of one movement; each is a step of its own.
const MOST_RECEIVERS: usize = 80;

/// A movement that pays from one wallet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectedTransfer {
    /// The movement; it is the key of the whole flow.
    pub movement: MovementId,
    /// Type of the movement.
    pub kind: Code,
    /// The paying wallet.
    pub payer: WalletId,
    /// The receiving wallets.
    pub receivers: Vec<(WalletId, Money)>,
    /// Lines of the own ledger that are no wallet: fees, taxes, money that goes outside.
    pub others: Vec<(LedgerAccountId, Money)>,
    /// Whether money goes on to another system before the posting.
    pub outside: bool,
    /// End of the hold.
    pub expires_at: Instant,
    /// The persons who have confirmed.
    pub approved_by: Vec<PartyId>,
}

/// A posting that takes back another one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectedReversal {
    /// The movement of the reversal.
    pub movement: MovementId,
    /// Type of the movement.
    pub kind: Code,
    /// Key of the posting that is taken back.
    pub of_key: String,
    /// The wallet that pays back.
    pub from: WalletId,
    /// The wallet that gets it back.
    pub to: WalletId,
    /// The amount.
    pub amount: Money,
}

/// Where a movement stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Progress {
    /// Booked at the provider and in the own ledger.
    Completed,
    /// Nothing was posted; the code says why.
    Failed(String),
    /// The customer sees "in progress". Call again with the same movement.
    InProgress,
}

/// The wallets of a transfer at the provider.
pub(crate) struct Refs {
    pub(crate) payer: String,
    pub(crate) receivers: Vec<String>,
}

pub(crate) fn down() -> Fault {
    Fault::General(kit_errors::GeneralError::DependencyUnavailable {
        after: core::time::Duration::from_secs(5),
    })
}

pub(crate) fn row(wallet: WalletId) -> RowId {
    RowId::new(wallet.to_bytes())
}

pub(crate) fn run_row(movement: MovementId) -> RowId {
    RowId::new(movement.to_bytes())
}

pub(crate) fn total(transfer: &ConnectedTransfer) -> Result<Money, Fault> {
    let amounts = transfer.receivers.iter().map(|(_, amount)| *amount);
    let mut amounts = amounts.chain(transfer.others.iter().map(|(_, amount)| *amount));
    let first = amounts.next().ok_or_else(|| Fault::invalid("lines"))?;
    let currency = first.currency();
    let mut sum: i64 = 0;
    for amount in core::iter::once(first).chain(amounts) {
        if amount.currency() != currency || amount.minor_units() <= 0 {
            return Err(Fault::invalid("amount"));
        }
        sum = sum
            .checked_add(amount.minor_units())
            .ok_or_else(|| Fault::invalid("amount"))?;
    }
    let mut seen = vec![transfer.payer.to_bytes()];
    for (wallet, _) in &transfer.receivers {
        if seen.contains(&wallet.to_bytes()) || seen.len() > MOST_RECEIVERS {
            return Err(Fault::invalid("lines"));
        }
        seen.push(wallet.to_bytes());
    }
    Ok(Money::new(currency, sum))
}

pub(crate) fn line(wallet_ref: &str, side: LedgerSide, amount: Money) -> RemoteLine {
    RemoteLine {
        wallet_ref: wallet_ref.to_owned(),
        side,
        amount,
    }
}

impl Connected {
    pub(crate) async fn remote_ref(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
    ) -> Result<String, Fault> {
        let found = tx.optional::<RemoteWallet>((row(wallet),)).await?;
        found.map(|(r,)| r).ok_or_else(Fault::not_found)
    }

    async fn refs(&self, ctx: &mut Context, wallets: Vec<WalletId>) -> Result<Vec<String>, Fault> {
        let service = self.clone();
        self.commit(ctx, "refs", move |tx| {
            let (service, wallets) = (service.clone(), wallets.clone());
            Box::pin(async move {
                let mut refs = Vec::with_capacity(wallets.len());
                for wallet in wallets {
                    refs.push(service.remote_ref(tx, wallet).await?);
                }
                Ok(refs)
            })
        })
        .await
    }

    /// Records the movement. A new one is checked with the same code as in native mode
    /// (`WAL-023`) against the balance that the provider states now, never a stale one.
    async fn begin(
        &self,
        ctx: &mut Context,
        transfer: &ConnectedTransfer,
        refs: &Refs,
    ) -> Result<String, Fault> {
        let amount = total(transfer)?;
        let content = transfer.content();
        self.boundaries.step_boundary(kit_flow::Boundary::new(
            super::steps::FLOW,
            "balance",
            kit_flow::Moment::BeforeSending,
        ));
        let live = self.live(ctx, transfer.payer, &refs.payer).await?;
        let (service, transfer) = (self.clone(), transfer.clone());
        self.commit(ctx, "begin", move |tx| {
            let (service, transfer) = (service.clone(), transfer.clone());
            let (content, live) = (content.clone(), live.clone());
            Box::pin(async move {
                let run = run_row(transfer.movement);
                let word = tx.optional::<RunBegin>((run, &content)).await?;
                let (word,) = word.ok_or(Fault::Damaged("run"))?;
                if word != "new" {
                    return Ok(word);
                }
                let live = live.filter(|l| l.available.currency() == amount.currency());
                let live = live.ok_or_else(down)?;
                service.check_payment(tx, &transfer).await?;
                service.keep_live_minimum(live.available, amount)?;
                let ends = transfer.expires_at.unix_millis();
                let currency = amount.currency().code();
                let params = (
                    run,
                    row(transfer.payer),
                    amount.minor_units(),
                    currency,
                    ends,
                );
                tx.optional::<HoldAsk>(params).await?;
                Ok(word)
            })
        })
        .await
    }

    async fn check_payment(
        &self,
        tx: &mut Tx<'_>,
        transfer: &ConnectedTransfer,
    ) -> Result<(), Fault> {
        self.wallets.wallet_not_stopped(tx, transfer.payer).await?;
        let mut uses = vec![Use {
            wallet: row(transfer.payer),
            out: true,
            into: false,
        }];
        uses.extend(transfer.receivers.iter().map(|(wallet, _)| Use {
            wallet: row(*wallet),
            out: false,
            into: true,
        }));
        uses.sort_unstable_by_key(|one| *one.wallet.as_bytes());
        self.wallets
            .check(tx, &uses, &transfer.approved_by, true)
            .await
    }

    pub(crate) fn keep_live_minimum(&self, available: Money, amount: Money) -> Result<(), Fault> {
        let minimum = self.wallets.settings.minimum.iter();
        let minimum = minimum
            .filter(|m| m.currency() == amount.currency())
            .map(|m| m.minor_units())
            .next()
            .unwrap_or(0);
        let left = available.minor_units().saturating_sub(amount.minor_units());
        if minimum > 0 && left < minimum {
            let usable = available.minor_units().saturating_sub(minimum).max(0);
            return Err(WalletError::MinimumBalance {
                available: Money::new(amount.currency(), usable),
            }
            .into());
        }
        Ok(())
    }

    /// Runs or continues a movement.
    ///
    /// # Errors
    /// The refusals of a wallet and `DependencyUnavailable`, both only before anything is
    /// recorded; `InvalidRequest` for the same movement with other content.
    pub async fn transfer(
        &self,
        ctx: &mut Context,
        transfer: &ConnectedTransfer,
    ) -> Result<Progress, Fault> {
        let mut wallets = vec![transfer.payer];
        wallets.extend(transfer.receivers.iter().map(|(wallet, _)| *wallet));
        let mut refs = self.refs(ctx, wallets).await?.into_iter();
        let refs = Refs {
            payer: refs.next().ok_or(Fault::Damaged("wallet"))?,
            receivers: refs.collect(),
        };
        let word = self.begin(ctx, transfer, &refs).await?;
        if let Some(ended) = ended(&word)? {
            return Ok(ended);
        }
        if let Some(stopped) = self.hold_step(ctx, transfer, &refs).await? {
            return Ok(stopped);
        }
        if let Some(stopped) = self.outside_step(ctx, transfer).await? {
            return Ok(stopped);
        }
        if let Some(stopped) = self.capture_step(ctx, transfer, &refs).await? {
            return Ok(stopped);
        }
        let Some(parked) = self.post_steps(ctx, transfer, &refs).await? else {
            return Ok(Progress::InProgress);
        };
        self.finish_transfer(ctx, transfer, parked).await
    }

    pub(crate) async fn mark_one(
        &self,
        ctx: &mut Context,
        step: (RowId, i32),
        to: &'static str,
    ) -> Result<(), Fault> {
        self.commit(ctx, to, move |tx| {
            Box::pin(async move { Self::mark(tx, step, to, None, None).await })
        })
        .await
    }

    pub(crate) async fn alert(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        reason: &'static str,
    ) -> Result<(), Fault> {
        let owner = self.owner.clone();
        self.commit(ctx, "alert", move |tx| {
            let owner = owner.clone();
            Box::pin(async move { Ok(owner.exception(tx, movement, reason).await?) })
        })
        .await
    }

    /// Ends a movement of which nothing has moved; the database refuses any other.
    pub(crate) async fn fail(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        code: &'static str,
    ) -> Result<Progress, Fault> {
        self.commit(ctx, "fail", move |tx| {
            Box::pin(async move {
                let params = (run_row(movement), "failed", Some(code));
                match tx.optional::<RunEnd>(params).await? {
                    Some((word,)) if word == "done" || word == "ended" => Ok(()),
                    _ => Err(Fault::Damaged("run")),
                }
            })
        })
        .await?;
        Ok(Progress::Failed(code.to_owned()))
    }

    /// Stores a posting with the balances that the provider states after it.
    pub(crate) async fn store_posting(
        &self,
        ctx: &mut Context,
        step: (RowId, i32),
        answer: RemoteAnswer,
        known: Vec<(String, WalletId)>,
    ) -> Result<(), Fault> {
        let now = self.wallets.clock.now();
        self.commit(ctx, "posted", move |tx| {
            let (answer, known) = (answer.clone(), known.clone());
            Box::pin(async move {
                Self::finish_step(tx, step, &answer).await?;
                if let RemoteAnswer::Done { balances, .. } = &answer {
                    let own: Vec<_> = balances
                        .iter()
                        .filter_map(|b| {
                            let found = known.iter().find(|(r, _)| *r == b.wallet_ref);
                            found.map(|(_, wallet)| (row(*wallet), b.clone()))
                        })
                        .collect();
                    Self::keep_balances(tx, &own, now).await?;
                }
                if step.1 == 3 {
                    tx.optional::<HoldMove>((step.0, "used")).await?;
                }
                Ok(())
            })
        })
        .await
    }

    /// Records a reversal; a new one passes the same checks as every posting (`WAL-023`).
    async fn begin_reversal(
        &self,
        ctx: &mut Context,
        reversal: &ConnectedReversal,
        from: &str,
    ) -> Result<String, Fault> {
        if reversal.amount.minor_units() <= 0 || reversal.from == reversal.to {
            return Err(Fault::invalid("lines"));
        }
        self.boundaries.step_boundary(kit_flow::Boundary::new(
            super::steps::FLOW,
            "balance",
            kit_flow::Moment::BeforeSending,
        ));
        let live = self.live(ctx, reversal.from, from).await?;
        let (service, reversal) = (self.clone(), reversal.clone());
        self.commit(ctx, "begin reversal", move |tx| {
            let (service, reversal, live) = (service.clone(), reversal.clone(), live.clone());
            Box::pin(async move {
                let content = reversal.content();
                let run = run_row(reversal.movement);
                let word = tx.optional::<RunBegin>((run, &content)).await?;
                let (word,) = word.ok_or(Fault::Damaged("run"))?;
                if word == "new" {
                    let amount = reversal.amount;
                    let live = live.filter(|l| l.available.currency() == amount.currency());
                    let live = live.ok_or_else(down)?;
                    let pays = |wallet, out| Use {
                        wallet: row(wallet),
                        out,
                        into: !out,
                    };
                    let mut uses = [pays(reversal.from, true), pays(reversal.to, false)];
                    uses.sort_unstable_by_key(|one| *one.wallet.as_bytes());
                    service.wallets.check(tx, &uses, &[], false).await?;
                    service.keep_live_minimum(live.available, amount)?;
                }
                Ok(word)
            })
        })
        .await
    }

    /// Takes back a posting (`WAL-028`): a posting of its own, with a permit of its own.
    ///
    /// # Errors
    /// The refusals of the wallets before anything is recorded.
    pub async fn reverse(
        &self,
        ctx: &mut Context,
        reversal: &ConnectedReversal,
    ) -> Result<Progress, Fault> {
        let mut refs = self
            .refs(ctx, vec![reversal.from, reversal.to])
            .await?
            .into_iter();
        let (Some(from), Some(to)) = (refs.next(), refs.next()) else {
            return Err(Fault::Damaged("wallet"));
        };
        let movement = reversal.movement;
        let word = self.begin_reversal(ctx, reversal, &from).await?;
        if let Some(ended) = ended(&word)? {
            return Ok(ended);
        }
        let amount = reversal.amount;
        let change = RemoteChange::Reverse {
            posting_key: reversal.of_key.clone(),
            lines: vec![
                line(&from, LedgerSide::Debit, amount),
                line(&to, LedgerSide::Credit, amount),
            ],
        };
        let step = Step {
            subject: run_row(movement),
            no: 3,
            operation: "reverse",
            content: change.content(),
        };
        let instruction = ExitInstruction {
            movement,
            step: 3,
            from: from.clone(),
            to: to.clone(),
            amount,
        };
        match self.drive(ctx, &step, &change, Some(&instruction)).await? {
            Outcome::Unknown => return Ok(Progress::InProgress),
            Outcome::Denied => return self.fail(ctx, movement, "WLT-0005").await,
            Outcome::Refused => return self.fail(ctx, movement, "WLT-0006").await,
            Outcome::Done(None) => {}
            Outcome::Done(Some(answer)) => {
                let known = vec![(from, reversal.from), (to, reversal.to)];
                self.store_posting(ctx, (step.subject, 3), answer, known)
                    .await?;
            }
        }
        self.finish_reversal(ctx, reversal).await
    }
}

fn ended(word: &str) -> Result<Option<Progress>, Fault> {
    match word.split_once(':') {
        Some(("failed", code)) => Ok(Some(Progress::Failed(code.to_owned()))),
        _ if word == "completed" => Ok(Some(Progress::Completed)),
        _ if word == "other" => Err(Fault::invalid("movement_id")),
        _ => Ok(None),
    }
}

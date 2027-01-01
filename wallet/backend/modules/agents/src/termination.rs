// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a contract (AGT-114, AGT-115). This module moves no money: it waits until nothing
//! is open, asks `movement` to pay to the payout account with the approval of two persons,
//! closes the wallets and only then says `terminated`. An answer that does not come ends the
//! run, which is repeated with the same keys.

use kit_contract::Admitted;
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, StaffId, WalletId};

use crate::change::change;
use crate::core::{changed_state, money, read_id, record};
use crate::fault::{CHANGED, DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::queries::{
    ApproveEnd, AssistantsOfAgent, CloseOutlets, DepositReturned, EndAssistants, EndPaid,
    EndPayouts, EndUnbind, Ending, EndingBlocked, LockAgent, SendEnd, SetState,
};
use crate::status::two;
use crate::{
    AgentModule, Answer, Look, Outside, PayOut, PayOutcome, Purpose, Relation, TerminateRequest,
    TerminateResponse, Unanswered, Values, op,
};

/// A record that ends, with what its end needs.
struct End {
    row: i64,
    party: PartyId,
    approved: bool,
    signers: String,
    account_holds: bool,
    account: Option<String>,
    deposit: Option<WalletId>,
    released: bool,
}

fn signed(signers: &str) -> Result<[StaffId; 2], Fault> {
    let (first, second) = signers.split_once(',').ok_or(DAMAGED)?;
    Ok([read_id(first)?, read_id(second)?])
}

impl<O: Outside> AgentModule<O> {
    /// Whether a quote of this module may still be submitted: the program asks before
    /// `movement.Submit`. A quote of a suspended or ended outlet, or one that is not known,
    /// may not (AGT-114).
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn quote_stands(&self, ctx: &mut Context, quote: kit_ids::QuoteId) -> Answer<bool> {
        let quote = quote.to_string();
        let quote = quote.as_str();
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let found = tx.optional::<crate::queries::QuoteStands>((quote,)).await?;
                    Ok::<_, Fault>(found.is_some_and(|(stands,)| stands))
                })
            })
            .await;
        found.map_err(|_| Unanswered)
    }

    pub(crate) async fn terminate_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Terminate>,
        r: TerminateRequest,
    ) -> Result<TerminateResponse, Fault> {
        let principal = admitted.principal();
        let (wanted, signers) = if let Some(own) = principal.party() {
            if r.agent_id.is_some_and(|wanted| wanted != own) {
                return Err(NOT_FOUND);
            }
            (own, None)
        } else {
            let field = "agentId";
            let wanted = r.agent_id.ok_or(GeneralError::InvalidRequest { field })?;
            self.not_own(principal, wanted).await?;
            (wanted, Some(two(principal)?))
        };
        let agent = self.agent(ctx, wanted).await?.ok_or(NOT_FOUND)?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let row = agent.row;
        let reason = r.reason_code.as_str().to_owned();
        let party = wanted.to_string();
        let outlets = self.outlets(ctx, row).await?;
        let (reason, party, signers, outlets) = (&reason, &party, &signers, &outlets);
        let answer = change!(self, ctx, once, "agent.Terminate", tx => {
            let state = tx.optional::<LockAgent>((row,)).await?.ok_or(DAMAGED)?.0;
            let next = match state.as_str() {
                "terminated" => return Err(CHANGED),
                "applied" | "checking" => Some("terminated"),
                "terminating" => None,
                _ => Some("terminating"),
            };
            if let Some(next) = next {
                let params = (row, state.as_str(), next, Some(reason.as_str()));
                tx.optional::<SetState>(params).await?.ok_or(CHANGED)?;
                changed_state(tx, party, &state, next, reason).await?;
                tx.run::<CloseOutlets>((row,)).await?;
                for (outlet, old, _, _) in outlets.iter().filter(|o| o.1 != "closed") {
                    changed_state(tx, outlet, old, "closed", reason).await?;
                }
            }
            if let Some(signers) = signers
                && !matches!(state.as_str(), "applied" | "checking")
            {
                tx.optional::<ApproveEnd>((row, signers.as_str())).await?;
            }
            TerminateResponse { agent: record(tx, row).await? }
        })?;
        Ok(answer)
    }

    /// Takes every ending record as far as it can go. One without an answer does not hold back
    /// the others.
    pub(crate) async fn terminations(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        let (mut after, mut failed) = (0, None);
        loop {
            let found = ctx
                .read_boxed(|tx| {
                    Box::pin(async move { Ok::<_, Fault>(tx.all::<Ending>((after, page)).await?) })
                })
                .await?;
            let Some(last) = found.last() else {
                return failed.map_or(Ok(()), Err);
            };
            after = last.0;
            for (row, party, approvals, signers, holds, account, deposit, released) in found {
                let end = End {
                    row,
                    party: read_id(&party)?,
                    approved: approvals > 0,
                    signers,
                    account_holds: holds,
                    account,
                    deposit: deposit.map(|w| read_id(&w)).transpose()?,
                    released,
                };
                if let Err(fault) = self.end(ctx, &end, values).await {
                    failed = Some(fault);
                }
            }
        }
    }

    async fn end(&self, ctx: &mut Context, end: &End, values: &Values) -> Result<(), Fault> {
        // What is on its way is asked about first, with the same key.
        self.ask_payouts(ctx, end).await?;
        if self.outside.owes(end.party).await? || self.blocked(ctx, end).await? {
            return Ok(());
        }
        let mut wallets = Vec::new();
        for (_, _, wallet, _) in self.outlets(ctx, end.row).await? {
            if let Some(wallet) = wallet {
                wallets.push((read_id::<WalletId>(&wallet)?, Purpose::Float));
            }
        }
        wallets.extend(end.deposit.map(|w| (w, Purpose::Deposit)));
        let (mut empty, mut held) = (true, Vec::new());
        for (wallet, _) in &wallets {
            let balance = self.outside.balance(*wallet).await?;
            if balance.stale || balance.available_minor != 0 {
                empty = false;
            }
            if !balance.stale && balance.available_minor > 0 {
                held.push((*wallet, balance.available_minor));
            }
        }
        if empty {
            self.free(ctx, end, &wallets).await?;
            return self.ended(ctx, end, &wallets).await;
        }
        if held.is_empty() || !end.approved {
            return Ok(());
        }
        // A restriction is lifted only when there is an account that may be paid.
        let Some(account) = self.payable(end).await? else {
            return Ok(());
        };
        self.free(ctx, end, &wallets).await?;
        for (wallet, amount) in held {
            self.pay_end(ctx, end, account, wallet, amount, values)
                .await?;
        }
        Ok(())
    }

    /// The account of the end, while it still is the payout account and is verified.
    async fn payable<'a>(&self, end: &'a End) -> Result<Option<&'a str>, Fault> {
        if let Some(account) = end.account.as_deref().filter(|_| end.account_holds)
            && self.outside.verified_account(end.party, account).await?
        {
            return Ok(Some(account));
        }
        let finding = format!("termination of {}: payout account", end.party);
        self.look_at(end.party.to_string(), "payout_account", finding)
            .await?;
        Ok(None)
    }

    async fn blocked(&self, ctx: &mut Context, end: &End) -> Result<bool, Fault> {
        let (row, party, now) = (end.row, end.party.to_string(), At(self.clock.now()));
        self.boundaries
            .step_boundary(Boundary::new("agent.End", "check", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            let party = &party;
            Box::pin(async move {
                let found = tx.optional::<EndingBlocked>((row, party, now)).await?;
                Ok::<_, Fault>(found.ok_or(DAMAGED)?.0)
            })
        })
        .await
    }

    /// Lifts the restrictions that would hold the payment, after the approval.
    async fn free(
        &self,
        ctx: &mut Context,
        end: &End,
        wallets: &[(WalletId, Purpose)],
    ) -> Result<(), Fault> {
        for (wallet, purpose) in wallets {
            if *purpose == Purpose::Deposit && end.released {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "agent.End",
                "release",
                Moment::BeforeSending,
            ));
            self.outside.restrict(*wallet, *purpose, false).await?;
            if *purpose == Purpose::Deposit {
                let row = end.row;
                self.boundaries.step_boundary(Boundary::new(
                    "agent.End",
                    "release",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                    Box::pin(async move {
                        tx.run::<DepositReturned>((row,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// One payment of a wallet for one approval.
    async fn pay_end(
        &self,
        ctx: &mut Context,
        end: &End,
        account: &str,
        wallet: WalletId,
        amount: i64,
        values: &Values,
    ) -> Result<(), Fault> {
        let (row, id) = (end.row, wallet.to_string());
        let currency = values.currency.as_str();
        self.boundaries
            .step_boundary(Boundary::new("agent.End", "payout", Moment::BeforeChange));
        let (key, amount, state) = ctx
            .transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                let id = &id;
                Box::pin(async move {
                    let params = (row, id.as_str(), currency, amount);
                    tx.optional::<SendEnd>(params).await?.ok_or(DAMAGED)
                })
            })
            .await?;
        if state == "paid" {
            // Money arrived after the payment: it takes another approval.
            let finding = format!("termination of {}: money left in {wallet}", end.party);
            let agent = end.party.to_string();
            return self.look_at(agent, "money_left", finding).await;
        }
        if state != "sending" {
            return Ok(());
        }
        let order = PayOut {
            key,
            agent: end.party,
            wallet,
            account: account.to_owned(),
            amount: money(currency, amount)?,
            approved_by: signed(&end.signers)?,
        };
        self.settle(ctx, &order).await
    }

    async fn ask_payouts(&self, ctx: &mut Context, end: &End) -> Result<(), Fault> {
        let row = end.row;
        let open = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<EndPayouts>((row,)).await?) })
            })
            .await?;
        for (key, wallet, account, currency, amount, signers) in open {
            let order = PayOut {
                key,
                agent: end.party,
                wallet: read_id(&wallet)?,
                account,
                amount: money(&currency, amount)?,
                approved_by: signed(&signers)?,
            };
            self.settle(ctx, &order).await?;
        }
        Ok(())
    }

    /// Asks for the payment and records how it ended. A failed one leaves the money where it
    /// is and alerts staff.
    async fn settle(&self, ctx: &mut Context, order: &PayOut) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("agent.End", "pay", Moment::BeforeSending));
        let movement = match self.outside.pay_out(order).await? {
            PayOutcome::Pending => return Ok(()),
            PayOutcome::Failed => {
                let finding = format!("termination payout {} failed", order.key);
                let agent = order.agent.to_string();
                self.look_at(agent, "payout_failed", finding).await?;
                None
            }
            PayOutcome::Paid(movement) => Some(movement.to_string()),
        };
        let key = order.key.as_str();
        self.boundaries
            .step_boundary(Boundary::new("agent.End", "paid", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            let movement = movement.as_deref();
            Box::pin(async move {
                tx.optional::<EndPaid>((key, movement)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn look_at(
        &self,
        about: String,
        reason: &'static str,
        finding: String,
    ) -> Result<(), Fault> {
        let look = Look {
            about,
            reason,
            finding,
        };
        self.boundaries
            .step_boundary(Boundary::new("agent.End", "review", Moment::BeforeSending));
        Ok(self.outside.review(&look).await?)
    }

    /// Every wallet is empty: closes them, ends the relations and says `terminated`.
    async fn ended(
        &self,
        ctx: &mut Context,
        end: &End,
        wallets: &[(WalletId, Purpose)],
    ) -> Result<(), Fault> {
        for (wallet, _) in wallets {
            self.boundaries.step_boundary(Boundary::new(
                "agent.End",
                "close",
                Moment::BeforeSending,
            ));
            if !self.outside.close_wallet(*wallet).await? {
                return Ok(());
            }
        }
        let row = end.row;
        let assistants = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<AssistantsOfAgent>((row,)).await?) })
            })
            .await?;
        let party = end.party.to_string();
        for (outlet, assistant) in &assistants {
            self.boundaries.step_boundary(Boundary::new(
                "agent.End",
                "relation",
                Moment::BeforeSending,
            ));
            self.outside
                .unrelate(Relation::AssistantOf, assistant, outlet)
                .await?;
        }
        for (outlet, _, _, _) in self.outlets(ctx, row).await? {
            self.boundaries.step_boundary(Boundary::new(
                "agent.End",
                "relation",
                Moment::BeforeSending,
            ));
            self.outside
                .unrelate(Relation::OperatesOutlet, &party, &outlet)
                .await?;
        }
        let now = At(self.clock.now());
        self.boundaries
            .step_boundary(Boundary::new("agent.End", "end", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            let party = &party;
            Box::pin(async move {
                let params = (row, "terminating", "terminated", None);
                if tx.optional::<SetState>(params).await?.is_some() {
                    tx.run::<EndUnbind>((row, now)).await?;
                    tx.run::<EndAssistants>((row,)).await?;
                    changed_state(tx, party, "terminating", "terminated", "ended").await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

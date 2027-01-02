// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What carries a deposit from state to state (`SAV-031`, `SAV-032`, `SAV-035..037`). Every
//! step asks for the outcome under its own key before it sends again; the provider is asked
//! before anything is opened, and has closed before the money is booked.

use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::WalletId;

use crate::common::{date, id, read_row, rid, row};
use crate::deposit_row::{Deposit, rate_for, verification_code};
use crate::fault::{Fault, refusal};
use crate::ports::{MoveKind, Moved, Outside, ProviderState, Transfer};
use crate::queries::{
    EndClosing, Mature, NewDeposit, NoteMaturing, RenewDeposit, SetCertificate, SettleDeposit,
    WaitingDeposits,
};
use crate::rules::{fresh_id, uuid_text};
use crate::tell::{SavingsEvent, tell};
use crate::{
    SavingsDepositClosed, SavingsDepositMatured, SavingsDepositMaturing, SavingsDepositOpened,
    SavingsError, SavingsModule,
};

impl<O: Outside> SavingsModule<O> {
    /// The job of the deposits: notices, maturity, open steps and certificates. It may run at
    /// any time and on every program.
    ///
    /// # Errors
    /// The general refusal if the database cannot answer. A step without a clear answer stays
    /// for the next call.
    pub async fn run_deposits(&self, ctx: &mut Context) -> Result<(), Refusal<SavingsError>> {
        let work = async {
            self.notices(ctx).await?;
            let rows = ctx
                .read_boxed(|rx| {
                    Box::pin(async move { Ok::<_, Fault>(rx.all::<WaitingDeposits>(()).await?) })
                })
                .await?;
            for (text,) in &rows {
                match self.drive(ctx, &read_row(text)?).await {
                    Ok(()) | Err(Fault::Unanswered) => {}
                    Err(other) => return Err(other),
                }
            }
            Ok(())
        };
        work.await.map_err(refusal)
    }

    /// Tells 14, 3 and 0 days before the end, and matures what is due on a business day.
    async fn notices(&self, ctx: &mut Context) -> Result<(), Fault> {
        let today = self.outside.today();
        let day = today.to_string();
        for before in [0_i64, 3, 14] {
            self.boundaries.step_boundary(Boundary::new(
                "Deposits",
                "maturing",
                Moment::BeforeChange,
            ));
            let listed = ctx
                .transaction_boxed(Cause::operation("savings.Deposits"), |tx| {
                    let day = &day;
                    Box::pin(async move {
                        let listed = tx.optional::<NoteMaturing>((&**day, before)).await?;
                        let listed = listed.ok_or(Fault::Damaged)?.0;
                        for one in listed.split_whitespace() {
                            let found = one_in(tx, one).await?;
                            let event = SavingsDepositMaturing {
                                party_ids: vec![found.owner()?],
                                deposit_id: found.id()?,
                                amount: found.money(found.remaining)?,
                                date: business(&found.matures_on)?,
                            };
                            tell(tx, found.id()?, SavingsEvent::DepositMaturing(event)).await?;
                        }
                        Ok::<_, Fault>(())
                    })
                })
                .await;
            listed?;
        }
        if !self.outside.business_day(today) {
            return Ok(());
        }
        self.boundaries
            .step_boundary(Boundary::new("Deposits", "mature", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Deposits"), |tx| {
            let day = &day;
            Box::pin(async move {
                let listed = tx.optional::<Mature>((&**day,)).await?;
                for one in listed.ok_or(Fault::Damaged)?.0.split_whitespace() {
                    let found = one_in(tx, one).await?;
                    let event = SavingsDepositMatured {
                        party_ids: vec![found.owner()?],
                        deposit_id: found.id()?,
                        amount: found.money(found.remaining)?,
                        date: business(day)?,
                    };
                    tell(tx, found.id()?, SavingsEvent::DepositMatured(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// One step of one deposit as its state asks.
    pub(crate) async fn drive(&self, ctx: &mut Context, d: &Deposit) -> Result<(), Fault> {
        match d.state.as_str() {
            "opening" if !d.renewal() => self.drive_opening(ctx, d).await,
            "closing" => self.drive_closing(ctx, d).await,
            "matured" => self.drive_maturity(ctx, d).await,
            "open" if d.certificate_ref.is_none() => self.certify(ctx, d).await,
            _ => Ok(()),
        }
    }

    fn transfer(
        d: &Deposit,
        key: String,
        kind: MoveKind,
        parts: (i64, i64, i64),
    ) -> Result<Transfer, Fault> {
        let source = id!(WalletId, &d.source_wallet)?;
        let (from, to) = match kind {
            MoveKind::DepositOpen => (Some(source), None),
            _ => (None, Some(source)),
        };
        Ok(Transfer {
            key,
            kind,
            from,
            to,
            object: d.id()?,
            group: None,
            amount: d.money(parts.0)?,
            interest: d.money(parts.1)?,
            tax: d.money(parts.2)?,
        })
    }

    /// The outcome under the key of the transfer, or else its submission.
    async fn carried(&self, transfer: &Transfer) -> Result<Moved, Fault> {
        if let Some(known) = self.outside.outcome(&transfer.key).await? {
            return Ok(known);
        }
        self.boundaries
            .step_boundary(Boundary::new("Deposits", "submit", Moment::BeforeSending));
        let moved = self.outside.submit(transfer).await?;
        self.boundaries
            .step_boundary(Boundary::new("Deposits", "submit", Moment::BeforeStoring));
        Ok(moved)
    }

    async fn drive_opening(&self, ctx: &mut Context, d: &Deposit) -> Result<(), Fault> {
        let key = format!("deposit-open:{}", d.id);
        let transfer = Self::transfer(d, key, MoveKind::DepositOpen, (d.amount, 0, 0))?;
        if d.connected && self.outside.outcome(&transfer.key).await?.is_none() {
            let id = d.id()?;
            self.boundaries.step_boundary(Boundary::new(
                "Deposits",
                "provider",
                Moment::BeforeSending,
            ));
            if !self.outside.reserve(&transfer).await? {
                return self.settle(ctx, d, "opening", "failed").await;
            }
            let mut answer = self.outside.provider_get(id).await?;
            if answer == ProviderState::Absent {
                answer = self.outside.provider_open(id, transfer.amount).await?;
            }
            match answer {
                ProviderState::Open => {}
                ProviderState::Refused => {
                    self.outside.release(&transfer.key).await?;
                    return self.settle(ctx, d, "opening", "failed").await;
                }
                ProviderState::Absent | ProviderState::Closed => return Ok(()),
            }
        }
        let to = match self.carried(&transfer).await? {
            Moved::Done(_) => "open",
            Moved::Refused | Moved::Stopped => "failed",
        };
        self.settle(ctx, d, "opening", to).await
    }

    /// Ends the state once and tells what happened.
    async fn settle(
        &self,
        ctx: &mut Context,
        d: &Deposit,
        from: &'static str,
        to: &'static str,
    ) -> Result<(), Fault> {
        let id = row(&d.id).ok_or(Fault::Damaged)?;
        let (subject, owner) = (d.id()?, d.owner()?);
        let amount = d.money(d.remaining)?;
        let today = business(&self.outside.today().to_string())?;
        self.boundaries
            .step_boundary(Boundary::new("Deposits", "settle", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Deposits"), |tx| {
            Box::pin(async move {
                let done = tx.optional::<SettleDeposit>((id, from, to)).await?;
                if done.is_none_or(|(word,)| word != "DONE") {
                    return Ok(());
                }
                if to == "open" {
                    let event = SavingsDepositOpened {
                        party_ids: vec![owner],
                        deposit_id: subject,
                        amount,
                        date: today,
                    };
                    tell(tx, subject, SavingsEvent::DepositOpened(event)).await?;
                } else if to == "paid_out" {
                    let event = SavingsDepositClosed {
                        party_ids: vec![owner],
                        deposit_id: subject,
                        amount,
                        date: today,
                    };
                    tell(tx, subject, SavingsEvent::DepositClosed(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn drive_closing(&self, ctx: &mut Context, d: &Deposit) -> Result<(), Fault> {
        let key = format!("deposit-close:{}:{}", d.id, d.closings);
        let parts = (d.close_amount, d.close_interest, d.close_tax);
        let (Some(amount), Some(interest), Some(tax)) = parts else {
            return Err(Fault::Damaged);
        };
        let kind = MoveKind::DepositClose;
        let transfer = Self::transfer(d, key, kind, (amount, interest, tax))?;
        if d.connected {
            self.boundaries.step_boundary(Boundary::new(
                "Deposits",
                "provider",
                Moment::BeforeSending,
            ));
            let id = d.id()?;
            let answer = self
                .outside
                .provider_close(id, transfer.amount, &transfer.key);
            match answer.await? {
                ProviderState::Closed => {}
                ProviderState::Refused => return self.end_closing(ctx, d, false).await,
                ProviderState::Open | ProviderState::Absent => return Ok(()),
            }
        }
        match self.carried(&transfer).await? {
            Moved::Done(_) => self.end_closing(ctx, d, true).await,
            // The provider has paid already: the booking stays to be done.
            Moved::Refused | Moved::Stopped if d.connected => Ok(()),
            Moved::Refused | Moved::Stopped => self.end_closing(ctx, d, false).await,
        }
    }

    async fn end_closing(&self, ctx: &mut Context, d: &Deposit, booked: bool) -> Result<(), Fault> {
        let id = row(&d.id).ok_or(Fault::Damaged)?;
        let (subject, owner) = (d.id()?, d.owner()?);
        let amount = d.money(d.close_amount.ok_or(Fault::Damaged)?)?;
        let today = business(&self.outside.today().to_string())?;
        self.boundaries.step_boundary(Boundary::new(
            "Deposits",
            "end_closing",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.Deposits"), |tx| {
            Box::pin(async move {
                let done = tx.optional::<EndClosing>((id, booked)).await?;
                if booked && done.is_some_and(|(word,)| word == "DONE") {
                    let event = SavingsDepositClosed {
                        party_ids: vec![owner],
                        deposit_id: subject,
                        amount,
                        date: today,
                    };
                    tell(tx, subject, SavingsEvent::DepositClosed(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Carries out the choice once (`SAV-037`); a deposit whose wallet cannot receive stays
    /// matured and staff learn of it.
    async fn drive_maturity(&self, ctx: &mut Context, d: &Deposit) -> Result<(), Fault> {
        let ended = date(d.ended_on.as_deref().ok_or(Fault::Damaged)?)?;
        let (interest, tax) = d.interest(d.remaining, d.rate_ppm, ended)?;
        let source = id!(WalletId, &d.source_wallet)?;
        let wallet = self.outside.wallet(source).await?;
        if !wallet.is_some_and(|w| w.can_receive) {
            self.outside.tell_staff(d.id()?).await?;
            return Ok(());
        }
        if d.choice != "pay_out" && !d.connected && self.renewed(ctx, d, interest, tax).await? {
            return Ok(());
        }
        let key = format!("deposit-mature:{}", d.id);
        if d.connected {
            let answer = self
                .outside
                .provider_close(d.id()?, d.money(d.remaining)?, &key);
            if answer.await? != ProviderState::Closed {
                return Ok(());
            }
        }
        let kind = MoveKind::DepositClose;
        let transfer = Self::transfer(d, key, kind, (d.remaining, interest, tax))?;
        match self.carried(&transfer).await? {
            Moved::Done(_) => self.settle(ctx, d, "matured", "paid_out").await,
            Moved::Refused | Moved::Stopped => {
                self.outside.tell_staff(d.id()?).await?;
                Ok(())
            }
        }
    }

    /// Renews at the rate of that day; `false` where the terms offer it no longer, so that it
    /// is paid out.
    async fn renewed(
        &self,
        ctx: &mut Context,
        d: &Deposit,
        interest: i64,
        tax: i64,
    ) -> Result<bool, Fault> {
        let settings = self.outside.settings();
        let ended = date(d.ended_on.as_deref().ok_or(Fault::Damaged)?)?;
        let all = d.choice == "renew_all";
        let net = interest.checked_sub(tax).ok_or(Fault::Damaged)?;
        let amount = d.remaining.checked_add(if all { net } else { 0 });
        let amount = amount.ok_or(Fault::Damaged)?;
        let offered = settings.current(&d.product_code, ended).filter(|t| {
            !t.islamic
                && t.currency.code() == d.currency
                && t.term_days.contains(&d.term_days)
                && (t.minimum..=t.maximum).contains(&amount)
        });
        let Some((terms, rate)) = offered.and_then(|t| Some((t, rate_for(t, amount)?))) else {
            return Ok(false);
        };
        let ends = ended.checked_add(jiff::Span::new().days(i64::from(d.term_days)));
        let ends = ends.map_err(|_| Fault::Damaged)?;
        let fresh = uuid_text(*fresh_id(&*self.clock, &*self.random).as_bytes());
        let wanted = serde_json::json!({"id": fresh, "owner_party": d.owner_party,
            "source_wallet": d.source_wallet, "currency": d.currency, "amount": amount,
            "rate_ppm": rate, "early_rate_ppm": terms.early_rate_ppm.min(rate),
            "tax_ppm": terms.tax_ppm,
            "day_count": crate::deposit_row::day_count_word(terms.day_count),
            "partial_allowed": terms.partial_allowed, "minimum": terms.minimum,
            "terms_version": terms.version, "product_code": d.product_code,
            "term_days": d.term_days, "opened_on": ended.to_string(),
            "matures_on": ends.to_string(), "choice": d.choice, "connected": false,
            "request_key": format!("renew:{}", d.id), "request_content": "",
            "verification_code": verification_code(&*self.random)})
        .to_string();
        let new = self.successor(ctx, wanted).await?;
        if interest > 0 {
            let key = format!("deposit-renew:{}", d.id);
            let mut transfer = Self::transfer(d, key, MoveKind::Interest, (0, interest, tax))?;
            if all {
                transfer.to = None;
                transfer.object = new.id()?;
            }
            if matches!(
                self.carried(&transfer).await?,
                Moved::Refused | Moved::Stopped
            ) {
                self.outside.tell_staff(d.id()?).await?;
                return Ok(true);
            }
        }
        self.replace(ctx, d, &new).await?;
        Ok(true)
    }

    async fn replace(&self, ctx: &mut Context, old: &Deposit, new: &Deposit) -> Result<(), Fault> {
        let ids = (rid!(old.id()?), rid!(new.id()?));
        let subject = new.id()?;
        let event = SavingsDepositOpened {
            party_ids: vec![new.owner()?],
            deposit_id: subject,
            amount: new.money(new.amount)?,
            date: business(&new.opened_on)?,
        };
        self.boundaries
            .step_boundary(Boundary::new("Deposits", "renew", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Deposits"), |tx| {
            let event = event.clone();
            Box::pin(async move {
                let done = tx.optional::<RenewDeposit>(ids).await?;
                if done.is_some_and(|(word,)| word == "DONE") {
                    tell(tx, subject, SavingsEvent::DepositOpened(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn successor(&self, ctx: &mut Context, wanted: String) -> Result<Deposit, Fault> {
        self.boundaries
            .step_boundary(Boundary::new("Deposits", "successor", Moment::BeforeChange));
        let made = ctx
            .transaction_boxed(Cause::operation("savings.Deposits"), |tx| {
                let wanted = &wanted;
                Box::pin(async move {
                    let made = tx.optional::<NewDeposit>((&**wanted,)).await?;
                    Ok::<_, Fault>(made)
                })
            })
            .await?;
        // A repeat finds the first one, whatever rate it was given.
        let (made,) = made.ok_or(Fault::Damaged)?;
        self.deposit(ctx, row(&made).ok_or(Fault::Damaged)?).await
    }

    async fn certify(&self, ctx: &mut Context, d: &Deposit) -> Result<(), Fault> {
        let owner = d.owner()?;
        let content = crate::forms::certificate(d).to_string();
        let made = self.outside.certificate(d.id()?, owner, &content).await?;
        let (deposit, reference) = (rid!(d.id()?), RowId::new(made));
        self.boundaries.step_boundary(Boundary::new(
            "Deposits",
            "certificate",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.Deposits"), |tx| {
            Box::pin(async move {
                tx.optional::<SetCertificate>((deposit, reference)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

fn business(text: &str) -> Result<kit_ids::BusinessDate, Fault> {
    kit_ids::BusinessDate::parse(text).map_err(|_| Fault::Damaged)
}

async fn one_in(tx: &mut kit_db::Tx<'_>, id: &str) -> Result<Deposit, Fault> {
    let id = row(id).ok_or(Fault::Damaged)?;
    let found = tx.optional::<crate::queries::DepositInTx>((id,)).await?;
    read_row(&found.ok_or(Fault::Damaged)?.0)
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The money of a settled debit (BUS-085): the reserve that stays, its end, and a debit that
//! comes back, booked once against the reserve and then against the account. The database
//! fixes every amount and day; the holds and bookings of others are repeated by reference.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{BulkFileId, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};
use serde_json::Value;

use crate::fault::aside;
use crate::file_run::tell_finished;
use crate::incoming::tell_matched;
use crate::module::{account_id, said, tell};
use crate::orders::parsed;
use crate::queries::{
    BookedDebit, DebitWatch, HeldDebit, ReleasedDebit, ReturnedDebit, SettledDebit,
};
use crate::{BusinessDebitShort, BusinessEvent, BusinessModule, DebitOutcome, Fault};

const FLOW: &str = "business.debits";

fn damaged() -> Fault {
    Fault::Damaged("debit")
}

fn units(value: &Value, key: &str) -> Result<i64, Fault> {
    value.get(key).and_then(Value::as_i64).ok_or_else(damaged)
}

fn currency(value: &Value) -> Result<Currency, Fault> {
    Currency::parse(said(value, "currency")).map_err(|_| damaged())
}

/// One settled debit, as the database names it.
struct Settled {
    file: String,
    row: i32,
    organisation: PartyId,
    wallet: WalletId,
    currency: Currency,
}

impl Settled {
    fn read(value: &Value, file: &str, row: i32) -> Result<Self, Fault> {
        Ok(Self {
            file: file.to_owned(),
            row,
            organisation: PartyId::parse(said(value, "organisation")).map_err(|_| damaged())?,
            wallet: WalletId::parse(said(value, "wallet")).map_err(|_| damaged())?,
            currency: currency(value)?,
        })
    }

    fn reference(&self) -> String {
        format!("{}.{}", self.file, self.row)
    }
}

/// Staff are told of what was not covered and of what came back above the debit.
async fn tell_short(
    tx: &mut kit_db::Tx<'_>,
    file: &str,
    row: i32,
    told: &Value,
    debt: i64,
) -> Result<(), Fault> {
    let excess = units(told, "excess")?;
    if debt == 0 && excess == 0 {
        return Ok(());
    }
    let account = said(told, "account");
    let currency = currency(told)?;
    let event = BusinessDebitShort {
        company_id: account_id(account)?,
        file_id: BulkFileId::parse(file).map_err(|_| damaged())?,
        row: u32::try_from(row).map_err(|_| damaged())?,
        debt: Money::new(currency, debt),
        excess: Money::new(currency, excess),
    };
    tell(tx, account, BusinessEvent::DebitShort(event)).await
}

impl BusinessModule {
    /// The debit settled: the database fixes the reserve and books the line of the
    /// collection; then the reserve is held.
    pub(crate) async fn settle_debit(
        &self,
        ctx: &mut Context,
        file: &str,
        row: i32,
        movement: MovementId,
    ) -> Result<(), Fault> {
        let percent = i32::from(self.settings.debit_reserve);
        // The refund period of the day of the settlement; where debits are off by now or nobody
        // answers, the database takes that of the sending: money that came is always recorded.
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "terms", Moment::BeforeSending));
        let Some(organisation) = self.debit_owner(ctx, file).await? else {
            return Ok(());
        };
        let terms = self.debits.terms(organisation).await.ok().flatten();
        let days = terms.map(|t| i32::from(t.refund_days));
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "settle", Moment::BeforeChange));
        let told = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move {
                    let id = movement.to_string();
                    let params = (file, row, &*id, percent, days);
                    let done = tx.optional::<SettledDebit>(params).await?;
                    let told = parsed(&done.ok_or_else(damaged)?.0)?;
                    if said(&told, "outcome") != "OK" {
                        return Ok(None);
                    }
                    let amount = Money::new(currency(&told)?, units(&told, "amount")?);
                    let paid = told.get("paid").cloned().unwrap_or_default();
                    tell_matched(tx, &paid, amount, movement).await?;
                    let finished = told.get("finished").filter(|f| !f.is_null());
                    tell_finished(tx, file, finished.map(Value::to_string)).await?;
                    Ok::<_, Fault>(Some(told))
                })
            })
            .await?;
        let Some(told) = told else {
            return Ok(());
        };
        let reserve = units(&told, "reserve")?;
        if reserve > 0 {
            self.hold_reserve(ctx, &Settled::read(&told, file, row)?, reserve)
                .await?;
        }
        Ok(())
    }

    async fn hold_reserve(
        &self,
        ctx: &mut Context,
        debit: &Settled,
        reserve: i64,
    ) -> Result<(), Fault> {
        let reference = debit.reference();
        let amount = Money::new(debit.currency, reserve);
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "hold", Moment::BeforeSending));
        let held = self
            .debits
            .hold(debit.organisation, debit.wallet, &reference, amount);
        // Without an answer it is asked again at the next run.
        if held.await.is_err() {
            return Ok(());
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "hold", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let params = (&*debit.file, debit.row);
                tx.optional::<HeldDebit>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// A settled debit came back. Once: the line is open again, and the booking follows.
    pub(crate) async fn return_debit(
        &self,
        ctx: &mut Context,
        file: &str,
        row: i32,
        amount: i64,
        code: &str,
    ) -> Result<(), Fault> {
        if amount <= 0 {
            return Err(Fault::invalid("amount"));
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "return", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let params = (file, row, amount, code);
                let done = tx.optional::<ReturnedDebit>(params).await?;
                let told = parsed(&done.ok_or_else(damaged)?.0)?;
                // Another amount for a return that is already booked is for staff.
                if said(&told, "outcome") == "DIFFERS" {
                    tell_short(tx, file, row, &told, 0).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Books returns, frees reserves whose time has passed, places holds that are missing and
    /// reads the debits that can still come back.
    pub(crate) async fn watch_debits(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "watch", Moment::BeforeChange));
        let row = ctx
            .transaction_boxed(Cause::operation(FLOW), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<DebitWatch>((10_000,)).await?) })
            })
            .await?;
        let all = parsed(&row.ok_or_else(damaged)?.0)?;
        let mut first = None;
        for one in all.as_array().into_iter().flatten() {
            aside(&mut first, self.watch_debit(ctx, one).await)?;
        }
        first.map_or(Ok(()), Err)
    }

    async fn watch_debit(&self, ctx: &mut Context, one: &Value) -> Result<(), Fault> {
        let row = i32::try_from(units(one, "row")?).map_err(|_| damaged())?;
        let debit = Settled::read(one, said(one, "file"), row)?;
        let is = |key| one.get(key).and_then(Value::as_bool) == Some(true);
        if is("book") {
            self.book_returned(ctx, &debit, one).await?;
        }
        if is("release") {
            self.release_reserve(ctx, &debit).await?;
        }
        if is("hold") {
            self.hold_reserve(ctx, &debit, units(one, "reserve")?)
                .await?;
        }
        if is("poll") {
            self.poll_return(ctx, &debit).await?;
        }
        Ok(())
    }

    async fn book_returned(
        &self,
        ctx: &mut Context,
        debit: &Settled,
        one: &Value,
    ) -> Result<(), Fault> {
        let amount = Money::new(debit.currency, units(one, "returned")?);
        let reserve = Money::new(debit.currency, units(one, "fromReserve")?);
        let reference = debit.reference();
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "book", Moment::BeforeSending));
        let booked = self.debits.book_return(
            debit.organisation,
            debit.wallet,
            &reference,
            amount,
            reserve,
        );
        // Only an amount that can be true is taken; anything else stays open.
        let Ok(taken) = booked.await else {
            return Ok(());
        };
        let fits = (0..=amount.minor_units()).contains(&taken.minor_units());
        if taken.currency() != debit.currency || !fits {
            return Ok(());
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "book", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let params = (&*debit.file, debit.row, taken.minor_units());
                let done = tx.optional::<BookedDebit>(params).await?;
                let told = parsed(&done.ok_or_else(damaged)?.0)?;
                if said(&told, "outcome") != "OK" {
                    return Ok(());
                }
                let owed = units(&told, "debt")?;
                tell_short(tx, &debit.file, debit.row, &told, owed).await
            })
        })
        .await
    }

    async fn release_reserve(&self, ctx: &mut Context, debit: &Settled) -> Result<(), Fault> {
        let reference = debit.reference();
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "release", Moment::BeforeSending));
        let released = self.debits.release(debit.organisation, &reference);
        if released.await.is_err() {
            return Ok(());
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "release", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let params = (&*debit.file, debit.row);
                tx.optional::<ReleasedDebit>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn poll_return(&self, ctx: &mut Context, debit: &Settled) -> Result<(), Fault> {
        let reference = debit.reference();
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "read", Moment::BeforeSending));
        let outcome = self
            .debits
            .debit_outcome(debit.organisation, &reference)
            .await;
        match outcome {
            Ok(DebitOutcome::Returned { units, code, .. }) => {
                self.return_debit(ctx, &debit.file, debit.row, units, &code)
                    .await
            }
            _ => Ok(()),
        }
    }

    /// The organisation whose debits this file holds.
    async fn debit_owner(&self, ctx: &mut Context, file: &str) -> Result<Option<PartyId>, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "owner", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(FLOW), |tx| {
            Box::pin(async move {
                let found = crate::file_head::head(tx, file, None).await?;
                let charge = found.word("kind") == "collections";
                charge.then(|| found.organisation()).transpose()
            })
        })
        .await
    }
}

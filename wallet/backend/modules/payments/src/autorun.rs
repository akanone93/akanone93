// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Carrying out automatic payment (PMT-043 to PMT-047). A run is noticed first and paid on
//! its date through a purchase, so that the guards of one payment per bill count. Every step
//! can be repeated: keys and IDs come from run and attempt.

use kit_contract::Wire;
use kit_db::{Cause, Context, Digest, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{BillerId, BusinessDate, PartyId, SavedBillerId};
use kit_money::Money;
use serde_json::json;

use crate::biller::Biller;
use crate::check::{due, stored, within};
use crate::fault::Fault;
use crate::module::PaymentModule;
use crate::ports::{Bill, Outside, Rules};
use crate::queries::{AutoLooked, CloseRun, InsertRun, RunRow, SavedParty, TakeAutos};
use crate::records::{code, row, uuid};
use crate::{
    PaymentAutoPayFailed, PaymentAutoPayUpcoming, PaymentBillerState, PaymentError, PaymentEvent,
    PaymentSource,
};

pub(crate) const NAME: &str = "payment.AutoPay";

/// A set-up whose bill is looked at.
pub(crate) struct Auto {
    pub(crate) id: RowId,
    pub(crate) saved: String,
    pub(crate) party: String,
    pub(crate) biller: String,
    pub(crate) reference_ref: String,
    pub(crate) hash: Digest,
    pub(crate) limit: i64,
    pub(crate) currency: String,
}

/// A run as it is stored, with its set-up and the purchase of its last attempt.
pub(crate) struct Run {
    pub(crate) id: RowId,
    pub(crate) state: String,
    pub(crate) number: i32,
    pub(crate) key: Digest,
    pub(crate) amount: Money,
    pub(crate) pay_date: String,
    pub(crate) attempt: i32,
    pub(crate) answer: Option<String>,
    pub(crate) saved: String,
    pub(crate) party: String,
    pub(crate) biller: String,
    pub(crate) reference_ref: String,
    pub(crate) hash: Digest,
    /// State, source, mandate and limit of the set-up.
    pub(crate) auto: [String; 4],
    /// State, quote and end of the purchase.
    pub(crate) purchase: Vec<String>,
    pub(crate) source_kind: String,
}

impl Run {
    pub(crate) fn read(id: RowId, found: <RunRow as kit_db::Query>::Row) -> Result<Self, Fault> {
        let damaged = || Fault::Damaged("run");
        let (state, _, number, key, amount, currency, pay_date, attempt, answer, saved, ..) =
            found.clone();
        let (.., party, biller, reference_ref, hash, auto, purchase) = found;
        let mut auto = auto.split(' ').map(str::to_owned);
        let mut next = || auto.next().ok_or_else(damaged);
        let (auto_state, source_kind, source) = (next()?, next()?, next()?);
        let (mandate, limit) = (next()?, next()?);
        Ok(Self {
            id,
            state,
            number,
            key,
            amount: stored(&currency, amount)?,
            pay_date,
            attempt,
            answer,
            saved,
            party,
            biller,
            reference_ref,
            hash,
            auto: [auto_state, source, mandate, limit],
            purchase: purchase.split(' ').map(str::to_owned).collect(),
            source_kind,
        })
    }

    pub(crate) fn source(&self) -> Result<PaymentSource, Fault> {
        let name = if self.source_kind == "wallet" {
            "walletId"
        } else {
            "accountId"
        };
        let mut value = serde_json::Map::new();
        value.insert(name.to_owned(), json!(self.auto[1]));
        PaymentSource::accept(value.into()).map_err(|_| Fault::Damaged("source"))
    }

    pub(crate) fn active(&self) -> bool {
        self.auto[0] == "active"
    }

    pub(crate) fn limit(&self) -> Result<i64, Fault> {
        self.auto[3].parse().map_err(|_| Fault::Damaged("limit"))
    }

    /// The key of one attempt, for one use.
    pub(crate) fn parts(&self, attempt: i32) -> Vec<u8> {
        [self.id.as_bytes().as_slice(), &attempt.to_be_bytes()].concat()
    }
}

/// Whether a bill is above the limit of its set-up: then no part of it is paid (PMT-044).
pub(crate) const fn above(units: i64, limit: i64) -> bool {
    units > limit
}

/// The time at which the next attempt may be made, if one is left.
pub(crate) fn attempt_time(rules: &Rules, attempts: i32) -> Option<u32> {
    let Ok(made) = usize::try_from(attempts) else {
        return None;
    };
    match made.checked_sub(1) {
        None => Some(rules.auto_pay_minute),
        Some(retry) => rules.auto_pay_retry_minutes.get(retry).copied(),
    }
}

pub(crate) fn pause_after(rules: &Rules) -> Result<i32, Fault> {
    i32::try_from(rules.auto_pay_pause_after).map_err(|_| Fault::Damaged("setting"))
}

pub(crate) fn run_id(id: RowId) -> Result<kit_contract::UuidText, Fault> {
    uuid(*id.as_bytes())
}

/// Whose saved biller it is.
pub(crate) async fn party_of(tx: &mut Tx<'_>, saved: &str) -> Result<PartyId, Fault> {
    let found = tx.optional::<SavedParty>((saved,)).await?;
    let (party,) = found.ok_or(Fault::Damaged("saved biller"))?;
    PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))
}

/// Ends a run, with its event where it did not pay.
pub(crate) async fn close(
    tx: &mut Tx<'_>,
    rules: &Rules,
    id: RowId,
    saved: &str,
    state: &str,
    reason: &str,
) -> Result<(), Fault> {
    let params = (id, state, reason, pause_after(rules)?);
    let closed = tx.all::<CloseRun>(params).await?;
    if state == "failed" && closed.first().is_some_and(|(done,)| *done) {
        let event = PaymentEvent::AutoPayFailed(PaymentAutoPayFailed {
            party_id: party_of(tx, saved).await?,
            run_id: run_id(id)?,
            saved_biller_id: SavedBillerId::parse(saved).map_err(|_| Fault::Damaged("saved"))?,
            reason_code: code(reason)?,
        });
        kit_events::write(tx, run_id(id)?.as_str(), &event).await?;
    }
    Ok(())
}

pub(crate) async fn upcoming(
    tx: &mut Tx<'_>,
    id: RowId,
    saved: &str,
    amount: Money,
    pay_date: &str,
) -> Result<(), Fault> {
    let event = PaymentEvent::AutoPayUpcoming(PaymentAutoPayUpcoming {
        party_id: party_of(tx, saved).await?,
        run_id: run_id(id)?,
        saved_biller_id: SavedBillerId::parse(saved).map_err(|_| Fault::Damaged("saved"))?,
        amount,
        pay_date: BusinessDate::parse(pay_date).map_err(|_| Fault::Damaged("date"))?,
    });
    kit_events::write(tx, run_id(id)?.as_str(), &event).await?;
    Ok(())
}

impl<O: Outside> PaymentModule<O> {
    /// Looks at the bills of active set-ups, each once a day, and announces the payment
    /// `payment.autoPayNotice` before its date (PMT-043). To be called by a timer; how many
    /// set-ups were looked at.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn notice_bills(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        let limit = i64::from(limit.clamp(1, 100));
        let rules = self.rules();
        let today = rules.today.as_str();
        self.boundaries
            .step_boundary(Boundary::new(NAME, "notice_bills", Moment::BeforeChange));
        let taken = ctx
            .transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<TakeAutos>((limit, today)).await?) })
            })
            .await?;
        let count = taken.len();
        for (id, saved, party, biller, reference_ref, hash, limit, currency) in taken {
            let auto = Auto {
                id,
                saved,
                party,
                biller,
                reference_ref,
                hash,
                limit,
                currency,
            };
            if self.outside.active(&auto.party).await.ok() != Some(true) {
                continue;
            }
            match self.notice(ctx, &rules, &auto).await {
                Ok(true) => {}
                Ok(false) | Err(Fault::Own(_) | Fault::Damaged(_)) => continue,
                Err(fault) => return Err(fault.into()),
            }
            self.boundaries.step_boundary(Boundary::new(
                NAME,
                "notice_bills",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(NAME), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<AutoLooked>((id, today)).await?) })
            })
            .await?;
        }
        Ok(count)
    }

    pub(crate) async fn read_bill(
        &self,
        rules: &Rules,
        biller: &Biller,
        reference_ref: &str,
    ) -> Result<(String, Bill), Fault> {
        let held = self.outside.reference(reference_ref).await?;
        let whole = held.ok_or(Fault::Damaged("reference"))?;
        let external = biller.external_code.as_str();
        let read = within(rules, self.outside.get_bill(external, &whole)).await?;
        let bill = due(&read, &whole, biller)?;
        Ok((whole, bill))
    }

    pub(crate) async fn biller_at(&self, ctx: &mut Context, id: &str) -> Result<Biller, Fault> {
        let id: BillerId = id.parse().map_err(|_| Fault::Damaged("biller"))?;
        self.biller_of(ctx, id).await
    }

    /// Whether the set-up is done for today.
    pub(crate) async fn notice(
        &self,
        ctx: &mut Context,
        rules: &Rules,
        auto: &Auto,
    ) -> Result<bool, Fault> {
        let biller = self.biller_at(ctx, &auto.biller).await?;
        if biller.shown.state == PaymentBillerState::Stopped || !biller.shown.reads_bill {
            return Ok(false);
        }
        let bill = match self.read_bill(rules, &biller, &auto.reference_ref).await {
            Ok((_, bill)) => bill,
            Err(Fault::Own(PaymentError::NothingToPay | PaymentError::ReferenceUnknown)) => {
                return Ok(true);
            }
            Err(fault) => return Err(fault),
        };
        let amount = bill.amount_due;
        if amount.currency().code() != auto.currency {
            return Ok(false);
        }
        let number = bill.bill_no.as_deref();
        let units = amount.minor_units();
        let date = bill.due_date.as_deref();
        let key = self.bill_key(&auto.biller, auto.hash, number, date, units);
        let parts: [&[u8]; 2] = [auto.id.as_bytes(), key.as_bytes()];
        let id = row(uuid(self.keys.short("auto run", &parts))?.as_str())?;
        let notice =
            i32::try_from(rules.auto_pay_notice_days).map_err(|_| Fault::Damaged("days"))?;
        let (today, above) = (rules.today.as_str(), above(units, auto.limit));
        let (auto_id, saved) = (auto.id, auto.saved.as_str());
        self.boundaries
            .step_boundary(Boundary::new(NAME, "notice", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                let params = (id, auto_id, key, units, today, date, notice);
                let made = tx.all::<InsertRun>(params).await?;
                let Some((pay_date,)) = made.into_iter().next() else {
                    return Ok(true);
                };
                if above {
                    close(tx, rules, id, saved, "failed", "above_limit").await?;
                } else {
                    upcoming(tx, id, saved, amount, &pay_date).await?;
                }
                Ok::<_, Fault>(true)
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::above;

    // Verifies: PMT-044.
    // Example: PMT-044/a.
    #[test]
    fn a_bill_one_unit_above_the_limit_is_not_paid() {
        assert!(above(100_001, 100_000));
        assert!(!above(100_000, 100_000));
        assert!(!above(1, i64::MAX));
    }
}

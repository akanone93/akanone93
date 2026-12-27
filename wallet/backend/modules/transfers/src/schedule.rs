// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Setting up and managing schedules (TRF-040 to TRF-043, TRF-050). A schedule moves no money
//! here: it rests on a mandate of movement, and `run` executes it.

use kit_contract::{Admitted, Approval, Declared};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_ids::ScheduleId;
use kit_money::{Currency, Money};
use serde_json::json;

use crate::fault::{Fault, invalid, not_found, unbuilt};
use crate::module::{TransferModule, customer};
use crate::once::Once;
use crate::ports::Outside;
use crate::queries::{AddSchedule, ApprovalUsed, ChangeSchedule, SetMandate};
use crate::row::Row;
use crate::run_ports::{MandateTerms, Mandated};
use crate::{
    ChangeScheduleRequest, ChangeScheduleResponse, CreateScheduleRequest, CreateScheduleResponse,
    TransferError, TransferEvent, TransferFrequency, TransferNameResult, TransferScheduleCreated,
    TransferSource, op,
};

/// The terms of a new schedule that hold.
struct Checked {
    today: String,
    source: String,
    payee: String,
    target: String,
    currency: Currency,
    limit: Money,
}

/// The ID of an approval of exactly a mandate (TRF-040).
fn approval<O: Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    let approved = admitted.evidence().approval();
    let approved = approved.filter(|a| a.act().as_str() == "mandate");
    if admitted.demand(&[Approval::Approve]).is_err() {
        return Err(TransferError::ScheduleApprovalNeeded.into());
    }
    let approved = approved.ok_or(TransferError::ScheduleApprovalNeeded)?;
    Ok(approved.id().to_string())
}

/// The rule of TRF-041: the day of a month belongs to months, one end at most, none for once.
fn rhythm(request: &CreateScheduleRequest, today: &str) -> Result<(), Fault> {
    let start = request.start_date.to_string();
    let end = request.end_date.map(|d| d.to_string());
    let once = request.frequency == TransferFrequency::Once;
    let bad = start.as_str() < today
        || request.day_of_month.is_some_and(|day| {
            request.frequency != TransferFrequency::Monthly || !(1..=32).contains(&day)
        })
        || (end.is_some() && request.count.is_some())
        || (once && (end.is_some() || request.count.is_some()))
        || end.is_some_and(|end| end < start)
        || request
            .count
            .is_some_and(|count| count == 0 || i32::try_from(count).is_err());
    if bad {
        return Err(TransferError::ScheduleInvalid.into());
    }
    Ok(())
}

/// Whether the mandate is the one of this person and module.
fn own_mandate(mandated: &Mandated, party: &str, asked: &MandateTerms) -> Result<(), Fault> {
    // Payee, limit, rhythm and end are what the confirmation named (TRF-040).
    if mandated.terms != *asked {
        return Err(TransferError::ScheduleApprovalNeeded.into());
    }
    let known = kit_ids::MandateId::parse(&mandated.mandate_id).is_ok();
    if known && mandated.party_id == party && mandated.owner == "transfers" {
        Ok(())
    } else {
        Err(Fault::Damaged("mandate"))
    }
}

/// The terms of the mandate that replaces the one of this schedule.
fn changed_terms(row: &Row, target: &str, limit: Money) -> Result<MandateTerms, Fault> {
    let frequency = TransferFrequency::of(row.text("frequency")?);
    let count = row.number("count").ok();
    Ok(MandateTerms {
        destination: target.to_owned(),
        most: limit,
        rhythm: frequency.ok_or(Fault::Damaged("frequency"))?,
        executions: count.and_then(|c| u32::try_from(c).ok()),
        last_day: row.maybe("end_date").map(str::to_owned),
    })
}

/// Whether what is asked for stands already.
fn stored(row: &Row, request: &ChangeScheduleRequest) -> Result<bool, Fault> {
    let amount = row.money("amount")?;
    let limit = row.money("amount_limit")?;
    let payee = request.payee_id.map(|p| p.to_string());
    Ok(request.amount.is_none_or(|a| a == amount)
        && request.amount_limit.is_none_or(|l| l == limit)
        && payee.is_none_or(|p| row.maybe("payee_id") == Some(p.as_str())))
}

/// The amount and the most, both positive, of the source's currency.
fn amounts(amount: Money, limit: Money, currency: Currency) -> Result<(), Fault> {
    let fits = amount.currency() == currency
        && limit.currency() == currency
        && amount.minor_units() > 0
        && amount.minor_units() <= limit.minor_units();
    if fits { Ok(()) } else { Err(invalid("amount")) }
}

impl<O: Outside> TransferModule<O> {
    /// The wallet that a schedule pays: a usable own payee with a wallet, whose name check
    /// counts and matches or cannot be made. Accounts outside have no mandate yet.
    async fn schedule_target(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        payee: &str,
        currency: Currency,
    ) -> Result<String, Fault> {
        let target = self.load(ctx, party, payee).await?;
        let wallet = target.wallet.as_ref().ok_or_else(unbuilt)?;
        if !wallet.may_receive {
            return Err(TransferError::PayeeNotUsable.into());
        }
        if wallet.currency != currency {
            return Err(invalid("amount"));
        }
        let wallet = wallet.wallet_id.clone();
        let check = self.name_check(ctx, party, once, &target, None).await?;
        match check.result {
            TransferNameResult::Match | TransferNameResult::NotPossible => Ok(wallet),
            _ => Err(TransferError::NameConfirmationNeeded.into()),
        }
    }

    pub(crate) async fn create_schedule_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateSchedule>,
        request: CreateScheduleRequest,
    ) -> Result<CreateScheduleResponse, Fault> {
        let name = "transfer.CreateSchedule";
        let party = customer(admitted)?;
        let approval = approval(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, name).await? {
            let schedule = self.schedule_view(ctx, &first, Some(&party)).await?;
            return Ok(CreateScheduleResponse { schedule });
        }
        let id = self
            .new_schedule(ctx, admitted, &once, (&party, &approval), &request)
            .await?;
        self.end(ctx, &once, name, id.clone()).await?;
        let schedule = self.schedule_view(ctx, &id, Some(&party)).await?;
        Ok(CreateScheduleResponse { schedule })
    }

    /// What a new schedule is to pay, after every check of its terms.
    async fn checked_terms(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: &str,
        request: &CreateScheduleRequest,
    ) -> Result<Checked, Fault> {
        let today = self.outside.local_now().date;
        rhythm(request, &today)?;
        let TransferSource::WalletId(source) = &request.source else {
            return Err(unbuilt());
        };
        let source = source.to_string();
        let wallet = self.outside.by_id(&source).await?;
        let wallet = wallet.filter(|w| w.wallet_id == source && w.owner == party);
        let currency = wallet.ok_or_else(not_found)?.currency;
        let limit = request.amount_limit.unwrap_or(request.amount);
        amounts(request.amount, limit, currency)?;
        let payee = request.payee_id.to_string();
        let target = self
            .schedule_target(ctx, party, once, &payee, currency)
            .await?;
        if target == source {
            return Err(invalid("receiver"));
        }
        Ok(Checked {
            today,
            source,
            payee,
            target,
            currency,
            limit,
        })
    }

    /// Stores the schedule, then hands it to movement as a mandate (TRF-040).
    async fn new_schedule(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateSchedule>,
        once: &Once,
        (party, approval): (&str, &str),
        request: &CreateScheduleRequest,
    ) -> Result<String, Fault> {
        let name = "transfer.CreateSchedule";
        let Checked {
            today,
            source,
            payee,
            target,
            currency,
            limit,
        } = self.checked_terms(ctx, once, party, request).await?;
        let id = schedule_id(once.derive(&self.keys, "schedule"))?;
        let end = request.end_date.map(|d| d.to_string());
        let row = json!({
            "id": id, "party_id": party, "source_wallet_id": source, "payee_id": payee,
            "target_wallet_id": target, "amount": request.amount.minor_units(),
            "amount_limit": limit.minor_units(), "currency": currency.code(),
            "frequency": request.frequency.code(), "start_date": request.start_date.to_string(),
            "month_day": request.day_of_month, "end_date": end, "count": request.count,
            "day_rule": request.non_business_day.code(), "approval_id": approval,
            "not_before": today,
        })
        .to_string();
        let row = row.as_str();
        let stored = ctx
            .transaction_boxed(Cause::operation(name), |tx| {
                Box::pin(async move {
                    let stored = tx.optional::<AddSchedule>((row,)).await?;
                    Ok::<_, Fault>(stored)
                })
            })
            .await?;
        if stored.is_none_or(|(word,)| word == "approval") {
            return Err(TransferError::ScheduleApprovalNeeded.into());
        }
        let terms = MandateTerms {
            destination: target,
            most: limit,
            rhythm: request.frequency,
            executions: request.count,
            last_day: end,
        };
        let mandated = self.outside.put_mandate(admitted, &terms).await?;
        own_mandate(&mandated, party, &terms)?;
        self.keep_mandate(ctx, &id, party, &mandated).await?;
        Ok(id)
    }

    /// Notes the mandate of a new schedule and tells once that the schedule started.
    async fn keep_mandate(
        &self,
        ctx: &mut Context,
        id: &str,
        party: &str,
        mandated: &Mandated,
    ) -> Result<(), Fault> {
        let dates = self.dates_after(ctx, id, None).await?;
        let first = dates.first().map(ToString::to_string);
        let first = first
            .map(|day| kit_ids::BusinessDate::parse(&day))
            .transpose();
        let first = first.map_err(|_| Fault::Damaged("date"))?;
        let schedule_id = ScheduleId::parse(id).map_err(|_| Fault::Damaged("schedule"))?;
        let party_id = kit_ids::PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?;
        ctx.transaction_boxed(Cause::operation("transfer.CreateSchedule"), |tx| {
            Box::pin(async move {
                let set = tx
                    .run::<SetMandate>((id, &mandated.mandate_id, mandated.active))
                    .await?;
                if let (true, Some(next_date)) = (set > 0, first) {
                    let event = TransferEvent::ScheduleCreated(TransferScheduleCreated {
                        schedule_id,
                        party_id,
                        next_date,
                    });
                    kit_events::write(tx, id, &event).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn change_schedule_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangeSchedule>,
        request: ChangeScheduleRequest,
    ) -> Result<ChangeScheduleResponse, Fault> {
        let name = "transfer.ChangeSchedule";
        let party = customer(admitted)?;
        let approval = approval(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        let id = request.schedule_id.to_string();
        if self.begin(ctx, &once, name).await?.is_some() {
            let schedule = self.schedule_view(ctx, &id, Some(&party)).await?;
            return Ok(ChangeScheduleResponse { schedule });
        }
        let row = self.schedule_row(ctx, &id, Some(&party)).await?;
        // The change of this very approval is stored: only the answer was lost.
        if row.maybe("approval_id") != Some(approval.as_str()) {
            self.apply_change(ctx, admitted, &once, &row, &approval, &request)
                .await?;
        } else if !stored(&row, &request)? {
            return Err(TransferError::ScheduleApprovalNeeded.into());
        }
        self.end(ctx, &once, name, id.clone()).await?;
        let schedule = self.schedule_view(ctx, &id, Some(&party)).await?;
        Ok(ChangeScheduleResponse { schedule })
    }

    /// The new amount and most, after the version, the state and the approval were checked.
    async fn may_change(
        &self,
        ctx: &mut Context,
        row: &Row,
        approval: &str,
        request: &ChangeScheduleRequest,
    ) -> Result<(Money, Money, Currency), Fault> {
        if request.etag.as_str() != format!("e{}", row.number("etag")?) {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        if !matches!(row.text("state")?, "active" | "paused") {
            return Err(TransferError::ScheduleInvalid.into());
        }
        let used = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<ApprovalUsed>((approval,))))
            .await?;
        if used.is_none_or(|(used,)| used) {
            return Err(TransferError::ScheduleApprovalNeeded.into());
        }
        let amount = request.amount.map_or_else(|| row.money("amount"), Ok)?;
        let old = row.money("amount_limit")?;
        let limit = request.amount_limit.unwrap_or_else(|| {
            if old.minor_units() < amount.minor_units() {
                amount
            } else {
                old
            }
        });
        amounts(amount, limit, old.currency())?;
        Ok((amount, limit, old.currency()))
    }

    async fn apply_change(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangeSchedule>,
        once: &Once,
        row: &Row,
        approval: &str,
        request: &ChangeScheduleRequest,
    ) -> Result<(), Fault> {
        let changed = Fault::General(GeneralError::ChangedMeanwhile);
        let (id, party) = (row.text("id")?, row.text("party_id")?);
        let (amount, limit, currency) = self.may_change(ctx, row, approval, request).await?;
        let kept = row.text("payee_id")?.to_owned();
        let payee = request.payee_id.map_or(kept, |payee| payee.to_string());
        let target = self
            .schedule_target(ctx, party, once, &payee, currency)
            .await?;
        if target == row.text("source_wallet_id")? {
            return Err(invalid("receiver"));
        }
        let former = row.text("mandate_id")?;
        let terms = changed_terms(row, &target, limit)?;
        let mandated = self
            .outside
            .replace_mandate(admitted, &terms, former)
            .await?;
        own_mandate(&mandated, party, &terms)?;
        if mandated.mandate_id == former {
            return Err(Fault::Damaged("mandate"));
        }
        let etag = row.small("etag")?;
        let (payee, target, new) = (payee.as_str(), target.as_str(), &mandated);
        let written = ctx
            .transaction_boxed(Cause::operation("transfer.ChangeSchedule"), |tx| {
                Box::pin(async move {
                    let written = tx
                        .run::<ChangeSchedule>((
                            id,
                            payee,
                            target,
                            amount.minor_units(),
                            limit.minor_units(),
                            approval,
                            &new.mandate_id,
                            new.active,
                            former,
                            etag,
                        ))
                        .await?;
                    Ok::<_, Fault>(written)
                })
            })
            .await?;
        if written == 0 {
            // Cancelled or changed in the same moment: the new mandate must not stay.
            self.outside.end_mandate(&mandated.mandate_id).await?;
            return Err(changed);
        }
        Ok(())
    }
}

/// A `sch_` ID from 16 bytes of a keyed hash, with the version and variant of an ID.
fn schedule_id(mut bytes: [u8; 16]) -> Result<String, Fault> {
    for (place, byte) in bytes.iter_mut().enumerate() {
        match place {
            6 => *byte = (*byte & 0x0f) | 0x70,
            8 => *byte = (*byte & 0x3f) | 0x80,
            _ => {}
        }
    }
    let id = ScheduleId::from_bytes(bytes).map_err(|_| Fault::Damaged("schedule"))?;
    Ok(id.to_string())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    use kit_contract::Wire;
    use serde_json::{Value, json};

    use super::rhythm;
    use crate::CreateScheduleRequest;

    // Verifies: TRF-041.
    #[test]
    fn a_rhythm_has_one_end_at_most_and_a_day_only_in_months() {
        let fits = |change: Value| {
            let mut value = json!({
                "source": {"walletId": "wal_01m8qedc00e008000000000001"},
                "payeeId": "pye_01m8qedc00e008000000000001",
                "amount": {"currencyCode": "ETB", "minorUnits": "100"},
                "frequency": "TRANSFER_FREQUENCY_MONTHLY", "startDate": "2027-01-31",
                "nonBusinessDay": "TRANSFER_DAY_RULE_AFTER",
            });
            if let (Value::Object(all), Value::Object(change)) = (&mut value, change) {
                all.extend(change);
            }
            rhythm(&CreateScheduleRequest::accept(value).unwrap(), "2027-01-31").is_ok()
        };
        let (daily, once) = ("TRANSFER_FREQUENCY_DAILY", "TRANSFER_FREQUENCY_ONCE");
        for good in [
            json!({}),
            json!({"dayOfMonth": 1}),
            json!({"dayOfMonth": 32}),
            json!({"endDate": "2027-01-31"}),
            json!({"count": 1}),
            json!({"frequency": once}),
        ] {
            assert!(fits(good.clone()), "{good}");
        }
        for bad in [
            json!({"startDate": "2027-01-30"}),
            json!({"dayOfMonth": 0}),
            json!({"dayOfMonth": 33}),
            json!({"dayOfMonth": 1, "frequency": daily}),
            json!({"endDate": "2027-01-30"}),
            json!({"endDate": "2027-05-01", "count": 3}),
            json!({"count": 0}),
            json!({"count": 1, "frequency": once}),
            json!({"endDate": "2027-05-01", "frequency": once}),
        ] {
            assert!(!fits(bad.clone()), "{bad}");
        }
    }
}

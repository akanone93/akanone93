// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The changing operations. A person of a counterparty reaches only the own batches; what
//! belongs to somebody else is refused as if it did not exist.

use kit_contract::{Admitted, Caller, Declared, Wire};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::Instant as At;

use crate::close::{Instant, Version};
use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, cause, hold, load, publish, rows, stored, told_held};
use crate::ports::{Booking, Decision, Outside, Registration, Standing};
use crate::queries::{
    Approve, Counterparty, HoldSuspended, KeepAnswer, LockBatches, PartiesOf, PutAccount,
    RequestBatch, RetryFailed, Schedule, TakeKey, VersionInForce,
};
use crate::{
    ApproveBatchRequest, ApproveBatchResponse, HoldBatchRequest, HoldBatchResponse,
    PayOutNowRequest, PayOutNowResponse, SetPayoutAccountRequest, SetPayoutAccountResponse,
    SettlementBatch, SettlementBatchDecision, SettlementBatchKind, SettlementDestination,
    SettlementDestinationState, SettlementError, SettlementEvent, SettlementPayTo,
    SettlementPayoutAccountChanged, op,
};

/// Who asks, under which key and for what.
pub(crate) struct Once {
    pub(crate) caller: String,
    pub(crate) key: String,
    pub(crate) content: String,
}

pub(crate) fn once<O: Declared>(
    admitted: &Admitted<O>,
    request: &O::Request,
) -> Result<Once, Fault> {
    let principal = admitted.principal();
    let key = admitted
        .key()
        .ok_or(Fault::General(GeneralError::InvalidRequest {
            field: "key",
        }))?;
    Ok(Once {
        caller: format!("{}:{}", principal.caller().word(), principal.name()),
        key: key.to_string(),
        content: request.write().to_string(),
    })
}

/// The first answer of this key, or `None` where the change is still to be made.
pub(crate) async fn first<A: Wire>(
    tx: &mut Tx<'_>,
    operation: &str,
    o: &Once,
) -> Result<Option<A>, Fault> {
    let keys = (
        o.caller.as_str(),
        operation,
        o.key.as_str(),
        o.content.as_str(),
    );
    let row = tx
        .optional::<TakeKey>(keys)
        .await?
        .ok_or(Fault::Damaged("answer"))?;
    match (row.0.as_str(), row.1) {
        ("NEW", _) => Ok(None),
        ("SAME", Some(answer)) => crate::module::read(&answer).map(Some),
        _ => Err(Fault::General(GeneralError::KeyReused)),
    }
}

pub(crate) async fn keep(
    tx: &mut Tx<'_>,
    operation: &str,
    o: &Once,
    answer: &impl Wire,
) -> Result<(), Fault> {
    let answer = answer.write().to_string();
    let row = (
        o.caller.as_str(),
        operation,
        o.key.as_str(),
        o.content.as_str(),
        answer.as_str(),
    );
    tx.run::<KeepAnswer>(row).await?;
    Ok(())
}

/// The first answer of a payout at once under this key; with `answer`, keeps it if there is
/// none yet. Two calls at one moment get the same one.
async fn kept_at_once(
    boundaries: &Boundaries,
    ctx: &mut Context,
    o: &Once,
    answer: Option<&PayOutNowResponse>,
) -> Result<Option<PayOutNowResponse>, Fault> {
    const NAME: &str = "PayOutNow";
    let boundary = Boundary::new("settlement.KeptAtOnce", "store", Moment::BeforeChange);
    boundaries.step_boundary(boundary);
    ctx.transaction_boxed(cause("settlement.PayOutNow"), |tx| {
        Box::pin(async move {
            let kept = first::<PayOutNowResponse>(tx, NAME, o).await?;
            if let (None, Some(answer)) = (&kept, answer) {
                keep(tx, NAME, o, answer).await?;
            }
            Ok::<_, Fault>(kept)
        })
    })
    .await
}

/// Who sees the batches of a merchant, and who may take its money out.
pub(crate) const REPORT: &[&str] = &["shop.report", "shop.owner"];
pub(crate) const OWNER: &[&str] = &["shop.owner"];

impl<O: Outside> SettlementModule<O> {
    /// A person reaches a counterparty only if it is the own one, or with one of these rights of
    /// its party (merchants.md 10.2). The pass proves the person, also where a module hands it
    /// on, and the table of this module names the party; no other part is believed (`ARC-087`).
    pub(crate) async fn own<P: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<P>,
        counterparty: &str,
        rights: &[&str],
    ) -> Result<(), Fault> {
        let principal = admitted.principal();
        let role = principal.person_role().unwrap_or(principal.caller());
        if !matches!(role, Caller::Merchant | Caller::Business | Caller::Agent) {
            return Ok(());
        }
        let parties = rows!(ctx, PartiesOf, (counterparty,))?;
        let whom = match principal.acting_for() {
            None => principal.party().map(|own| own.to_string()),
            Some(whom) => rights
                .iter()
                .any(|right| whom.holds(right))
                .then(|| whom.whom().to_string()),
        };
        let whom = whom.ok_or_else(not_found)?;
        if parties.is_empty() || parties.iter().any(|(party,)| *party != whom) {
            return Err(not_found());
        }
        Ok(())
    }

    /// The agreement in force and the party, if a payout at once may be asked for now.
    pub(crate) async fn gate(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        currency: &str,
    ) -> Result<(String, Version, At), Fault> {
        let row = rows!(ctx, Counterparty, (counterparty, currency))?.pop();
        let (party, _, agreement, suspended, _) = row.ok_or_else(not_found)?;
        let version = rows!(ctx, VersionInForce, (agreement.as_str(),))?.pop();
        // Where none is in force yet, the date is that of the newest one.
        let number = version.as_ref().map_or(0, |v| v.0);
        let schedule = rows!(ctx, Schedule, (agreement.as_str(), number))?.pop();
        let schedule = schedule.ok_or(Fault::Damaged("agreement"))?.0;
        let next_payout = self.date_of(&schedule).await?;
        let not_offered = SettlementError::InstantNotOffered { next_payout };
        // Not agreed, timing `delayed` or no version in force (`STL-028`).
        let version = version.filter(|v| v.8 && v.1 == 0);
        let version = version.ok_or(Fault::Own(not_offered))?;
        match self.outside.standing(counterparty).await {
            Standing::Active if !suspended => Ok((party, version, next_payout)),
            Standing::Unknown => Err(down()),
            _ => Err(SettlementError::BatchHeld { next_payout }.into()),
        }
    }

    /// Where a payout at once would go.
    pub(crate) async fn destination(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        party: &str,
        currency: &str,
        (pay_to, version): (SettlementPayTo, &Version),
    ) -> Result<String, Fault> {
        if pay_to == SettlementPayTo::Wallet {
            let agreed = version.7.clone().filter(|_| version.6 == "wallet");
            return match agreed {
                Some(wallet) => Ok(wallet),
                None => self
                    .outside
                    .wallet_of(counterparty, currency)
                    .await
                    .ok_or_else(down),
            };
        }
        match self.account(ctx, counterparty, party).await? {
            Ok(entry) => Ok(entry.destination_id),
            Err(Some(_)) => Err(SettlementError::PayoutAccountWaiting.into()),
            Err(None) => Err(SettlementError::PayoutAccountMissing.into()),
        }
    }

    /// The batch that was closed under this key.
    async fn closed_under(&self, ctx: &mut Context, o: &Once) -> Result<Option<String>, Fault> {
        let row = rows!(ctx, RequestBatch, (o.caller.as_str(), o.key.as_str()))?.pop();
        match row {
            Some((content, id)) if content == o.content => Ok(Some(id)),
            Some(_) => Err(Fault::General(GeneralError::KeyReused)),
            None => Ok(None),
        }
    }

    async fn close_at_once(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PayOutNow>,
        request: &PayOutNowRequest,
        o: &Once,
    ) -> Result<String, Fault> {
        let counterparty = request.counterparty.as_str();
        let currency = request.amount.currency();
        if request.charge.currency() != currency {
            return Err(Fault::General(GeneralError::InvalidRequest {
                field: "charge",
            }));
        }
        let currency = currency.code();
        let (party, version, next_payout) = self.gate(ctx, counterparty, currency).await?;
        let to = (request.pay_to, &version);
        let destination = self
            .destination(ctx, counterparty, &party, currency, to)
            .await?;
        // What was confirmed names where it goes; a request without it confirms nothing.
        if request
            .destination_id
            .as_ref()
            .map(kit_contract::Code::as_str)
            != Some(&*destination)
        {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let signed = admitted.evidence().signed();
        let confirmed = Instant {
            caller: o.caller.clone(),
            key: o.key.clone(),
            content: o.content.clone(),
            amount: request.amount.minor_units(),
            charge: request.charge.minor_units(),
            pay_to: if request.pay_to == SettlementPayTo::Wallet {
                "wallet"
            } else {
                "account"
            },
            destination_id: Some(destination),
            prepared_by: signed.map(|s| s.staff().to_string()),
            next_payout,
        };
        let kind = SettlementBatchKind::Instant;
        let closed = self
            .close(ctx, counterparty, currency, kind, Some(&confirmed))
            .await?;
        closed.ok_or(Fault::General(GeneralError::ChangedMeanwhile))
    }

    /// `PayOutNow`: the batch of the key, closed once, then paid as far as it can be.
    pub(crate) async fn at_once(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PayOutNow>,
        request: &PayOutNowRequest,
    ) -> Result<PayOutNowResponse, Fault> {
        self.own(ctx, admitted, request.counterparty.as_str(), OWNER)
            .await?;
        let o = once(admitted, request)?;
        if let Some(answer) = kept_at_once(&self.boundaries, ctx, &o, None).await? {
            return Ok(answer);
        }
        let id = match self.closed_under(ctx, &o).await? {
            Some(id) => id,
            None => match self.close_at_once(ctx, admitted, request, &o).await {
                Ok(id) => id,
                // The same key at the same moment: the other one has done it.
                Err(refused) => self.closed_under(ctx, &o).await?.ok_or(refused)?,
            },
        };
        // What cannot be paid now stays as it is stored and is taken up again.
        let found = match self.settle(ctx, &id).await {
            Ok(found) => found,
            Err(_) => load(ctx, &id).await?.ok_or_else(not_found)?,
        };
        let answer = PayOutNowResponse { batch: found.batch };
        let first = kept_at_once(&self.boundaries, ctx, &o, Some(&answer)).await?;
        Ok(first.unwrap_or(answer))
    }

    /// `SetPayoutAccount`: the confirmation goes to the register unchanged (`STL-003`).
    pub(crate) async fn set_account(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetPayoutAccount>,
        request: &SetPayoutAccountRequest,
    ) -> Result<SetPayoutAccountResponse, Fault> {
        const NAME: &str = "SetPayoutAccount";
        let o = once(admitted, request)?;
        let counterparty = request.counterparty.as_str();
        let party = request.party_id.to_string();
        let account = request.account_id.to_string();
        let (o, party) = (&o, party.as_str());
        let boundary = Boundary::new("settlement.SetAccount", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let kept: Option<SetPayoutAccountResponse> = ctx
            .transaction_boxed(cause("settlement.SetPayoutAccount"), |tx| {
                Box::pin(async move {
                    let kept = first(tx, NAME, o).await?;
                    let known = tx.all::<PartiesOf>((counterparty,)).await?;
                    if known.is_empty() || known.iter().any(|row| row.0 != party) {
                        return Err(not_found());
                    }
                    Ok::<_, Fault>(kept)
                })
            })
            .await?;
        if let Some(answer) = kept {
            return Ok(answer);
        }
        let key = format!("{}:{}", o.caller, o.key);
        let order = Registration {
            key: &key,
            counterparty,
            party_id: party,
            account_id: &account,
            confirmation: &request.confirmation,
        };
        let entry = self.outside.register(&order).await.map_err(|_| down())?;
        let entry = entry.ok_or_else(not_found)?;
        if entry.counterparty != counterparty || entry.party_id != party {
            return Err(down());
        }
        let state = match (entry.ended, entry.active) {
            (true, _) => SettlementDestinationState::Ended,
            (false, true) => SettlementDestinationState::Active,
            (false, false) => SettlementDestinationState::Waiting,
        };
        let destination = SettlementDestination {
            destination_id: crate::module::code(&entry.destination_id)?,
            counterparty: request.counterparty.clone(),
            party_id: request.party_id,
            state,
            usable_from: entry.usable_from,
        };
        let answer = SetPayoutAccountResponse { destination };
        let (answer_ref, id) = (&answer, entry.destination_id.as_str());
        let boundary = Boundary::new("settlement.SetAccount", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.SetPayoutAccount"), |tx| {
            Box::pin(async move {
                if let Some(kept) = first::<SetPayoutAccountResponse>(tx, NAME, o).await? {
                    return Ok(kept);
                }
                // An account that is being ended is not revived.
                if tx.run::<PutAccount>((counterparty, id, party)).await? == 0 {
                    return Err(down());
                }
                tx.run::<RetryFailed>((counterparty,)).await?;
                // A decision from before a suspension releases nothing (`STL-026`).
                for (held,) in tx.all::<HoldSuspended>((counterparty,)).await? {
                    told_held(tx, &held, "suspended").await?;
                }
                let d = &answer_ref.destination;
                let event = SettlementEvent::PayoutAccountChanged(SettlementPayoutAccountChanged {
                    counterparty: d.counterparty.clone(),
                    party_id: d.party_id,
                    destination_id: d.destination_id.clone(),
                    state: d.state,
                    usable_from: d.usable_from,
                });
                publish(tx, counterparty, &event).await?;
                keep(tx, NAME, o, answer_ref).await?;
                Ok::<_, Fault>(answer_ref.clone())
            })
        })
        .await
    }

    /// `ApproveBatch`: two people release held batches, or carry them (`STL-021`).
    pub(crate) async fn approve(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ApproveBatch>,
        request: &ApproveBatchRequest,
    ) -> Result<ApproveBatchResponse, Fault> {
        let o = once(admitted, request)?;
        if let Some(kept) = first(tx, "ApproveBatch", &o).await? {
            return Ok(kept);
        }
        let signed = admitted
            .evidence()
            .signed()
            .filter(|_| admitted.holds("wallet.settlement.approve"));
        let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let first_signer = signed.staff().to_string();
        let second = signed.second().map(|s| s.to_string());
        let second = second.filter(|s| *s != first_signer && signed.reason().is_some());
        let second = second.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let ids: Vec<String> = request.batch_ids.iter().map(ToString::to_string).collect();
        let list = serde_json::json!(ids).to_string();
        let rows = tx.all::<LockBatches>((list.as_str(),)).await?;
        if rows.len() != ids.len() || rows.is_empty() {
            return Err(not_found());
        }
        let (mut total, mut above) = (0_i64, false);
        for (_, state, payout, differs, step, prepared) in &rows {
            let prepared_by_signer = prepared
                .as_ref()
                .is_some_and(|p| *p == first_signer || *p == second);
            if state != "held" || *differs || prepared_by_signer {
                return Err(SettlementError::BatchState.into());
            }
            total = crate::calc::add(total, *payout)?;
            above |= step.is_none_or(|step| total > step);
        }
        let decision = Decision {
            first: &first_signer,
            second: &second,
            batch_ids: &ids,
            total,
            above_step: above,
        };
        if !self.outside.may_decide(&decision).await {
            return Err(self.still_held(tx, &ids).await?.into());
        }
        let carry = request.decision == SettlementBatchDecision::Carry;
        let state = if carry { "carried" } else { "approved" };
        let row = (list.as_str(), state, first_signer.as_str(), second.as_str());
        if tx.run::<Approve>(row).await? != u64::try_from(rows.len()).unwrap_or(0) {
            return Err(SettlementError::BatchState.into());
        }
        self.stops.point()?;
        let mut batches = Vec::new();
        for id in &ids {
            let found = stored(tx, id).await?.ok_or_else(not_found)?;
            if carry {
                self.release(tx, id, &found.batch).await?;
            }
            batches.push(found.batch);
        }
        let answer = ApproveBatchResponse { batches };
        self.stops.point()?;
        keep(tx, "ApproveBatch", &o, &answer).await?;
        self.stops.point()?;
        Ok(answer)
    }

    /// The refusal of a release, with the next date of the first batch.
    async fn still_held(&self, tx: &mut Tx<'_>, ids: &[String]) -> Result<SettlementError, Fault> {
        let id = ids.first().ok_or_else(not_found)?;
        let batch = stored(tx, id).await?.ok_or_else(not_found)?.batch;
        let agreement = batch.agreement_id.to_string();
        let number =
            i32::try_from(batch.agreement_version).map_err(|_| Fault::Damaged("version"))?;
        let schedule = tx
            .optional::<Schedule>((agreement.as_str(), number))
            .await?;
        let schedule = schedule.ok_or(Fault::Damaged("agreement"))?.0;
        let next_payout = self.date_of(&schedule).await?;
        Ok(SettlementError::BatchHeld { next_payout })
    }

    /// The hold over the payout of a carried batch ends; the next batch places its own.
    pub(crate) async fn release(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        batch: &SettlementBatch,
    ) -> Result<(), Fault> {
        let party = batch.party_id.map_or_else(String::new, |p| p.to_string());
        let booking = Booking {
            batch_id: id,
            party_id: &party,
            currency: batch.currency.code(),
            reserve_release: 0,
            reserve_keep: 0,
            debt_recovery: 0,
            hold: crate::calc::sub(0, batch.payout.minor_units())?,
        };
        self.outside.book(tx, &booking).await.map_err(|_| down())?;
        Ok(())
    }

    /// `HoldBatch`: one person stops a batch before its payout.
    pub(crate) async fn stop_batch(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::HoldBatch>,
        request: &HoldBatchRequest,
    ) -> Result<HoldBatchResponse, Fault> {
        let o = once(admitted, request)?;
        if let Some(kept) = first(tx, "HoldBatch", &o).await? {
            return Ok(kept);
        }
        let id = request.batch_id.to_string();
        stored(tx, &id).await?.ok_or_else(not_found)?;
        if !hold(tx, &id, request.reason_code.as_str()).await? {
            return Err(SettlementError::BatchState.into());
        }
        let batch = stored(tx, &id).await?.ok_or_else(not_found)?.batch;
        let answer = HoldBatchResponse { batch };
        keep(tx, "HoldBatch", &o, &answer).await?;
        Ok(answer)
    }
}

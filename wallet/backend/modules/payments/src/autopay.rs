// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Setting up and managing automatic payment (PMT-042, PMT-043, PMT-048, PMT-049). A set-up
//! is a mandate of movement; `autorun` carries it out.

use std::collections::BTreeMap;

use kit_contract::{Admitted, Approval, Caller, Declared, UuidText, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{BillerId, MandateId, PartyId};
use kit_money::Money;

use crate::check::payable;
use crate::fault::{Fault, invalid, not_found};
use crate::module::{PaymentModule, customer};
use crate::once::{Once, answer};
use crate::ports::{AutoTerms, Mandated, Outside};
use crate::queries::{
    ApprovalUsed, AutoForChange, AutoHeld, AutoSaved, AutoSetState, AutoViews, ChangeAuto,
    EndMandateRow, EndedOpen, EndedTold, InsertAuto, Obligations, RemoveAllSaved, RunForSkip,
    SkipRun, StopParty,
};
use crate::records::{row, uuid};
use crate::{
    CancelAutoPayRequest, CancelAutoPayResponse, PauseAutoPayRequest, PauseAutoPayResponse,
    PaymentAutoPay, PaymentAutoPayState, PaymentBillerState, PaymentError, PaymentRunState,
    PaymentSource, ResumeAutoPayRequest, ResumeAutoPayResponse, SetAutoPayRequest,
    SetAutoPayResponse, SkipAutoPayRequest, SkipAutoPayResponse, op,
};

const SET: &str = "payment.SetAutoPay";
const CANCEL: &str = "payment.CancelAutoPay";

/// A thing that stands between a party and its closing (PMT-049).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PaymentObligation {
    /// The purchase.
    pub purchase_id: String,
    /// `payment_open` or `token_missing`.
    pub kind: String,
}

/// The kind and ID under which a source is stored.
pub(crate) fn source_parts(source: &PaymentSource) -> (&'static str, String) {
    match source {
        PaymentSource::WalletId(id) => ("wallet", id.to_string()),
        PaymentSource::AccountId(id) => ("account", id.as_str().to_owned()),
    }
}

/// The ID of the approval of exactly a mandate (PMT-042).
fn approval<O: Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    let needed = || Fault::Own(PaymentError::AutopayApprovalNeeded);
    admitted
        .demand(&[Approval::Approve])
        .map_err(|_| needed())?;
    let approved = admitted.evidence().approval();
    let approved = approved.filter(|a| a.act().as_str() == "mandate");
    Ok(approved.ok_or_else(needed)?.id().to_string())
}

/// Whose entries the caller may manage: the own ones of a customer, any of staff.
fn owner<O: Declared>(admitted: &Admitted<O>) -> Result<Option<String>, Fault> {
    match admitted.principal().caller() {
        Caller::Staff => Ok(None),
        _ => customer(admitted).map(Some),
    }
}

/// Whether the mandate is the one that was asked for.
fn own_mandate(mandated: &Mandated, party: &str, terms: &AutoTerms) -> Result<(), Fault> {
    let same = MandateId::parse(&mandated.mandate_id).is_ok()
        && mandated.party_id == party
        && mandated.owner == "payments"
        && mandated.terms == *terms
        && terms.replaces.as_deref() != Some(mandated.mandate_id.as_str());
    same.then_some(()).ok_or(Fault::Damaged("mandate"))
}

/// The set-up that stands for a saved biller.
struct Standing {
    id: RowId,
    mandate: String,
    approval: String,
    source: (String, String),
    limit: i64,
}

/// What a new set-up asks for.
struct Asked<'a> {
    party: &'a str,
    saved: String,
    approval: String,
    source: (&'static str, String),
    limit: Money,
}

type ViewRow = <AutoViews as kit_db::Query>::Row;

fn view(row: ViewRow) -> Result<(String, PaymentAutoPay), Fault> {
    let (saved, state, limit, currency, next, date, last) = row;
    let damaged = || Fault::Damaged("automatic payment");
    let last_result = last
        .map(|word| PaymentRunState::of(&word).ok_or_else(damaged))
        .transpose()?;
    let next_run_id = next
        .map(|id| UuidText::parse(&id).map_err(|_| damaged()))
        .transpose()?;
    let next_run_date = date
        .map(|day| kit_ids::CalendarDate::parse(&day).map_err(|_| damaged()))
        .transpose()?;
    let auto = PaymentAutoPay {
        state: PaymentAutoPayState::of(&state).ok_or_else(damaged)?,
        amount_limit: crate::check::stored(&currency, limit)?,
        next_run_date,
        next_run_id,
        last_result,
    };
    Ok((saved, auto))
}

/// Whether the change of this very approval is stored already: only the answer was lost. An
/// approval that served another change is refused.
async fn stored_before(
    ctx: &mut Context,
    asked: &Asked<'_>,
    held: Option<&Standing>,
) -> Result<bool, Fault> {
    let needed = || Fault::Own(PaymentError::AutopayApprovalNeeded);
    if let Some(held) = held.filter(|h| h.approval == asked.approval) {
        let same = held.limit == asked.limit.minor_units()
            && held.source.0 == asked.source.0
            && held.source.1 == asked.source.1;
        return same.then_some(true).ok_or_else(needed);
    }
    let approval = asked.approval.as_str();
    let used = ctx
        .read_boxed(|rx| Box::pin(rx.optional::<ApprovalUsed>((approval,))))
        .await?;
    match used {
        Some((false,)) => Ok(false),
        _ => Err(needed()),
    }
}

impl<O: Outside> PaymentModule<O> {
    /// The set-ups of a party, by saved biller.
    pub(crate) async fn auto_views(
        &self,
        ctx: &mut Context,
        party: &str,
        saved: Option<&str>,
    ) -> Result<BTreeMap<String, PaymentAutoPay>, Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<AutoViews>((party, saved)).await?) })
            })
            .await?;
        rows.into_iter().map(view).collect()
    }

    async fn auto_view(
        &self,
        ctx: &mut Context,
        party: &str,
        saved: &str,
    ) -> Result<PaymentAutoPay, Fault> {
        let mut views = self.auto_views(ctx, party, Some(saved)).await?;
        views.remove(saved).ok_or_else(not_found)
    }

    pub(crate) async fn set_up_auto(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetAutoPay>,
        request: SetAutoPayRequest,
    ) -> Result<SetAutoPayResponse, Fault> {
        let party = customer(admitted)?;
        let approval = approval(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, SET).await? {
            return answer(&first);
        }
        let asked = Asked {
            party: &party,
            saved: request.saved_id.to_string(),
            approval,
            source: source_parts(&request.source),
            limit: request.amount_limit,
        };
        self.store_auto(ctx, admitted, &once, &asked, &request.source)
            .await?;
        let auto_pay = self.auto_view(ctx, &party, &asked.saved).await?;
        let response = SetAutoPayResponse { auto_pay };
        self.keep_answer(ctx, &once, SET, &response).await?;
        Ok(response)
    }

    /// The saved entry and the set-up that stands, after every check of the terms.
    async fn checked_auto(
        &self,
        ctx: &mut Context,
        asked: &Asked<'_>,
        source: &PaymentSource,
    ) -> Result<(String, String, kit_db::Digest, Option<Standing>), Fault> {
        let (saved, party) = (asked.saved.as_str(), asked.party);
        let (entry, held) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let entry = rx.optional::<AutoSaved>((saved, party)).await?;
                    Ok::<_, Fault>((entry, rx.optional::<AutoHeld>((saved, party)).await?))
                })
            })
            .await?;
        let (biller, reference, hash) = entry.ok_or_else(not_found)?;
        let id: BillerId = biller.parse().map_err(|_| Fault::Damaged("biller"))?;
        let found = self.biller_of(ctx, id).await?;
        payable(&found)?;
        if !found.shown.reads_bill {
            return Err(PaymentError::AutopayNotPossible.into());
        }
        let (limit, currency) = (asked.limit, asked.limit.currency());
        let units = limit.minor_units();
        if currency.code() != found.currency
            || units <= 0
            || found.minimum.is_some_and(|m| units < m)
        {
            return Err(PaymentError::AmountNotAllowed {
                minimum: found.minimum.map(|m| Money::new(currency, m)),
                maximum: found.maximum.map(|m| Money::new(currency, m)),
            }
            .into());
        }
        if self.own_source(party, source).await? != currency {
            return Err(invalid("source"));
        }
        if !self.outside.active(party).await? {
            return Err(PaymentError::AutopayNotPossible.into());
        }
        let held = held.map(|(id, mandate, approval, kind, source, limit)| Standing {
            id,
            mandate,
            approval,
            source: (kind, source),
            limit,
        });
        Ok((biller, reference, hash, held))
    }

    async fn store_auto(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetAutoPay>,
        once: &Once,
        asked: &Asked<'_>,
        source: &PaymentSource,
    ) -> Result<(), Fault> {
        let (biller, reference, hash, held) = self.checked_auto(ctx, asked, source).await?;
        if stored_before(ctx, asked, held.as_ref()).await? {
            return Ok(());
        }
        let terms = AutoTerms {
            source: source.clone(),
            biller_id: biller.clone(),
            reference_ref: reference.clone(),
            most: asked.limit,
            replaces: held.as_ref().map(|h| h.mandate.clone()),
        };
        let mandated = self.outside.put_mandate(admitted, &terms).await?;
        own_mandate(&mandated, asked.party, &terms)?;
        let id = row(uuid(once.derive(&self.keys, "auto"))?.as_str())?;
        let (mandate, held) = (mandated.mandate_id.as_str(), held.map(|h| h.id));
        let approval = asked.approval.as_str();
        let (biller, reference) = (biller.as_str(), reference.as_str());
        let stored = ctx
            .transaction_boxed(Cause::operation(SET), |tx| {
                Box::pin(async move {
                    let (kind, source) = (asked.source.0, asked.source.1.as_str());
                    let (limit, currency) = (asked.limit.minor_units(), asked.limit.currency());
                    let done = if let Some(held) = held {
                        let params = (held, kind, source, limit, mandate, approval);
                        tx.run::<ChangeAuto>(params).await?
                    } else {
                        let params = (
                            id,
                            asked.saved.as_str(),
                            asked.party,
                            biller,
                            reference,
                            hash,
                            kind,
                            source,
                            limit,
                            currency.code(),
                            mandate,
                            approval,
                        );
                        tx.run::<InsertAuto>(params).await?
                    };
                    Ok::<_, Fault>(done == 1)
                })
            })
            .await;
        if matches!(stored, Ok(true)) {
            return Ok(());
        }
        // The mandate has no set-up here: it is ended.
        ctx.transaction_boxed(Cause::operation(SET), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<EndMandateRow>((mandate,)).await?) })
        })
        .await?;
        stored.and(Err(Fault::Own(PaymentError::AutopayNotPossible)))
    }

    /// Tells movement of the mandates that have ended, at most `limit`; how many it took. To
    /// be called by a timer.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn end_mandates(
        &self,
        ctx: &mut Context,
        limit: u16,
    ) -> Result<usize, kit_contract::Refusal<PaymentError>> {
        Ok(self.tell_ended(ctx, limit).await?)
    }

    async fn tell_ended(&self, ctx: &mut Context, limit: u16) -> Result<usize, Fault> {
        let limit = i64::from(limit.clamp(1, 100));
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<EndedOpen>((limit,)).await?) })
            })
            .await?;
        let mut told = 0_usize;
        for (mandate,) in open {
            if self.outside.end_mandate(&mandate).await.is_err() {
                continue;
            }
            let mandate = mandate.as_str();
            ctx.transaction_boxed(Cause::operation("payment.EndMandates"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<EndedTold>((mandate,)).await?) })
            })
            .await?;
            told = told.saturating_add(1);
        }
        Ok(told)
    }

    /// Moves a set-up to `active` or `paused` (§3.4).
    async fn turn(
        &self,
        tx: &mut Tx<'_>,
        saved: &str,
        owner: Option<&str>,
        to: PaymentAutoPayState,
    ) -> Result<PaymentAutoPay, Fault> {
        let found = tx.all::<AutoForChange>((saved, owner)).await?;
        let (id, party, state, stopped, biller) = found.into_iter().next().ok_or_else(not_found)?;
        if state == PaymentAutoPayState::Cancelled.code() {
            return Err(not_found());
        }
        if to == PaymentAutoPayState::Active && state != to.code() {
            if stopped {
                return Err(PaymentError::AutopayNotPossible.into());
            }
            if biller == PaymentBillerState::Stopped.code() {
                return Err(PaymentError::BillerNotAvailable.into());
            }
        }
        tx.run::<AutoSetState>((id, to.code())).await?;
        let params = (party.as_str(), Some(saved));
        let rows = tx.all::<AutoViews>(params).await?;
        let row = rows.into_iter().next().ok_or_else(not_found)?;
        Ok(view(row)?.1)
    }

    pub(crate) async fn pause(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PauseAutoPay>,
        request: PauseAutoPayRequest,
    ) -> Result<PauseAutoPayResponse, Fault> {
        let owner = owner(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let saved = request.saved_id.to_string();
        let to = PaymentAutoPayState::Paused;
        let auto_pay = self.turn(tx, &saved, owner.as_deref(), to).await?;
        let response = PauseAutoPayResponse { auto_pay };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }

    pub(crate) async fn resume(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ResumeAutoPay>,
        request: ResumeAutoPayRequest,
    ) -> Result<ResumeAutoPayResponse, Fault> {
        let owner = owner(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let saved = request.saved_id.to_string();
        let to = PaymentAutoPayState::Active;
        let auto_pay = self.turn(tx, &saved, owner.as_deref(), to).await?;
        let response = ResumeAutoPayResponse { auto_pay };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }

    pub(crate) async fn cancel_auto(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelAutoPay>,
        request: CancelAutoPayRequest,
    ) -> Result<CancelAutoPayResponse, Fault> {
        let owner = owner(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, CANCEL).await? {
            return answer(&first);
        }
        let saved = request.saved_id.to_string();
        let (saved, owner) = (saved.as_str(), owner.as_deref());
        let party = ctx
            .transaction_boxed(Cause::operation(CANCEL), |tx| {
                Box::pin(async move {
                    let found = tx.all::<AutoForChange>((saved, owner)).await?;
                    let (id, party, ..) = found.into_iter().next().ok_or_else(not_found)?;
                    let to = PaymentAutoPayState::Cancelled.code();
                    tx.run::<AutoSetState>((id, to)).await?;
                    Ok::<_, Fault>(party)
                })
            })
            .await?;
        // It is ended here; the timer tells movement again if it does not answer now.
        self.tell_ended(ctx, 100).await?;
        let auto_pay = self.auto_view(ctx, &party, saved).await?;
        let response = CancelAutoPayResponse { auto_pay };
        self.keep_answer(ctx, &once, CANCEL, &response).await?;
        Ok(response)
    }

    pub(crate) async fn skip_run(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SkipAutoPay>,
        request: SkipAutoPayRequest,
    ) -> Result<SkipAutoPayResponse, Fault> {
        let owner = owner(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let id = row(request.run_id.as_str())?;
        let found = tx.all::<RunForSkip>((id, owner.as_deref())).await?;
        let (word,) = found.into_iter().next().ok_or_else(not_found)?;
        let state = match PaymentRunState::of(&word).ok_or(Fault::Damaged("run"))? {
            PaymentRunState::Noticed => {
                tx.run::<SkipRun>((id, Some("skipped"))).await?;
                PaymentRunState::Skipped
            }
            PaymentRunState::Submitted | PaymentRunState::Paid => {
                return Err(PaymentError::RunAlreadySent.into());
            }
            ended => ended,
        };
        let response = SkipAutoPayResponse {
            run_id: request.run_id,
            state,
        };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }

    /// What stands between the party and its closing: payments that are not final and
    /// prepaid purchases whose token is missing (PMT-049).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn obligations(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<PaymentObligation>, kit_contract::Refusal<PaymentError>> {
        let party = party.to_string();
        let party = party.as_str();
        let most = i64::from(self.rules().saved_list_max);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Obligations>((party, most)).await?) })
            })
            .await?;
        Ok(rows
            .into_iter()
            .map(|(purchase_id, kind)| PaymentObligation { purchase_id, kind })
            .collect())
    }

    /// The closing of a party: ends reminders and automatic payments and removes the saved
    /// billers (PMT-049).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn close_party(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), kit_contract::Refusal<PaymentError>> {
        let party = party.to_string();
        let party = party.as_str();
        ctx.transaction_boxed(Cause::operation("payment.Close"), |tx| {
            Box::pin(async move {
                tx.run::<StopParty>((party, true)).await?;
                tx.run::<RemoveAllSaved>((party,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.tell_ended(ctx, 100).await?;
        Ok(())
    }
}

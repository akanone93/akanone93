// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other side, the decision and the appeal of a dispute (SUP-066, 067, 070, 092).

use kit_contract::{Admitted, Approval};
use kit_db::{At, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{Instant, StaffId};
use kit_money::Money;

use crate::complaint::changed;
use crate::convo::seconds;
use crate::dispute::viewer_of;
use crate::dispute_row::{DisputeRow, Viewer, dispute_row};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    Appeal, AskMoney, Decide, DecidedBefore, MoneyOf, OtherAnswered, QueueDispute, TakeAppeal,
};
use crate::seal::note_text;
use crate::secrets::masked;
use crate::tricked::TRICKED;
use crate::{
    Act, AnswerDisputeRequest, AnswerDisputeResponse, AppealDisputeRequest, AppealDisputeResponse,
    DecideDisputeRequest, DecideDisputeResponse, Ports, Settings, SupportDisputeDecided,
    SupportError, SupportEvent, SupportModule, SupportResult, op,
};

/// What a decision fixes beside the request.
struct Ruling<'a> {
    staff: StaffId,
    second: Option<StaffId>,
    limit: Option<i64>,
    window: i64,
    due: Instant,
    /// What the module adds to the words of staff.
    words: String,
    request: &'a DecideDisputeRequest,
}

/// The results of each kind that staff can decide (§15).
fn decidable(kind: &str) -> &'static [SupportResult] {
    use SupportResult::{Adjustment, Chargeback, Refund, Refused, Return, Reversal};
    match kind {
        "not_me" => &[Reversal, Return, Chargeback, Adjustment, Refused],
        "tricked" => &[Return, Adjustment, Refused],
        "wrong_amount" => &[Reversal, Refund, Adjustment, Refused],
        "twice" => &[Reversal, Refund, Chargeback, Refused],
        "not_received" => &[Return, Reversal, Adjustment, Refused],
        "not_delivered" => &[Reversal, Refund, Refused],
        "failed_but_charged" | "no_cash_from_agent" | "cash_wrong_at_agent" => {
            &[Reversal, Adjustment, Refused]
        }
        "wrong_receiver" => &[Return, Reversal, Refused],
        "goods_or_service" | "refund_missing" => &[Refund, Chargeback, Refused],
        "atm_no_cash" => &[Chargeback, Reversal, Adjustment, Refused],
        _ => &[],
    }
}

/// Whether the result and its amount can stand for this dispute.
fn fits(row: &DisputeRow, request: &DecideDisputeRequest) -> Result<i64, Fault> {
    let kind = row.word("kind")?;
    let accepted = row.flag("other_accepts") == Some(true);
    if !decidable(kind).contains(&request.result)
        || (kind == "wrong_receiver" && request.result == SupportResult::Reversal && !accepted)
    {
        return Err(Fault::invalid("result"));
    }
    let disputed = row.number_at("amount")?;
    let back = request.amount.minor_units();
    let refused = request.result == SupportResult::Refused;
    let inside = if refused {
        back == 0
    } else {
        back > 0 && back <= disputed
    };
    if request.amount.currency().code() != row.word("currency")? || !inside {
        return Err(Fault::invalid("amount"));
    }
    if kind == "not_me" {
        let after = row.flag("after_report") == Some(true);
        if refused && after {
            return Err(Fault::invalid("result"));
        }
        // The customer bears no more than the cap; a cap that is not known is none.
        let borne = disputed.saturating_sub(back);
        if !refused && borne > row.int("borne_max").unwrap_or(0) {
            return Err(Fault::invalid("amount"));
        }
    }
    Ok(disputed)
}

/// How the part of the customer was worked out, in the words of the decision.
fn working(row: &DisputeRow, back: Money) -> Result<String, Fault> {
    let loss = row.number_at("amount")?;
    let cap = row
        .int("borne_max")
        .map_or_else(|| "unknown".to_owned(), |c| c.to_string());
    let after = row.flag("after_report") == Some(true);
    Ok(format!(
        "\n\nliability ({}, minor units): loss {loss}; paid after the report: {after}; most \
         borne by the customer: {cap}; borne: {}; paid: {}",
        row.word("currency")?,
        loss.saturating_sub(back.minor_units()),
        back.minor_units()
    ))
}

impl<P: Ports> SupportModule<P> {
    pub(crate) async fn answer_dispute_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AnswerDispute>,
        request: AnswerDisputeRequest,
    ) -> Result<AnswerDisputeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let id = dispute_row(request.dispute_id);
        let row = self.locked_dispute(tx, id).await?;
        if viewer_of(&row, principal)? != Viewer::Other {
            return Err(Fault::not_found());
        }
        let params = (id, request.accept, &*principal.name());
        if tx.run::<OtherAnswered>(params).await? == 0 {
            return Err(changed());
        }
        let text = masked(note_text(&request.statement), None);
        self.statement_of_dispute(tx, id, "other", "reply", &text)
            .await?;
        tx.run::<QueueDispute>((id, "queue", "other_side_answered", "normal"))
            .await?;
        let dispute = self.dispute_view(tx, id, Viewer::Other).await?;
        let answer = AnswerDisputeResponse { dispute };
        once.keep_about(&self.keys, tx, id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn appeal_dispute_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AppealDispute>,
        request: AppealDisputeRequest,
    ) -> Result<AppealDisputeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let id = dispute_row(request.dispute_id);
        let row = self.locked_dispute(tx, id).await?;
        let viewer = viewer_of(&row, principal)?;
        let side = if viewer == Viewer::Own {
            "customer"
        } else {
            "other"
        };
        if tx.run::<Appeal>((id, &*principal.name(), side)).await? == 0 {
            return Err(SupportError::AppealNotPossible.into());
        }
        // Somebody else takes it: who decided is refused at the decision.
        tx.run::<TakeAppeal>((id,)).await?;
        let text = masked(note_text(&request.reason), None);
        self.statement_of_dispute(tx, id, side, "appeal", &text)
            .await?;
        tx.run::<QueueDispute>((id, "queue", "appealed", "high"))
            .await?;
        let dispute = self.dispute_view(tx, id, viewer).await?;
        let answer = AppealDisputeResponse { dispute };
        once.keep_about(&self.keys, tx, id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn decide_dispute_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideDispute>,
        request: DecideDisputeRequest,
    ) -> Result<DecideDisputeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let id = dispute_row(request.dispute_id);
        let row = self.locked_dispute(tx, id).await?;
        let ruling = self.ruling(tx, admitted, &settings, &row, &request).await?;
        self.record_decision(tx, &row, &ruling).await?;
        let dispute = self.dispute_view(tx, id, Viewer::Own).await?;
        let answer = DecideDisputeResponse { dispute };
        once.keep_about(&self.keys, tx, id, &answer).await?;
        Ok(answer)
    }

    /// Everything that must hold before a decision is taken.
    async fn ruling<'a>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideDispute>,
        settings: &Settings,
        row: &DisputeRow,
        request: &'a DecideDisputeRequest,
    ) -> Result<Ruling<'a>, Fault> {
        let staff = admitted
            .principal()
            .staff_id()
            .ok_or_else(Fault::not_found)?;
        let disputed = row.number_at("amount")?;
        let limit = settings
            .disputes
            .four_eyes_amount
            .filter(|m| Some(m.currency().code()) == row.text("currency"))
            .map(Money::minor_units);
        // The disputed amount counts, so that no large claim is refused by one person.
        let kind = row.word("kind")?;
        let twice = kind == "not_me"
            || crate::tricked::refused(request.result, kind)
            || limit.is_none_or(|l| disputed > l);
        let second = if twice {
            admitted
                .demand(&[Approval::FourEyes, Approval::Reason])
                .map_err(Fault::General)?;
            let signed = admitted.evidence().signed();
            let second = signed.and_then(kit_contract::Signed::second);
            Some(second.ok_or(Fault::General(GeneralError::ApprovalRequired))?)
        } else {
            None
        };
        for person in [Some(staff), second].into_iter().flatten() {
            for party in [Some(row.party()?), row.other_party()?]
                .into_iter()
                .flatten()
            {
                self.not_conflicted(person, RowId::new(party.to_bytes()))
                    .await?;
            }
        }
        if row.state()? != "deciding" {
            return Err(changed());
        }
        let (one, two) = (staff.to_string(), second.map(|s| s.to_string()));
        let asked = (row.row()?, &*one, two.as_deref().unwrap_or(&one));
        let before = tx.optional::<DecidedBefore>(asked).await?;
        if before.is_none_or(|b| b.0) {
            return Err(SupportError::HandlerExcluded.into());
        }
        fits(row, request)?;
        if request.reason_code.as_str().is_empty() {
            return Err(Fault::invalid("reasonCode"));
        }
        self.staff_text(note_text(&request.text)).await?;
        let calendar = settings.calendar.as_ref().ok_or_else(Fault::unanswered)?;
        let days = settings.disputes.execution_days.max(1);
        let now = self.clock.now();
        let mut due = crate::dates::due(calendar, now, days, true).ok_or_else(Fault::unanswered)?;
        let mut words = String::new();
        if kind == TRICKED {
            let law = self.deception(tx, row.row()?).await?;
            let paid = self.paid_so_far(tx, row.row()?).await?;
            law.allows(request, paid)?;
            due = law.due(now).map_or(due, |sooner| sooner.min(due));
            words = self.tricked_words(tx, settings, row, request).await?;
        } else if kind == "not_me" {
            words = working(row, request.amount)?;
        }
        Ok(Ruling {
            words,
            staff,
            second,
            limit,
            window: seconds(settings.disputes.appeal_window),
            due,
            request,
        })
    }

    /// What was paid as the result so far. While an owner of money has not answered, no
    /// second route is started.
    async fn paid_so_far(&self, tx: &mut Tx<'_>, id: RowId) -> Result<i64, Fault> {
        let mut paid = 0_i64;
        for (act, state, amount, _, _) in &tx.all::<MoneyOf>((id,)).await? {
            let sign = match Act::of(act) {
                Some(a) if a <= Act::Adjustment => 1,
                Some(Act::TakeBackResult) => -1,
                _ => continue,
            };
            if state == "asked" {
                return Err(changed());
            }
            if state == "done" {
                paid = paid.saturating_add(amount.saturating_mul(sign));
            }
        }
        Ok(paid)
    }

    async fn record_decision(
        &self,
        tx: &mut Tx<'_>,
        row: &DisputeRow,
        ruling: &Ruling<'_>,
    ) -> Result<(), Fault> {
        let (id, request) = (row.row()?, ruling.request);
        let paid = self.paid_so_far(tx, id).await?;
        let back = request.amount.minor_units();
        // Only a decision after an appeal grants less than was paid.
        let appealed = row.number_at("round")? > 0;
        if back < paid && !appealed {
            return Err(Fault::invalid("amount"));
        }
        let (one, two) = (
            ruling.staff.to_string(),
            ruling.second.map(|s| s.to_string()),
        );
        let params = (
            id,
            request.result.code(),
            back,
            request.reason_code.as_str(),
            &*one,
            two.as_deref(),
            ruling.limit,
            ruling.window,
            At(ruling.due),
        );
        if tx.run::<Decide>(params).await? == 0 {
            return Err(changed());
        }
        if back != paid {
            let round = i32::try_from(row.number_at("round")?.saturating_add(1))
                .map_err(|_| Fault::Damaged("round"))?;
            // More is paid by the owner of the result; less is taken back by a second movement.
            let (act, owed) = if back > paid {
                (request.result.code(), back.saturating_sub(paid))
            } else {
                (Act::TakeBackResult.code(), paid.saturating_sub(back))
            };
            tx.run::<AskMoney>((id, act, round, owed, None)).await?;
        }
        let text = format!("{}{}", note_text(&request.text), ruling.words);
        self.statement_of_dispute(tx, id, "institution", "decision", &text)
            .await?;
        tx.run::<QueueDispute>((id, "withdraw", "decided", "normal"))
            .await?;
        let event = SupportEvent::DisputeDecided(SupportDisputeDecided {
            dispute_id: row.id()?,
            party_id: row.party()?,
            movement_id: Some(row.movement()?),
            result: request.result,
            amount: request.amount,
            reason_code: request.reason_code.clone(),
        });
        kit_events::write(tx, row.id()?, &event).await?;
        Ok(())
    }
}

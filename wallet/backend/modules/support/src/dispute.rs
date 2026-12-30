// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening, reading and withdrawing disputes (SUP-060 to 064).

use core::fmt::Write as _;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Code, Module, PersonalNote, Principal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{DisputeId, Instant, MovementId, MovementReference, PartyId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::complaint::mine;
use crate::convo::{note, uuid};
use crate::dispute_row::{DisputeRow, Viewer, dispute_row};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    AddDisputeStatement, DisputeOf, DisputeStatements, InDeception, LockDispute, OpenDisputeRow,
    QueueDispute, WithdrawDisputeRow,
};
use crate::secrets::masked;
use crate::tricked::{TRICKED, joined, rule_of_tricked};
use crate::{
    DisputeSettings, DisputedMovement, GetDisputeRequest, GetDisputeResponse, KindRule,
    OpenDisputeRequest, OpenDisputeResponse, Ports, Settings, SupportDisputeAnswer,
    SupportDisputeOpened, SupportError, SupportEvent, SupportModule, SupportStatement,
    WithdrawDisputeRequest, WithdrawDisputeResponse, op,
};

/// The most answers that a request holds.
const MAX_ANSWERS: usize = 20;
const DAY_MS: i64 = 86_400_000;

/// The dates that a dispute gets when it is opened, none of which moves later.
struct Dates {
    due: Instant,
    credit: Option<(Instant, Instant, i64)>,
    provisional: Option<(Instant, i64)>,
}

/// Who opens what.
pub(crate) struct Opening<'a> {
    pub(crate) owner: &'a str,
    pub(crate) party: PartyId,
    pub(crate) by: &'a str,
    pub(crate) source: &'static str,
    pub(crate) movement_id: MovementId,
    pub(crate) movement: &'a DisputedMovement,
    pub(crate) rule: &'a KindRule,
    pub(crate) answers: &'a [SupportDisputeAnswer],
    pub(crate) note: Option<&'a str>,
    pub(crate) card: Option<&'a str>,
}

impl<P: Ports> SupportModule<P> {
    pub(crate) async fn dispute_of(&self, tx: &mut Tx<'_>, id: RowId) -> Result<DisputeRow, Fault> {
        let found = tx.optional::<DisputeOf>((id,)).await?;
        DisputeRow::read(&found.ok_or_else(Fault::not_found)?.0)
    }

    /// Locks the dispute and reads it.
    pub(crate) async fn locked_dispute(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
    ) -> Result<DisputeRow, Fault> {
        tx.lock::<LockDispute>(&[id]).await?;
        self.dispute_of(tx, id).await
    }

    pub(crate) async fn statement_of_dispute(
        &self,
        tx: &mut Tx<'_>,
        dispute: RowId,
        side: &'static str,
        kind: &'static str,
        text: &str,
    ) -> Result<(), Fault> {
        let id = self.new_row();
        let body = self.keys.seal(id, text.as_bytes())?;
        let at = kit_db::At(self.clock.now());
        tx.run::<AddDisputeStatement>((id, dispute, side, kind, &*body, at))
            .await?;
        Ok(())
    }

    /// The statements that `viewer` may read: the other side reads only its own.
    pub(crate) async fn dispute_view(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        viewer: Viewer,
    ) -> Result<crate::SupportDispute, Fault> {
        let row = self.dispute_of(tx, id).await?;
        let mut statements = Vec::new();
        for (statement, side, body, at) in tx.all::<DisputeStatements>((id,)).await? {
            if viewer == Viewer::Other && side != "other" {
                continue;
            }
            statements.push(SupportStatement {
                side: Code::parse(&side).map_err(|_| Fault::Damaged("side"))?,
                text: note(&self.keys.open_text(statement, &body)?)?,
                created_at: at.0,
            });
        }
        row.view(viewer, statements)
    }

    pub(crate) async fn open_dispute_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::OpenDispute>,
        request: OpenDisputeRequest,
    ) -> Result<OpenDisputeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        if request.answers.len() > MAX_ANSWERS {
            return Err(Fault::invalid("answers"));
        }
        let settings = self.settings().await?;
        let principal: &Principal = admitted.principal();
        let (owner, party) = opened_for(principal, request.party_id)?;
        let found = self
            .ports
            .disputed_movement(&owner, request.movement_id)
            .await;
        let movement = found
            .ok_or_else(Fault::unanswered)?
            .ok_or_else(Fault::not_found)?;
        if movement.pending {
            return Err(SupportError::OutcomeStillUnknown.into());
        }
        // `not_delivered` is opened by the system (§15).
        if !movement.kinds.contains(&request.kind) || request.kind.as_str() == "not_delivered" {
            return Err(SupportError::KindNotApplicable.into());
        }
        if request.kind.as_str() == TRICKED {
            return self
                .open_tricked(tx, &once, &settings, admitted, &request, movement)
                .await;
        }
        if !request.related_movement_ids.is_empty() {
            return Err(Fault::invalid("relatedMovementIds"));
        }
        let rule = rule_of(&settings.disputes, request.kind.as_str())?;
        let age = self
            .clock
            .now()
            .unix_millis()
            .saturating_sub(movement.created_at.unix_millis());
        if age > i64::from(rule.window_days).saturating_mul(DAY_MS) {
            return Err(SupportError::DisputeTooLate.into());
        }
        let note = request.note.as_ref().map(PersonalNote::text);
        let opening = Opening {
            owner: &owner,
            party,
            by: &principal.name(),
            source: "customer",
            movement_id: request.movement_id,
            movement: &movement,
            rule,
            answers: &request.answers,
            note: note.map(crate::seal::reveal),
            card: None,
        };
        let entered = self.enter_dispute(tx, &settings, &opening).await?;
        let id = entered.ok_or(SupportError::DisputeAlreadyOpen)?;
        let dispute = self.dispute_view(tx, dispute_row(id), Viewer::Own).await?;
        let answer = OpenDisputeResponse { dispute };
        once.keep_about(&self.keys, tx, dispute_row(id), &answer)
            .await?;
        Ok(answer)
    }

    /// A payment made because of a deception, with all others of the same one (SUP-093).
    async fn open_tricked(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        settings: &Settings,
        admitted: &Admitted<op::OpenDispute>,
        request: &OpenDisputeRequest,
        movement: DisputedMovement,
    ) -> Result<OpenDisputeResponse, Fault> {
        let principal: &Principal = admitted.principal();
        let (owner, party) = opened_for(principal, request.party_id)?;
        let first = (request.movement_id, movement);
        let payments = self
            .payments_of(&owner, first, &request.related_movement_ids)
            .await?;
        let whole = joined(&payments)?;
        let rule = rule_of_tricked(&settings.disputes)?;
        let note = request.note.as_ref().map(PersonalNote::text);
        let opening = Opening {
            owner: &owner,
            party,
            by: &principal.name(),
            source: "customer",
            movement_id: request.movement_id,
            movement: &whole,
            rule: &rule,
            answers: &request.answers,
            note: note.map(crate::seal::reveal),
            card: None,
        };
        let entered = self.enter_dispute(tx, settings, &opening).await?;
        let id = entered.ok_or(SupportError::DisputeAlreadyOpen)?;
        self.join_deception(tx, id, &settings.disputes, &payments)
            .await?;
        // The person may have reported it on the phone or at a branch.
        tx.run::<QueueDispute>((dispute_row(id), "tell", "number_and_date", "high"))
            .await?;
        let dispute = self.dispute_view(tx, dispute_row(id), Viewer::Own).await?;
        let answer = OpenDisputeResponse { dispute };
        once.keep_about(&self.keys, tx, dispute_row(id), &answer)
            .await?;
        Ok(answer)
    }

    fn dates(&self, settings: &Settings, opening: &Opening<'_>) -> Result<Dates, Fault> {
        let calendar = settings.calendar.as_ref().ok_or_else(Fault::unanswered)?;
        let now = self.clock.now();
        let rule = opening.rule;
        let in_days = |days: u32, business: bool| {
            crate::dates::due(calendar, now, days, business).ok_or_else(Fault::unanswered)
        };
        let due = in_days(rule.longest_days, rule.business_days)?;
        let disputes = &settings.disputes;
        let amount = opening.movement.amount;
        // `liability.creditDays`: a payment not authorised, or an error of the institution.
        let ruled = matches!(rule.kind.as_str(), "not_me" | "failed_but_charged")
            || disputes.institution_errors.contains(&rule.kind);
        let credit = match (disputes.credit_days, disputes.credit_max) {
            (Some(days), Some(max)) if ruled && same_currency(max, amount) => {
                let ask = match days.checked_sub(2) {
                    Some(before) if before > 0 => in_days(before, true)?,
                    _ => now,
                };
                Some((ask, in_days(days, true)?, max.minor_units()))
            }
            _ => None,
        };
        let provisional = match rule.provisional_max {
            Some(max) if same_currency(max, amount) && max.minor_units() > 0 => Some((
                in_days(disputes.provisional_days.max(1), true)?,
                max.minor_units(),
            )),
            _ => None,
        };
        Ok(Dates {
            due,
            credit,
            provisional,
        })
    }

    /// Stores the dispute with its protective steps and tells of it, all in one transaction;
    /// nothing where the movement or the event has one already.
    pub(crate) async fn enter_dispute(
        &self,
        tx: &mut Tx<'_>,
        settings: &Settings,
        opening: &Opening<'_>,
    ) -> Result<Option<DisputeId>, Fault> {
        let dates = self.dates(settings, opening)?;
        let movement = RowId::new(opening.movement_id.to_bytes());
        let known = tx.optional::<InDeception>((movement,)).await?;
        if known.ok_or(Fault::Damaged("answer"))?.0 {
            return Ok(None);
        }
        let id = DisputeId::new(&*self.clock, &*self.random);
        let number = MovementReference::new(&*self.random)
            .to_string()
            .replace('-', "");
        let movement = opening.movement;
        let row_id = uuid(dispute_row(id))?;
        let answers = self.sealed_answers(id, opening.answers)?;
        let (after_report, borne_max) = borne(
            &settings.disputes,
            &opening.rule.kind,
            movement,
            self.clock.now(),
        );
        let other = movement
            .other_party
            .filter(|_| opening.rule.other_side.is_some());
        let row = json!({
            "id": row_id.as_str(),
            "number": number,
            "owner": opening.owner,
            "party_id": uuid(RowId::new(opening.party.to_bytes()))?.as_str(),
            "opened_by": (opening.by.starts_with("pty_") && opening.by != opening.owner)
                .then_some(opening.by),
            "movement_id": uuid(RowId::new(opening.movement_id.to_bytes()))?.as_str(),
            "other_party_id": other
                .map(|p| uuid(RowId::new(p.to_bytes())))
                .transpose()?
                .map(|p| p.as_str().to_owned()),
            "source": opening.source,
            "card_dispute_ref": opening.card,
            "prepared_result": (opening.source == "system"
                && opening.rule.kind.as_str() == "failed_but_charged")
                .then_some("reversal"),
            "kind": opening.rule.kind.as_str(),
            "answers": answers,
            "amount": movement.amount.minor_units(),
            "currency": movement.amount.currency().code(),
            "movement_at": movement.created_at.to_string(),
            "window_days": opening.rule.window_days,
            "longest_days": opening.rule.longest_days,
            "business_days": opening.rule.business_days,
            "opened_at": self.clock.now().to_string(),
            "due_at": dates.due.to_string(),
            "other_time": opening.rule.other_side.map(|t| format!("{} seconds", t.as_secs())),
            "credit_ask_at": dates.credit.map(|c| c.0.to_string()),
            "credit_due_at": dates.credit.map(|c| c.1.to_string()),
            "credit_max": dates.credit.map(|c| c.2),
            "borne_max": borne_max,
            "after_report": after_report,
            "at_agent": movement.at_agent,
            "provisional_due_at": dates.provisional.map(|p| p.0.to_string()),
            "provisional_max": dates.provisional.map(|p| p.1),
            "step_by": opening.by,
        });
        let params = (&*row.to_string(), i64::from(settings.case_rate));
        let answer = tx.optional::<OpenDisputeRow>(params).await?;
        match answer.ok_or(Fault::Damaged("answer"))?.0.as_str() {
            "done" => {}
            "open" | "had" => return Ok(None),
            _ => return Err(Fault::Damaged("outcome")),
        }
        if let Some(text) = opening.note {
            let text = masked(text, None);
            self.statement_of_dispute(tx, dispute_row(id), "customer", "claim", &text)
                .await?;
        }
        if dates.provisional.is_some() {
            tx.run::<QueueDispute>((dispute_row(id), "queue", "provisional_credit", "high"))
                .await?;
        }
        self.protective_steps(tx, id, opening).await?;
        let event = SupportEvent::DisputeOpened(SupportDisputeOpened {
            dispute_id: id,
            party_id: opening.party,
            movement_id: opening.movement_id,
            kind: opening.rule.kind.clone(),
            amount: opening.movement.amount,
        });
        kit_events::write(tx, id, &event).await?;
        Ok(Some(id))
    }

    /// The answers to the questions, sealed for their dispute, as the text of a bytea.
    fn sealed_answers(
        &self,
        id: DisputeId,
        answers: &[SupportDisputeAnswer],
    ) -> Result<Option<String>, Fault> {
        if answers.is_empty() {
            return Ok(None);
        }
        let written: Vec<Value> = answers
            .iter()
            .map(|a| {
                json!({
                    "question": a.question.as_str(),
                    "choice": a.choice.as_ref().map(Code::as_str),
                    "amount": a.amount.map(money_json),
                })
            })
            .collect();
        let sealed = self
            .keys
            .seal(dispute_row(id), Value::from(written).to_string().as_bytes())?;
        let mut digits = String::new();
        for byte in &sealed {
            write!(digits, "{byte:02x}").map_err(|_| Fault::Damaged("answers"))?;
        }
        Ok(Some(format!("\\x{digits}")))
    }

    /// The steps of §15 that the module carries out; what is only offered is the app's.
    async fn protective_steps(
        &self,
        tx: &mut Tx<'_>,
        id: DisputeId,
        opening: &Opening<'_>,
    ) -> Result<(), Fault> {
        let kept = opening.answers.iter().any(|a| {
            a.question.as_str() == "card_kept"
                && a.choice.as_ref().is_some_and(|c| c.as_str() == "yes")
        });
        for step in steps_of(opening.rule.kind.as_str(), kept) {
            tx.run::<QueueDispute>((dispute_row(id), "protect", step, "high"))
                .await?;
        }
        Ok(())
    }

    pub(crate) async fn get_dispute_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetDispute>,
        request: GetDisputeRequest,
    ) -> Result<GetDisputeResponse, Fault> {
        let principal = admitted.principal();
        let id = dispute_row(request.dispute_id);
        self.boundaries.step_boundary(Boundary::new(
            "support.GetDispute",
            "get_dispute_now 1",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("support.GetDispute"), |tx| {
                Box::pin(async move { self.dispute_of(tx, id).await })
            })
            .await?;
        let viewer = if let Some(staff) = principal.staff_id() {
            for party in [Some(row.party()?), row.other_party()?]
                .into_iter()
                .flatten()
            {
                self.not_conflicted(staff, RowId::new(party.to_bytes()))
                    .await?;
            }
            Viewer::Own
        } else {
            viewer_of(&row, principal)?
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.GetDispute",
            "get_dispute_now 2",
            Moment::BeforeChange,
        ));
        let dispute = ctx
            .transaction_boxed(Cause::operation("support.GetDispute"), |tx| {
                Box::pin(async move { self.dispute_view(tx, id, viewer).await })
            })
            .await?;
        Ok(GetDisputeResponse { dispute })
    }

    pub(crate) async fn withdraw_dispute_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::WithdrawDispute>,
        request: WithdrawDisputeRequest,
    ) -> Result<WithdrawDisputeResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let id = dispute_row(request.dispute_id);
        let row = self.locked_dispute(tx, id).await?;
        if viewer_of(&row, principal)? != Viewer::Own {
            return Err(Fault::not_found());
        }
        // Only before a decision was ever made.
        let open = ["collecting", "waiting_other_side", "deciding"];
        if !open.contains(&row.state()?) || row.number_at("round")? != 0 {
            return Err(crate::complaint::changed());
        }
        tx.run::<WithdrawDisputeRow>((id, &*principal.name()))
            .await?;
        tx.run::<QueueDispute>((id, "withdraw", "withdrawn", "normal"))
            .await?;
        let dispute = self.dispute_view(tx, id, Viewer::Own).await?;
        let answer = WithdrawDisputeResponse { dispute };
        once.keep_about(&self.keys, tx, id, &answer).await?;
        Ok(answer)
    }
}

/// Whose dispute is opened: the own one of a caller, and for `trust`, which names nobody by
/// a session, the person it names (ADR W-0022). A name from anybody else is refused.
fn opened_for(principal: &Principal, named: Option<PartyId>) -> Result<(String, PartyId), Fault> {
    match (principal.calling_module(), named) {
        (Some(Module::Trust), Some(party)) => Ok((party.to_string(), party)),
        (None, None) => mine(principal),
        _ => Err(Fault::invalid("partyId")),
    }
}

/// Whether the person opened the dispute or is its other side; for anybody else it does not
/// exist.
pub(crate) fn viewer_of(row: &DisputeRow, principal: &Principal) -> Result<Viewer, Fault> {
    let (owner, party) = mine(principal)?;
    if row.word("owner")? == owner {
        Ok(Viewer::Own)
    } else if row.other_party()? == Some(party) {
        Ok(Viewer::Other)
    } else {
        Err(Fault::not_found())
    }
}

pub(crate) fn rule_of<'a>(
    disputes: &'a DisputeSettings,
    kind: &str,
) -> Result<&'a KindRule, Fault> {
    let mut rules = disputes.rules.iter();
    rules
        .find(|r| r.kind.as_str() == kind)
        .ok_or_else(Fault::unanswered)
}

fn same_currency(one: Money, other: Money) -> bool {
    one.currency() == other.currency()
}

fn money_json(money: Money) -> Value {
    json!({"currency": money.currency().code(), "minor": money.minor_units()})
}

/// Whether the payment came after the report, and the most the customer bears for the time
/// of the report (SUP-092). Nothing where it is not known: then the customer bears nothing.
fn borne(
    disputes: &DisputeSettings,
    kind: &Code,
    movement: &DisputedMovement,
    now: Instant,
) -> (bool, Option<i64>) {
    if kind.as_str() != "not_me" {
        return (false, None);
    }
    let reported = movement.reported_at.unwrap_or(now);
    let delay = reported
        .unix_millis()
        .saturating_sub(movement.created_at.unix_millis());
    if delay <= 0 {
        return (true, Some(0));
    }
    let delay = core::time::Duration::from_millis(u64::try_from(delay).unwrap_or(u64::MAX));
    let band = disputes
        .customer_max
        .iter()
        .filter(|(within, max)| delay <= *within && same_currency(*max, movement.amount))
        .min_by_key(|(within, _)| *within);
    (false, band.map(|b| b.1.minor_units()))
}

fn steps_of(kind: &str, card_kept: bool) -> &'static [&'static str] {
    match kind {
        "not_me" | "tricked" => &["report_to_trust"],
        "wrong_receiver" => &["ask_hold"],
        "no_cash_from_agent" | "cash_wrong_at_agent" => &["watch_outlet"],
        "not_delivered" => &["keep_asking"],
        "atm_no_cash" if card_kept => &["freeze_card"],
        _ => &[],
    }
}

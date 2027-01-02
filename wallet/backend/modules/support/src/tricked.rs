// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Customers who paid because of a deception (SUP-093 to SUP-099): all payments of one
//! deception are one case, decided within the bounds of the law that held at the report.

use kit_contract::Code;
use kit_db::{Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{DisputeId, Instant, MovementId};
use kit_money::Money;
use serde_json::{Value, json};

use crate::convo::uuid;
use crate::dispute_row::{DisputeRow, dispute_row};
use crate::dispute_sweep::work;
use crate::fault::Fault;
use crate::queries::{
    DeceivedPayments, DeceptionDues, DeceptionOf, DeceptionsLate, DisputeEvidence, DueDone,
    DueTold, DueTried, JoinDeception, NoteReturn, SetFailing, WarnDeceptions,
};
use crate::{
    Alert, DecideDisputeRequest, DisputeNotice, DisputeSettings, DisputedMovement, Evidence,
    KindRule, Ports, Settings, ShareClaim, SupportError, SupportModule, SupportResult, SweepFailed,
};

/// The kind of the dispute.
pub(crate) const TRICKED: &str = "tricked";
/// The oldest payment that a case may hold, in days; a place that sets a shorter time for the
/// refund does not end the case, only the claim to the refund.
const OLDEST_DAYS: u32 = 540;
/// `tricked.decideDays` of a place that sets none.
const DECIDE_DAYS: u32 = 10;
const DAY_MS: i64 = 86_400_000;

/// What shows that the institution failed the person (SUP-099). Each is a word of the evidence.
const FAILING: [&str; 5] = [
    "name_check_missing",
    "name_check_wrong",
    "warning_missing",
    "alert_open",
    "more_care",
];
/// What has to be known before it counts as not failing.
const FAULTLESS: [&str; 4] = ["name_check", "warnings", "alerts", "care"];

/// One payment of the deception.
pub(crate) struct Payment {
    pub(crate) movement: MovementId,
    pub(crate) found: DisputedMovement,
}

/// What the law gave at the report, and what a decision may grant now.
pub(crate) struct Deception {
    refund: bool,
    in_time: bool,
    refund_max: Option<i64>,
    excess_max: i64,
    reasons: Vec<String>,
    refund_hours: Option<i32>,
    failing: Option<bool>,
    returned: i64,
    least: i64,
    most: i64,
    set_against: bool,
}

/// The dates of a case. It is taken whatever the country pack says (SUP-093).
pub(crate) fn rule_of_tricked(disputes: &DisputeSettings) -> Result<KindRule, Fault> {
    let mut rules = disputes.rules.iter();
    let own = rules.find(|r| r.kind.as_str() == TRICKED);
    Ok(KindRule {
        kind: Code::parse(TRICKED).map_err(|_| Fault::Damaged("kind"))?,
        window_days: OLDEST_DAYS,
        longest_days: own.map_or(DECIDE_DAYS, |r| r.longest_days),
        business_days: own.is_none_or(|r| r.business_days),
        // Nobody asks the one who deceived, and no refund waits for an answer.
        other_side: None,
        provisional_max: None,
    })
}

/// One failing counts for all payments; not failing only where everything is known.
pub(crate) fn failing(found: &[Vec<Evidence>]) -> Option<bool> {
    let has = |one: &[Evidence], word: &str| one.iter().any(|e| e.kind.as_str() == word);
    if found.iter().any(|one| FAILING.iter().any(|w| has(one, w))) {
        return Some(true);
    }
    let known = |one: &Vec<Evidence>| FAULTLESS.iter().all(|w| has(one, w));
    (!found.is_empty() && found.iter().all(known)).then_some(false)
}

/// The sum of all payments, as the movement that the case is about.
pub(crate) fn joined(payments: &[Payment]) -> Result<DisputedMovement, Fault> {
    let first = payments.first().ok_or(Fault::invalid("movementId"))?;
    let mut whole = first.found.clone();
    whole.other_party = None;
    let mut loss = 0_i64;
    for payment in payments {
        if payment.found.amount.currency() != whole.amount.currency() {
            return Err(Fault::invalid("relatedMovementIds"));
        }
        let more = loss.checked_add(payment.found.amount.minor_units());
        loss = more.ok_or(Fault::invalid("relatedMovementIds"))?;
    }
    whole.amount = Money::new(whole.amount.currency(), loss);
    Ok(whole)
}

impl<P: Ports> SupportModule<P> {
    /// The further payments that the person names, each one of the own and of this kind.
    pub(crate) async fn payments_of(
        &self,
        owner: &str,
        first: (MovementId, DisputedMovement),
        others: &[MovementId],
    ) -> Result<Vec<Payment>, Fault> {
        let mut payments = vec![Payment {
            movement: first.0,
            found: first.1,
        }];
        for movement in others {
            if payments.iter().any(|p| p.movement == *movement) {
                return Err(Fault::invalid("relatedMovementIds"));
            }
            let found = self.ports.disputed_movement(owner, *movement).await;
            let found = found
                .ok_or_else(Fault::unanswered)?
                .ok_or_else(Fault::not_found)?;
            payments.push(Payment {
                movement: *movement,
                found,
            });
        }
        let now = self.clock.now().unix_millis();
        let oldest = i64::from(OLDEST_DAYS).saturating_mul(DAY_MS);
        for payment in &payments {
            let found = &payment.found;
            if found.pending {
                return Err(SupportError::OutcomeStillUnknown.into());
            }
            if !found.kinds.iter().any(|k| k.as_str() == TRICKED) {
                return Err(SupportError::KindNotApplicable.into());
            }
            if now.saturating_sub(found.created_at.unix_millis()) > oldest {
                return Err(SupportError::DisputeTooLate.into());
            }
        }
        Ok(payments)
    }

    /// Stores what the law says today with the payments of the case.
    pub(crate) async fn join_deception(
        &self,
        tx: &mut Tx<'_>,
        id: DisputeId,
        disputes: &DisputeSettings,
        payments: &[Payment],
    ) -> Result<(), Fault> {
        let law = &disputes.tricked;
        let last = payments.iter().map(|p| p.found.created_at.unix_millis());
        let last = last.max().ok_or(Fault::Damaged("payments"))?;
        let age = self.clock.now().unix_millis().saturating_sub(last);
        // The time runs from the last payment; without a time every report is in time.
        let in_time = law
            .report_days
            .is_none_or(|days| age <= i64::from(days).saturating_mul(DAY_MS));
        let currency = payments.first().map(|p| p.found.amount.currency());
        let own = |money: Option<Money>| {
            let foreign = money.is_some_and(|m| Some(m.currency()) != currency);
            (!foreign)
                .then(|| money.map(Money::minor_units))
                .ok_or_else(Fault::unanswered)
        };
        let reasons: Vec<&str> = law.refusal_reasons.iter().map(Code::as_str).collect();
        let said = json!({
            "refund": law.refund,
            "in_time": in_time,
            "refund_max": own(law.refund_max)?,
            "excess_max": own(law.excess_max)?.unwrap_or(0),
            "share": law.receiver_share.min(100),
            "reasons": reasons,
            "refund_hours": law.refund_hours,
        });
        let mut rows = Vec::new();
        for payment in payments {
            rows.push(json!({
                "movement_id": uuid(RowId::new(payment.movement.to_bytes()))?.as_str(),
                "amount": payment.found.amount.minor_units(),
                "movement_at": payment.found.created_at.to_string(),
                "outside": payment.found.outside,
            }));
        }
        let (said, rows) = (said.to_string(), Value::from(rows).to_string());
        let params = (dispute_row(id), &*said, &*rows);
        match tx.optional::<JoinDeception>(params).await? {
            Some((true,)) => Ok(()),
            Some((false,)) => Err(SupportError::DisputeAlreadyOpen.into()),
            None => Err(Fault::Damaged("answer")),
        }
    }

    pub(crate) async fn deception(&self, tx: &mut Tx<'_>, id: RowId) -> Result<Deception, Fault> {
        let row = tx.optional::<DeceptionOf>((id,)).await?;
        let row = row.ok_or(Fault::Damaged("deception"))?;
        Ok(Deception {
            refund: row.0,
            in_time: row.1,
            refund_max: row.2,
            excess_max: row.3,
            reasons: row.5,
            refund_hours: row.6,
            failing: row.7,
            returned: row.8,
            least: row.9,
            most: row.10,
            set_against: row.11,
        })
    }

    /// The evidence about every payment of the case; nothing while one part does not answer.
    pub(crate) async fn deceived_evidence(
        &self,
        ctx: &mut Context,
        row: &DisputeRow,
    ) -> Result<Option<Vec<Vec<Evidence>>>, Fault> {
        let id = row.row()?;
        let payments = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<DeceivedPayments>((id,)).await?) })
            })
            .await?;
        let mut all = Vec::new();
        for (movement,) in payments {
            let movement = MovementId::from_bytes(*movement.as_bytes());
            let movement = movement.map_err(|_| Fault::Damaged("movement"))?;
            match self.ports.evidence(&row.kind()?, movement).await {
                Some(found) => all.push(found),
                None => return Ok(None),
            }
        }
        // What another part says about care does not count: only `parties` holds the mark.
        for one in &mut all {
            one.retain(|e| e.kind.as_str() != "care");
        }
        match self.ports.needs_care(row.party()?).await {
            Some(needs) => {
                let word = if needs { "more_care" } else { "care" };
                let code = |text| Code::parse(text).map_err(|_| Fault::Damaged("evidence"));
                let own = Evidence {
                    kind: code(word)?,
                    source: code("parties")?,
                    at: self.clock.now(),
                    reference: "party.GetCare".to_owned(),
                };
                for one in &mut all {
                    one.push(own.clone());
                }
            }
            // Without an answer the case waits, but never beyond its time; then the missing
            // word counts against the institution.
            None if row.text("overdue_at").is_none() => return Ok(None),
            None => {}
        }
        Ok(Some(all))
    }

    pub(crate) async fn note_failing(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        failing: Option<bool>,
    ) -> Result<(), Fault> {
        tx.run::<SetFailing>((id, failing)).await?;
        Ok(())
    }

    /// Money that a recall brought back to the customer for one payment, under the reference of
    /// its movement. A repeat and a payment without a case change nothing (SUP-097).
    ///
    /// # Errors
    /// Of the database, also where more came back than was paid.
    pub async fn money_returned(
        &self,
        ctx: &mut Context,
        reference: MovementId,
        payment: MovementId,
        amount: Money,
    ) -> Result<(), SweepFailed> {
        let reference = reference.to_string();
        let row = RowId::new(payment.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "support.tricked",
            "money_returned 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            let reference = &*reference;
            Box::pin(async move {
                let code = amount.currency();
                let params = (reference, row, amount.minor_units(), code.code());
                tx.optional::<NoteReturn>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    /// Alerts staff at half and at 80% of each time, and hands over claims and returns.
    /// SUP-095: the watch hears of a passed period, and of one that the law does not name, for
    /// as long as it lasts: no such case counts as in time.
    async fn report_late_deceptions(&self, ctx: &mut Context) -> Result<(), Fault> {
        let settings = self.settings().await?;
        let mut rules = settings.disputes.rules.iter();
        let decides = rules.any(|rule| rule.kind.as_str() == TRICKED);
        let counts = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<DeceptionsLate>((decides,)).await?) },
                )
            })
            .await?;
        let (late, unnamed) = counts.ok_or(Fault::Damaged("count"))?;
        let count = |n: i64| usize::try_from(n).map_err(|_| Fault::Damaged("count"));
        let (late, unnamed) = (count(late)?, count(unnamed)?);
        for (count, alert) in [
            (late, Alert::DeceptionLate(late)),
            (unnamed, Alert::DeceptionPeriodMissing(unnamed)),
        ] {
            if count > 0 {
                self.boundaries.step_boundary(Boundary::new(
                    "support.tricked",
                    "report_late_deceptions 1",
                    Moment::BeforeSending,
                ));
                let _ = self.ports.alert(alert).await;
            }
        }
        Ok(())
    }

    pub(crate) async fn watch_deceptions(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.tricked",
            "watch_deceptions 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.run::<WarnDeceptions>(()).await?) })
        })
        .await?;
        self.report_late_deceptions(ctx).await?;
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<DeceptionDues>(()).await?) })
            })
            .await?;
        if rows.is_empty() {
            return Ok(());
        }
        let ids: Vec<i64> = rows.iter().map(|row| row.0).collect();
        self.boundaries.step_boundary(Boundary::new(
            "support.tricked",
            "watch_deceptions 2",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(work(), |tx| {
            let ids = &*ids;
            Box::pin(async move { Ok::<_, Fault>(tx.run::<DueTried>((ids,)).await?) })
        })
        .await?;
        for (due, kind, movement, revision, amount, told, document) in rows {
            let dispute = DisputeRow::read(&document)?;
            let movement = MovementId::from_bytes(*movement.as_bytes());
            let claim = ShareClaim {
                dispute: dispute.id()?,
                movement: movement.map_err(|_| Fault::Damaged("movement"))?,
                party: dispute.party()?,
                revision: u32::try_from(revision).map_err(|_| Fault::Damaged("revision"))?,
                amount: dispute.money(amount)?,
            };
            let taken = if kind == "claim" {
                self.boundaries.step_boundary(Boundary::new(
                    "support.tricked",
                    "watch_deceptions 3",
                    Moment::BeforeSending,
                ));
                self.ports.claim_share(claim).await
            } else {
                self.set_against(ctx, due, told, &dispute, claim).await?
            };
            if taken.is_some() {
                self.boundaries.step_boundary(Boundary::new(
                    "support.tricked",
                    "watch_deceptions 4",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(work(), |tx| {
                    Box::pin(async move { Ok::<_, Fault>(tx.run::<DueDone>((due,)).await?) })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// What came back above the loss goes to the institution, after the customer was told.
    async fn set_against(
        &self,
        ctx: &mut Context,
        due: i64,
        told: bool,
        dispute: &DisputeRow,
        claim: ShareClaim,
    ) -> Result<Option<()>, Fault> {
        if !told {
            let notice = DisputeNotice {
                dispute: claim.dispute,
                party: claim.party,
                code: Code::parse("return_set_against").map_err(|_| Fault::Damaged("code"))?,
                number: dispute.word("number")?.to_owned(),
                due_at: dispute.moment("due_ms")?,
                authority: None,
            };
            self.boundaries.step_boundary(Boundary::new(
                "support.tricked",
                "set_against 1",
                Moment::BeforeSending,
            ));
            if self.ports.tell_party(notice).await.is_none() {
                return Ok(None);
            }
            self.boundaries.step_boundary(Boundary::new(
                "support.tricked",
                "set_against 2",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(work(), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<DueTold>((due,)).await?) })
            })
            .await?;
        }
        self.boundaries.step_boundary(Boundary::new(
            "support.tricked",
            "set_against 3",
            Moment::BeforeSending,
        ));
        Ok(self.ports.set_against(claim).await)
    }

    /// The words that the module adds to a decision: how the amount was worked out, and for a
    /// refusal its reason, its proof and the way to the authority (SUP-094, SUP-096).
    pub(crate) async fn tricked_words(
        &self,
        tx: &mut Tx<'_>,
        settings: &Settings,
        row: &DisputeRow,
        request: &DecideDisputeRequest,
    ) -> Result<String, Fault> {
        let law = self.deception(tx, row.row()?).await?;
        let known = |n: Option<i64>| n.map_or_else(|| "none".to_owned(), |n| n.to_string());
        let paid = request.amount.minor_units();
        let mut text = format!(
            "\n\nrefund ({}, minor units): loss {}; came back: {}; refund by law: {}; most: {}; \
             excess at most: {}; excess: {}; paid: {paid}",
            row.word("currency")?,
            row.number_at("amount")?,
            law.returned,
            law.refund,
            known(law.refund_max),
            law.excess_max,
            law.most.saturating_sub(paid).max(0),
        );
        if request.result == SupportResult::Refused {
            let proof = tx.all::<DisputeEvidence>((row.row()?,)).await?;
            let proof: Vec<String> = proof.into_iter().map(|e| e.0).collect();
            if proof.is_empty() {
                return Err(SupportError::AnswerIncomplete.into());
            }
            let authority = settings.authority.as_ref().ok_or_else(Fault::unanswered)?;
            text = format!(
                "\n\nreason: {}; proof: {}; authority: {authority}",
                request.reason_code.as_str(),
                proof.join(", ")
            );
        }
        Ok(text)
    }
}

impl Deception {
    /// Whether the decision can stand.
    pub(crate) fn allows(&self, request: &DecideDisputeRequest, paid: i64) -> Result<(), Fault> {
        let reason = request.reason_code.as_str();
        let amount = request.amount.minor_units();
        if amount < paid && self.set_against {
            return Err(Fault::invalid("amount"));
        }
        if request.result != SupportResult::Refused {
            let inside = amount >= self.least && amount <= self.most;
            return inside.then_some(()).ok_or(Fault::invalid("amount"));
        }
        if reason == "gross_negligence" && self.failing != Some(false) {
            return Err(Fault::invalid("reasonCode"));
        }
        let named = self.reasons.iter().any(|r| r == reason);
        let late = reason != "late_report" || !self.in_time;
        if self.refund && self.least > 0 && !(named && late) {
            return Err(Fault::invalid("reasonCode"));
        }
        Ok(())
    }

    /// Until when the refund of the law is booked.
    pub(crate) fn due(&self, now: Instant) -> Option<Instant> {
        let hours = self.refund_hours.filter(|_| self.refund)?;
        let later = i64::from(hours).checked_mul(3_600_000)?;
        Instant::from_unix_millis(now.unix_millis().checked_add(later)?).ok()
    }
}

/// A refusal of a deceived person always needs two of the staff (SUP-094).
pub(crate) fn refused(result: SupportResult, kind: &str) -> bool {
    kind == TRICKED && result == SupportResult::Refused
}

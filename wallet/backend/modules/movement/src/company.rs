// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What several persons confirm for a company (MOV-056). Every one of them signs the same bytes,
//! which the engine writes itself; each person and each key counts once, and the directory says
//! whether they may confirm for this company at all. The need that a company rule sets is
//! decided only by `business`, which checks who decided (MOV-054); the engine still counts.

use kit_contract::{Admitted, Approval, Approved, EntityRef, Evidence, Module, Strength};
use kit_db::{Cause, Context, Digest, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MandateId, PartyId};

use crate::content::{Whom, canonical_for};
use crate::engine::{Fault, row};
use crate::mandate::{Held, Shape, held, rows};
use crate::persons::{First, MOST, Persons, Same, keep};
use crate::queries::{AgreeMandate, CompanyOf, Confirmed, DeclineMandate, PutCompany};
use crate::{
    DecideApprovalRequest, DecideApprovalResponse, Engine, MovementDecision, MovementError,
    MovementEvidence, MovementMandateState, MovementSecondPerson, PutMandateRequest, op,
};

/// The module that knows the rules of companies.
const RULES: &str = "business";

/// The need that comes with a mandate of a company: the rule and how many others it asks.
pub(crate) fn needed(second: Option<&MovementSecondPerson>) -> Result<Option<(&str, u32)>, Fault> {
    let Some(second) = second else {
        return Ok(None);
    };
    if second.set_by.as_str() != RULES || !(1..=MOST).contains(&second.approvers) {
        return Err(Fault::invalid("second_person"));
    }
    Ok(Some((second.rule.as_str(), second.approvers)))
}

/// The company for which a person acts.
pub(crate) fn company(whom: &EntityRef) -> Result<PartyId, Fault> {
    PartyId::parse(&whom.to_string()).map_err(|_| Fault::invalid("acting_for"))
}

/// The confirmation that the calling module hands on for this act.
pub(crate) fn handed_on<'a, O: kit_contract::Declared>(
    admitted: &'a Admitted<O>,
    needs: &[Approval],
) -> Result<(PartyId, &'a Approved), Fault> {
    admitted.demand(needs).map_err(Fault::General)?;
    match admitted.evidence() {
        Evidence::HandedOn(person, approved) => Ok((*person, approved)),
        _ => Err(MovementError::ApprovalInvalid.into()),
    }
}

/// For which company a mandate is asked for, and who has confirmed it.
pub(crate) struct Asked {
    pub(crate) company: PartyId,
    pub(crate) persons: Persons,
}

/// A mandate of a company as it waits for the others.
struct Waiting {
    held: Held,
    content: String,
    until_ms: i64,
    agreed: bool,
}

impl Engine {
    /// The company of a mandate and the persons who have confirmed it, checked; nothing for a
    /// mandate of a person, who needs nobody else.
    pub(crate) async fn company_asked(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutMandate>,
        request: &PutMandateRequest,
    ) -> Result<Option<Asked>, Fault> {
        let need = needed(request.second_person.as_ref())?;
        let Some(whom) = &request.acting_for else {
            if need.is_some() {
                return Err(MovementError::TypeNotAvailable.into());
            }
            if !request.further_evidence.is_empty() {
                return Err(Fault::invalid("further_evidence"));
            }
            return Ok(None);
        };
        let company = company(whom)?;
        let (party, approved) = handed_on(admitted, &[Approval::Approve])?;
        if company == request.party_id || need.is_none() && !request.further_evidence.is_empty() {
            return Err(Fault::invalid("acting_for"));
        }
        let sent = request.confirmation.content.as_str();
        let seen = crate::submit::bytes(approved.content().as_str());
        let seen = Digest::new(seen.ok_or(MovementError::ApprovalInvalid)?);
        let text = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<Confirmed>((sent, seen))))
            .await?;
        let text = text.and_then(|(text,)| text);
        let text = text.ok_or(MovementError::ApprovalInvalid)?;
        let same = Same {
            act: "mandate",
            content: &text,
            strength: Strength::Approve,
            operation: "movement.PutMandate",
        };
        let first = First {
            party,
            approved,
            key: request.confirmation.key.as_str(),
        };
        let persons = self
            .persons(ctx, &same, Some(first), &request.further_evidence)
            .await?;
        Ok(Some(Asked { company, persons }))
    }

    /// Keeps the first person of a new mandate and the need for others. Without a rule the
    /// directory must say that this person is enough, and the company has agreed with them.
    pub(crate) async fn keep_company(
        &self,
        tx: &mut Tx<'_>,
        (mandate, company): (MandateId, PartyId),
        persons: &Persons,
        need: Option<(&str, u32)>,
        until: Instant,
    ) -> Result<(), Fault> {
        self.may_all(tx, company, persons).await?;
        let first = persons.who.first().ok_or(Fault::Damaged("persons"))?;
        if need.is_none() {
            self.enough_persons(tx, company, persons).await?;
        }
        let id = row(mandate.to_bytes());
        let others = need.map_or(0, |(_, others)| others);
        let others = i32::try_from(others).map_err(|_| Fault::invalid("second_person"))?;
        let rule = need.map(|(rule, _)| rule);
        let first = first.to_string();
        let asked = (id, first.as_str(), rule, others, until.unix_millis());
        if tx.optional::<PutCompany>(asked).await? != Some((true,)) {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        keep(tx, (Some(id), None), persons).await?;
        if need.is_none() {
            let agreed = tx.optional::<AgreeMandate>((id, self.now())).await?;
            if !matches!(agreed, Some((word,)) if word == "agreed") {
                return Err(MovementError::ApprovalInvalid.into());
            }
        }
        Ok(())
    }

    /// The decision about a mandate of a company, only from `business`. A repeat after a stop
    /// goes on where it was.
    ///
    /// # Errors
    /// `TypeNotAvailable` for any other caller, `MandateNotValid` for a mandate that does not
    /// wait for a company, `ApprovalInvalid` for too few persons, a person or key named twice,
    /// other content, somebody who may not, and the end of the time.
    pub(crate) async fn decide_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApproval>,
        id: MandateId,
        request: &DecideApprovalRequest,
    ) -> Result<DecideApprovalResponse, Fault> {
        if admitted.principal().calling_module() != Some(Module::Business) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        if request.wallet_id.is_some() {
            return Err(Fault::invalid("wallet_id"));
        }
        let cause = Cause::operation("movement.DecideApproval");
        self.boundaries.step_boundary(Boundary::new(
            "movement.DecideApproval",
            "store_decision",
            Moment::BeforeChange,
        ));
        match request.decision {
            MovementDecision::Approve => self.agree(ctx, id, &request.evidence).await?,
            MovementDecision::Decline => {
                ctx.transaction_boxed(cause, |tx| Box::pin(self.decline_mandate(tx, id)))
                    .await?;
                // The job tells the guard again if it does not answer now.
                self.tell_guard(ctx, 100).await?;
            }
            MovementDecision::Claim => return Err(MovementError::TypeNotAvailable.into()),
        }
        self.boundaries.step_boundary(Boundary::new(
            "movement.DecideApproval",
            "store_decision",
            Moment::BeforeChange,
        ));
        let mandate = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    let found = held(tx, id).await?.ok_or(Fault::Damaged("mandate"))?;
                    found.answer(id)
                })
            })
            .await?;
        Ok(DecideApprovalResponse {
            movement: None,
            mandate: Some(mandate),
        })
    }

    async fn agree(
        &self,
        ctx: &mut Context,
        id: MandateId,
        evidence: &[MovementEvidence],
    ) -> Result<(), Fault> {
        let cause = Cause::operation("movement.DecideApproval");
        self.boundaries.step_boundary(Boundary::new(
            "movement.DecideApproval",
            "store_decision",
            Moment::BeforeChange,
        ));
        let waiting = ctx
            .transaction_boxed(cause, |tx| Box::pin(self.waiting_mandate(tx, id)))
            .await?;
        if !waiting.agreed {
            let same = Same {
                act: "mandate",
                content: &waiting.content,
                strength: Strength::Approve,
                operation: "movement.DecideApproval",
            };
            let persons = self.persons(ctx, &same, None, evidence).await?;
            let (persons, waiting) = (&persons, &waiting);
            self.boundaries.step_boundary(Boundary::new(
                "movement.DecideApproval",
                "store_decision",
                Moment::BeforeChange,
            ));
            let late = ctx
                .transaction_boxed(cause, |tx| {
                    Box::pin(self.agree_in(tx, id, waiting, persons))
                })
                .await?;
            if late {
                return Err(MovementError::ApprovalInvalid.into());
            }
            self.point()?;
        }
        let entered = self.parts.guard.register_company(id, evidence).await;
        // Without an answer of the guard it stays waiting and pays nothing.
        if entered.is_ok() {
            self.boundaries.step_boundary(Boundary::new(
                "movement.DecideApproval",
                "store_decision",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(cause, |tx| Box::pin(self.activate(tx, id)))
                .await?;
            self.tell_guard(ctx, 100).await?;
        }
        Ok(())
    }

    /// The approvals and the end of the waiting, together; true if the time has ended, after
    /// which the mandate has ended too.
    async fn agree_in(
        &self,
        tx: &mut Tx<'_>,
        id: MandateId,
        waiting: &Waiting,
        persons: &Persons,
    ) -> Result<bool, Fault> {
        if self.now() >= waiting.until_ms {
            self.decline_mandate(tx, id).await?;
            return Ok(true);
        }
        self.may_all(tx, waiting.held.party, persons).await?;
        let mandate = row(id.to_bytes());
        // Taken first, so that two decisions at once follow each other.
        keep(tx, (Some(mandate), None), persons).await?;
        let agreed = tx.optional::<AgreeMandate>((mandate, self.now())).await?;
        match agreed.as_ref().map(|(word,)| word.as_str()) {
            Some("agreed" | "known") => Ok(false),
            Some("ended") => Err(MovementError::MandateNotValid.into()),
            _ => Err(MovementError::ApprovalInvalid.into()),
        }
    }

    /// A mandate of a company that waits, with the content that its persons confirm.
    async fn waiting_mandate(&self, tx: &mut Tx<'_>, id: MandateId) -> Result<Waiting, Fault> {
        let unknown = || Fault::from(MovementError::MandateNotValid);
        let found = held(tx, id).await?.ok_or_else(unknown)?;
        let kept = tx.optional::<CompanyOf>((row(id.to_bytes()),)).await?;
        let (.., until_ms, agreed, executions, last_day) = kept.ok_or_else(unknown)?;
        if found.state != MovementMandateState::Waiting {
            return Err(unknown());
        }
        let damaged = || Fault::Damaged("mandate");
        let to = self.payee_shown(tx, found.party, found.destination).await?;
        let to = to.ok_or(MovementError::DestinationNotUsable)?;
        let shape = Shape {
            most: found.most,
            rhythm: found.rhythm,
            executions: executions
                .map(u32::try_from)
                .transpose()
                .map_err(|_| damaged())?,
            last_day: last_day
                .map(|day| kit_ids::BusinessDate::parse(&day).map_err(|_| damaged()))
                .transpose()?,
        };
        let until = Instant::from_unix_millis(until_ms).map_err(|_| damaged())?;
        let content = written(id, found.party, &shape, (&to.0, &to.1), until);
        Ok(Waiting {
            held: found,
            content,
            until_ms,
            agreed: agreed.is_some(),
        })
    }

    /// Ends a mandate that waits for its company. One that the company has agreed to is ended
    /// with `movement.EndMandate`, and one that has ended stays so.
    async fn decline_mandate(&self, tx: &mut Tx<'_>, id: MandateId) -> Result<(), Fault> {
        let done = tx.optional::<DeclineMandate>((row(id.to_bytes()),)).await?;
        match done.as_ref().map(|(word,)| word.as_str()) {
            Some("declined") => self.changed(tx, id).await,
            Some("known") => Ok(()),
            _ => Err(MovementError::MandateNotValid.into()),
        }
    }
}

/// The content of a mandate that is confirmed for a company.
pub(crate) fn written(
    id: MandateId,
    company: PartyId,
    shape: &Shape,
    (number, name): (&str, &str),
    until: Instant,
) -> String {
    let whom = company.to_string();
    let whom = Whom {
        party: Some(&whom),
        hash: None,
    };
    let rows = rows(shape, number, name);
    canonical_for(whom, "mandate", &id.to_string(), &rows, &until.to_string())
}

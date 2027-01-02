// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Mandates: taken over with the confirmation of the person (`movement.PutMandate`), ended at
//! once (`movement.EndMandate`) and executed by the module that owns them, which asks for a
//! quote and submits it (MOV-053, MOV-055, MOV-057). What one may cost is counted in the
//! database, under the lock of the mandate.

use kit_contract::{Admitted, Approval, EntityRef, Evidence, Module, Strength};
use kit_db::{Cause, Context, Digest, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, BusinessDate, Instant, MandateId, PartyId};
use kit_money::{Currency, Money};

use crate::company::{Asked, needed, written};
use crate::content::{Row, canonical_of, value};
use crate::debit::destination_of;
use crate::engine::{Asker, Fault, row};
use crate::exchange::act;
use crate::queries::{
    Activate, Bind, Bound, Confirmed, End, FindMandate, HashOf, PutMandate, Told, Untold,
};
use crate::quote::code;
use crate::stored::hash_of;
use crate::submit::{Proof, key_of};
use crate::{
    EndMandateRequest, EndMandateResponse, Engine, MovementError, MovementEvent, MovementMandate,
    MovementMandateChanged, MovementMandateState, MovementMandateTerms, MovementMandateUse,
    MovementProof, MovementRhythm, PutMandateRequest, PutMandateResponse, QuoteRequest,
    QuoteResponse, SubmitRequest, SubmitResponse, op,
};

/// A mandate as the database holds it.
pub(crate) struct Held {
    /// Who pays: a person, or a company.
    pub(crate) party: PartyId,
    /// The person who made the mandate of a company.
    person: Option<PartyId>,
    pub(crate) owner: String,
    pub(crate) destination: RowId,
    pub(crate) most: Money,
    pub(crate) rhythm: MovementRhythm,
    pub(crate) state: MovementMandateState,
    last_execution: u32,
}

impl Held {
    /// Whether a program of the person pays with it: then it names no receiver but itself.
    pub(crate) fn of_program(&self, id: MandateId) -> bool {
        self.destination == row(id.to_bytes())
    }

    pub(crate) fn answer(&self, id: MandateId) -> Result<MovementMandate, Fault> {
        let company = self
            .person
            .map(|_| EntityRef::parse(&self.party.to_string()));
        Ok(MovementMandate {
            mandate_id: id,
            party_id: self.person.unwrap_or(self.party),
            acting_for: company.transpose().map_err(|_| Fault::Damaged("mandate"))?,
            owner: code(&self.owner)?,
            state: self.state,
            last_execution: self.last_execution,
        })
    }
}

pub(crate) async fn held(tx: &mut Tx<'_>, id: MandateId) -> Result<Option<Held>, Fault> {
    let found = tx.optional::<FindMandate>((row(id.to_bytes()),)).await?;
    let Some((party, owner, destination, currency, most, rhythm, state, last, person)) = found
    else {
        return Ok(None);
    };
    let damaged = || Fault::Damaged("mandate");
    let currency = Currency::parse(&currency).map_err(|_| damaged())?;
    Ok(Some(Held {
        party: PartyId::parse(&party).map_err(|_| damaged())?,
        person: person
            .map(|person| PartyId::parse(&person).map_err(|_| damaged()))
            .transpose()?,
        owner,
        destination,
        most: Money::new(currency, most),
        rhythm: MovementRhythm::of(&rhythm).ok_or_else(damaged)?,
        state: MovementMandateState::of(&state).ok_or_else(damaged)?,
        last_execution: u32::try_from(last).map_err(|_| damaged())?,
    }))
}

/// What a mandate allows, apart from its receiver.
pub(crate) struct Shape {
    pub(crate) most: Money,
    pub(crate) rhythm: MovementRhythm,
    pub(crate) executions: Option<u32>,
    pub(crate) last_day: Option<BusinessDate>,
}

impl Shape {
    fn of(terms: &MovementMandateTerms) -> Self {
        Self {
            most: terms.most,
            rhythm: terms.rhythm,
            executions: terms.executions,
            last_day: terms.last_day,
        }
    }
}

/// The rows that the person confirms for these terms.
pub(crate) fn rows(terms: &Shape, number: &str, name: &str) -> [Row; 4] {
    let count = terms
        .executions
        .map_or_else(|| "-".to_owned(), |count| count.to_string());
    let last = terms
        .last_day
        .map_or_else(|| "-".to_owned(), |day| day.to_string());
    let schedule = format!("{};{count};{last}", terms.rhythm.code());
    [
        ("to_account", "account", number.to_owned()),
        ("to_name", "name", name.to_owned()),
        ("most", "amount", value(terms.most)),
        ("schedule", "schedule", schedule),
    ]
}

/// The confirmation of a person for a mandate.
#[derive(Clone, Copy)]
struct Confirming {
    id: ApprovalId,
    hash: [u8; 32],
    /// Whether it is the stronger one.
    plus: bool,
}

/// The confirmation of the person that the module hands on: its ID and the hash of what it
/// confirmed.
fn confirmed_by(admitted: &Admitted<op::PutMandate>, party: PartyId) -> Result<Confirming, Fault> {
    admitted
        .demand(&[Approval::Approve])
        .map_err(Fault::General)?;
    match admitted.evidence() {
        Evidence::HandedOn(person, approved)
            if *person == party && approved.act().as_str() == "mandate" =>
        {
            let hash = crate::submit::bytes(approved.content().as_str());
            let hash = hash.ok_or(MovementError::ApprovalInvalid)?;
            Ok(Confirming {
                id: approved.id(),
                hash,
                plus: approved.strength() >= Strength::ApprovePlus,
            })
        }
        _ => Err(MovementError::ApprovalInvalid.into()),
    }
}

impl Engine {
    /// Takes over a mandate. It waits until the guard has entered it and is `active` then.
    ///
    /// # Errors
    /// `ApprovalInvalid` for anything but the confirmation of exactly these terms by this
    /// person, `MandateNotValid` for a replaced mandate that is not theirs, and a reused ID.
    pub async fn put_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutMandate>,
        request: PutMandateRequest,
    ) -> Result<PutMandateResponse, Fault> {
        let module = admitted.principal().calling_module();
        let owner = module.ok_or(MovementError::TypeNotAvailable)?.name();
        let approval = confirmed_by(admitted, request.party_id)?;
        let company = self.company_asked(ctx, admitted, &request).await?;
        let (asked, company) = (&request, company.as_ref());
        let cause = Cause::operation("movement.PutMandate");
        self.learn_ends(ctx).await?;
        let boundary = Boundary::new("movement.PutMandate", "store3", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let stored = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(self.store_mandate(tx, owner, asked, approval, company))
            })
            .await?;
        // What waits for others of a company is entered when `business` has decided.
        let alone = request.second_person.is_none();
        if stored == MovementMandateState::Waiting && alone {
            let guard = &self.parts.guard;
            // Without an answer of the guard it stays waiting and pays nothing.
            if guard
                .register(request.mandate_id, &request.confirmation)
                .await
                .is_ok()
            {
                let boundary = Boundary::new("movement.PutMandate", "store2", Moment::BeforeChange);
                self.boundaries.step_boundary(boundary);
                ctx.transaction_boxed(cause, |tx| Box::pin(self.activate(tx, request.mandate_id)))
                    .await?;
                self.tell_guard(ctx, 100).await?;
            }
        }
        let id = request.mandate_id;
        let boundary = Boundary::new("movement.PutMandate", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let mandate = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    let found = held(tx, id).await?.ok_or(Fault::Damaged("mandate"))?;
                    found.answer(id)
                })
            })
            .await?;
        Ok(PutMandateResponse { mandate })
    }

    async fn store_mandate(
        &self,
        tx: &mut Tx<'_>,
        owner: &str,
        request: &PutMandateRequest,
        approval: Confirming,
        company: Option<&Asked>,
    ) -> Result<MovementMandateState, Fault> {
        let terms = &request.terms;
        terms.most.require_positive()?;
        let payer = company.map_or(request.party_id, |asked| asked.company);
        let program = Self::program_asked(terms, owner, company.is_some())?;
        // A program pays by itself: the person allows it only with the stronger approval.
        if program.is_some() && !approval.plus {
            return Err(Fault::General(GeneralError::ApprovalRequired));
        }
        let to = match (&program, &terms.destination) {
            (Some(program), _) => program.receiving(request.mandate_id, payer),
            (None, to) => self.receiving_of(tx, owner, payer, to).await?,
        };
        let approved = approval.hash;
        let sent = request.confirmation.content.as_str();
        let text = tx
            .optional::<Confirmed>((sent, Digest::new(approved)))
            .await?
            .and_then(|(text,)| text)
            .ok_or(MovementError::ApprovalInvalid)?;
        let until = text.split("\"until\":\"").nth(1);
        let until = until.and_then(|rest| rest.split('"').next());
        let until = until.and_then(|until| Instant::parse(until).ok());
        let until = until
            .filter(|until| until.unix_millis() > self.now())
            .ok_or(MovementError::ApprovalInvalid)?;
        let shape = Shape::of(terms);
        let id = request.mandate_id;
        let named = (to.number.as_str(), to.name.as_str());
        let written = if let Some(program) = &program {
            let shops = tx.optional::<HashOf>((&program.list(),)).await?;
            let shops = hash_of(*shops.ok_or(Fault::Damaged("hash"))?.0.as_bytes())?;
            program.content(id, &shape, until, shops.as_str())
        } else if let Some(asked) = company {
            written(id, asked.company, &shape, named, until)
        } else {
            let rows = rows(&shape, named.0, named.1);
            canonical_of("mandate", &id.to_string(), &rows, &until.to_string())
        };
        if written != text {
            return Err(MovementError::ApprovalInvalid.into());
        }
        let ids = [
            Some(row(request.mandate_id.to_bytes())),
            Some(to.destination),
            Some(row(approval.id.to_bytes())),
            request.replaces.map(|id| row(id.to_bytes())),
        ];
        let texts = [
            Some(payer.to_string()),
            Some(owner.to_owned()),
            Some(to.party.to_string()),
            Some(terms.most.currency().code().to_owned()),
            Some(terms.rhythm.code().to_owned()),
            terms.last_day.map(|day| day.to_string()),
        ];
        let count = terms
            .executions
            .map(i32::try_from)
            .transpose()
            .map_err(|_| Fault::invalid("executions"))?;
        if count == Some(0) {
            return Err(Fault::invalid("executions"));
        }
        let asked = (
            &ids[..],
            &texts[..],
            terms.most.minor_units(),
            count,
            Digest::new(approved),
            self.now(),
        );
        let outcome = tx.optional::<PutMandate>(asked).await?;
        let outcome = outcome.as_ref().map(|(outcome,)| outcome.as_str());
        if let (Some("stored" | "known"), Some(program)) = (outcome, &program) {
            Self::keep_program(tx, id, program).await?;
        }
        if to.outside && outcome == Some("stored") {
            Self::keep_payee(tx, row(request.mandate_id.to_bytes())).await?;
        }
        if let (Some("stored" | "known"), Some(asked)) = (outcome, company) {
            let need = needed(request.second_person.as_ref())?;
            self.keep_company(tx, (id, payer), &asked.persons, need, until)
                .await?;
        }
        match outcome {
            Some("stored" | "known") => {
                let found = held(tx, request.mandate_id).await?;
                Ok(found.ok_or(Fault::Damaged("mandate"))?.state)
            }
            Some("reused") => Err(Fault::General(GeneralError::KeyReused)),
            Some("replaces") => Err(MovementError::MandateNotValid.into()),
            _ => Err(MovementError::ApprovalInvalid.into()),
        }
    }

    /// Makes it active, with its event and that of the mandate that it ends.
    pub(crate) async fn activate(&self, tx: &mut Tx<'_>, id: MandateId) -> Result<(), Fault> {
        let done = tx.optional::<Activate>((row(id.to_bytes()),)).await?;
        let Some((true, former)) = done else {
            return Ok(());
        };
        self.changed(tx, id).await?;
        if let Some(former) = former {
            let former = MandateId::from_bytes(*former.as_bytes());
            self.changed(tx, former.map_err(|_| Fault::Damaged("mandate"))?)
                .await?;
        }
        Ok(())
    }

    /// Writes `movement.mandateChanged` (MOV-058).
    pub(crate) async fn changed(&self, tx: &mut Tx<'_>, id: MandateId) -> Result<(), Fault> {
        let mandate = held(tx, id).await?.ok_or(Fault::Damaged("mandate"))?;
        let number = if mandate.of_program(id) {
            "program".to_owned()
        } else {
            let shown = self.payee_shown(tx, mandate.party, mandate.destination);
            shown.await?.map_or_else(String::new, |(number, _)| number)
        };
        let open = if mandate.of_program(id) { 7 } else { 4 };
        let shown = number.chars().count().saturating_sub(open);
        let masked: String = number
            .chars()
            .enumerate()
            .map(|(place, c)| if place < shown { '.' } else { c })
            .collect();
        let event = MovementEvent::MandateChanged(MovementMandateChanged {
            mandate_id: id,
            party_id: mandate.party,
            owner: code(&mandate.owner)?,
            receiver: code(if masked.is_empty() { "...." } else { &masked })?,
            most: mandate.most,
            rhythm: mandate.rhythm,
            state: mandate.state,
        });
        kit_events::write(tx, id, &event).await?;
        Ok(())
    }

    /// Ends a mandate at once, for its owner or `trust`. Ending an ended one changes nothing.
    ///
    /// # Errors
    /// `MandateNotValid` for a mandate that the caller does not have.
    pub async fn end_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndMandate>,
        request: EndMandateRequest,
    ) -> Result<EndMandateResponse, Fault> {
        let module = admitted.principal().calling_module();
        let module = module.ok_or(MovementError::MandateNotValid)?;
        let id = request.mandate_id;
        let cause = Cause::operation("movement.EndMandate");
        let boundary = Boundary::new("movement.EndMandate", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let mandate = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    let allowed = held(tx, id)
                        .await?
                        .filter(|found| module == Module::Trust || found.owner == module.name());
                    allowed.ok_or(MovementError::MandateNotValid)?;
                    let ended = tx.optional::<End>((row(id.to_bytes()),)).await?;
                    if matches!(ended, Some((true,))) {
                        self.changed(tx, id).await?;
                    }
                    let found = held(tx, id).await?.ok_or(Fault::Damaged("mandate"))?;
                    found.answer(id)
                })
            })
            .await?;
        // It is ended here; the job tells the guard again if it does not answer now.
        self.tell_guard(ctx, 100).await?;
        Ok(EndMandateResponse { mandate })
    }

    /// Tells the guard of mandates that have ended, at most `page` of them.
    pub(crate) async fn tell_guard(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let most = i64::from(page.max(1));
        let untold = ctx
            .read_boxed(|rx| Box::pin(rx.all::<Untold>((most,))))
            .await?;
        for (id,) in untold {
            let mandate = MandateId::from_bytes(*id.as_bytes());
            let mandate = mandate.map_err(|_| Fault::Damaged("mandate"))?;
            let boundary = Boundary::new("movement.TellGuard", "send2", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            if self.parts.guard.end(mandate).await.is_ok() {
                let boundary = Boundary::new("movement.TellGuard", "store", Moment::BeforeChange);
                self.boundaries.step_boundary(boundary);
                ctx.transaction_boxed(Cause::job("movement.Resume"), |tx| {
                    Box::pin(async move {
                        tx.optional::<Told>((id,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// The quote of one execution, asked by the module that owns the mandate.
    pub(crate) async fn quote_mandate(
        &self,
        ctx: &mut Context,
        module: &'static str,
        request: &QuoteRequest,
    ) -> Result<QuoteResponse, Fault> {
        let used: &MovementMandateUse = request
            .mandate
            .as_ref()
            .ok_or(MovementError::TypeNotAvailable)?;
        if request.second_person.is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let execution = i32::try_from(used.execution)
            .ok()
            .filter(|execution| *execution > 0)
            .ok_or(Fault::invalid("execution"))?;
        let id = used.mandate_id;
        let boundary = Boundary::new("movement.QuoteMandate", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("movement.Quote"), |tx| {
            Box::pin(async move {
                let mandate = held(tx, id).await?.filter(|found| {
                    found.owner == module && found.state == MovementMandateState::Active
                });
                let mandate = mandate.ok_or(MovementError::MandateNotValid)?;
                let order = self.program_may(tx, (id, &mandate), request).await?;
                let fits = (order.is_some()
                    || destination_of(request.movement_type.as_str(), &request.destination)?
                        == mandate.destination)
                    && request.amount.currency() == mandate.most.currency()
                    && request.amount.minor_units() <= mandate.most.minor_units();
                if !fits {
                    return Err(MovementError::MandateNotValid.into());
                }
                let asker = Asker {
                    party: mandate.party,
                    session: row(id.to_bytes()),
                    device: module.to_owned(),
                    channel: "system",
                    principal: format!("module:{module}"),
                    key: None,
                    via: Some(module),
                    acting: None,
                    helper: None,
                    program: order.is_some(),
                    counter: None,
                };
                let answer = self.quote_in(tx, &asker, request, None).await?;
                // Nobody is there to give the stronger approval.
                if answer.quote.approval_level != crate::MovementApprovalLevel::Approve {
                    return Err(MovementError::MandateNotValid.into());
                }
                let quote = row(answer.quote.quote_id.to_bytes());
                tx.optional::<Bind>((quote, row(id.to_bytes()), execution))
                    .await?;
                if let Some(order) = order {
                    Self::keep_order(tx, quote, id, order).await?;
                }
                Self::name_debit(tx, quote, request).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// Submits the quote of an execution. The proof is the mandate and its execution, which
    /// must be those of the quote.
    pub(crate) async fn submit_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Submit>,
        request: &SubmitRequest,
    ) -> Result<SubmitResponse, Fault> {
        let module = admitted.principal().calling_module();
        let module = module.ok_or(MovementError::TypeNotAvailable)?.name();
        let [MovementProof::Mandate(used)] = request.proofs.as_slice() else {
            return Err(MovementError::MandateNotValid.into());
        };
        let key = key_of(admitted.key())?;
        let quote: RowId = row(request.quote_id.to_bytes());
        let bound = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<Bound>((quote,))))
            .await?;
        let bound = bound.filter(|(mandate, execution, ..)| {
            *mandate == row(used.mandate_id.to_bytes())
                && i64::from(*execution) == i64::from(used.execution)
        });
        let (.., approved, kind) = bound.ok_or(MovementError::MandateNotValid)?;
        let id = used.mandate_id;
        let boundary = Boundary::new("movement.SubmitMandate", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let mandate = ctx
            .transaction_boxed(Cause::operation("movement.Submit"), |tx| {
                Box::pin(held(tx, id))
            })
            .await?;
        let mandate = mandate
            .filter(|found| found.owner == module)
            .ok_or(MovementError::MandateNotValid)?;
        let asker = Asker {
            party: mandate.party,
            session: row(id.to_bytes()),
            device: module.to_owned(),
            channel: "system",
            principal: format!("module:{module}"),
            key: None,
            via: Some(module),
            acting: None,
            helper: None,
            program: false,
            counter: None,
        };
        // The movement has no approval of its own; the ID that stands for it is new.
        let proof = Proof {
            id: ApprovalId::new(&*self.parts.clock, &*self.parts.random),
            hash: *approved.as_bytes(),
            act: act(&kind).to_owned(),
            plus: false,
            approved: None,
        };
        let movement = self
            .accept(ctx, (&asker, &proof), key, request, "movement.Submit")
            .await?;
        Ok(SubmitResponse {
            movement,
            permit: None,
        })
    }
}

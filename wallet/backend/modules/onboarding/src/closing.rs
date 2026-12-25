// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a customer and staff ask about a closing (§3.3, `ONB-070` to `ONB-076`).

use kit_contract::shared::closure::Obligation;
use kit_contract::{Admitted, Approval, Caller, Channel, Code, Declared, Token, Value};
use kit_db::{Cause, Context, RowId, Rx, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CaseId, PartyId, StaffId};

use crate::app::{code, instant, row_of};
use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::once::Once;
use crate::ports::{Notice, Ports};
use crate::queries::{AddClosure, ListClosures, LockClosure, ReadClosure, SaveClosure};
use crate::{
    CancelClosureRequest, CancelClosureResponse, GetClosureRequest, GetClosureResponse,
    ListClosuresRequest, ListClosuresResponse, OnboardingClosure, OnboardingClosureState,
    OnboardingError, OnboardingInitiator, OnboardingObligation, RequestClosureRequest,
    RequestClosureResponse, op, tell,
};

/// The reason classes of §15.2 that a customer may give.
const OF_CUSTOMER: &[&str] = &[
    "customer_choice",
    "moved",
    "cost",
    "service",
    "security_concern",
];
/// The reason classes of §15.2 of the institution.
const OF_INSTITUTION: &[&str] = &[
    "legal_requirement",
    "risk_decision",
    "inactivity",
    "breach_of_terms",
];

/// One closing as the database holds it.
#[derive(Clone)]
#[expect(clippy::struct_excessive_bools, reason = "the columns of its row")]
pub(crate) struct Closure {
    pub(crate) id: CaseId,
    pub(crate) party: PartyId,
    pub(crate) initiator: OnboardingInitiator,
    pub(crate) reason: Option<String>,
    pub(crate) state: OnboardingClosureState,
    pub(crate) effective: i64,
    /// `effective_at` is reached, by the time of the database.
    pub(crate) due: bool,
    pub(crate) restricted: bool,
    pub(crate) held: bool,
    pub(crate) finished: bool,
    version: i64,
    /// Milliseconds since a restriction was last asked for.
    pub(crate) asked_ago: Option<i64>,
    pub(crate) history_until: Option<i64>,
}

const DAMAGED: Fault = Fault::Damaged("closure");

impl Closure {
    fn parse(json: &str) -> Result<Self, Fault> {
        let v: Value = serde_json::from_str(json).map_err(|_| DAMAGED)?;
        let text = |name: &str| v.get(name).and_then(Value::as_str);
        let number = |name: &str| v.get(name).and_then(Value::as_i64);
        let flag = |name: &str| v.get(name).and_then(Value::as_bool).ok_or(DAMAGED);
        let id = text("id").and_then(row_of).ok_or(DAMAGED)?;
        let party = text("party").and_then(|p| PartyId::parse(p).ok());
        let initiator = text("initiator").and_then(OnboardingInitiator::of);
        let state = text("state").and_then(OnboardingClosureState::of);
        Ok(Self {
            id: CaseId::from_bytes(*id.as_bytes()).map_err(|_| DAMAGED)?,
            party: party.ok_or(DAMAGED)?,
            initiator: initiator.ok_or(DAMAGED)?,
            reason: text("reason").map(str::to_owned),
            state: state.ok_or(DAMAGED)?,
            effective: number("effective").ok_or(DAMAGED)?,
            due: flag("due")?,
            restricted: flag("restricted")?,
            held: flag("held")?,
            finished: flag("finished")?,
            version: number("version").ok_or(DAMAGED)?,
            asked_ago: number("age"),
            history_until: number("history"),
        })
    }

    pub(crate) fn row(&self) -> RowId {
        RowId::new(self.id.to_bytes())
    }

    fn view(&self) -> Result<OnboardingClosure, Fault> {
        Ok(OnboardingClosure {
            id: self.id,
            party_id: self.party,
            initiator: self.initiator,
            reason_class: self.reason.as_deref().map(code).transpose()?,
            state: self.state,
            effective_at: instant(self.effective)?,
            etag: Token::parse(&self.version.to_string()).map_err(|_| Fault::Damaged("etag"))?,
        })
    }

    /// Writes what can change of a locked closing. `history` is how long the history stays
    /// accessible, set once when it closes.
    pub(crate) async fn save(&self, tx: &mut Tx<'_>, history: Option<i64>) -> Result<(), Fault> {
        tx.run::<SaveClosure>((
            self.row(),
            self.state.code(),
            self.restricted,
            self.held,
            self.finished,
            history,
        ))
        .await?;
        Ok(())
    }
}

/// The closing, locked until the transaction ends.
pub(crate) async fn lock_closure(tx: &mut Tx<'_>, id: CaseId) -> Result<Option<Closure>, Fault> {
    let rows = tx.lock::<LockClosure>(&[RowId::new(id.to_bytes())]).await?;
    rows.first().map(|r| Closure::parse(&r.0)).transpose()
}

async fn read_in(rx: &mut Rx<'_>, id: CaseId) -> Result<Option<Closure>, Fault> {
    let found = rx
        .optional::<ReadClosure>((RowId::new(id.to_bytes()),))
        .await?;
    found.map(|r| Closure::parse(&r.0)).transpose()
}

/// Who asks for a closing, and for whom.
struct Asking {
    party: PartyId,
    initiator: OnboardingInitiator,
    by: String,
    second: Option<String>,
    staff: Vec<StaffId>,
}

/// Who asks to close whom: a customer only himself, in the app; staff with two different
/// persons.
fn asking<O: Declared>(admitted: &Admitted<O>, party: Option<PartyId>) -> Result<Asking, Fault> {
    let principal = admitted.principal();
    match principal.caller() {
        Caller::Customer => {
            let own = principal.party().ok_or(GeneralError::NotAuthenticated)?;
            if principal.channel() != Channel::App || principal.acting_for().is_some() {
                return Err(GeneralError::NotAllowed.into());
            }
            if party.is_some_and(|p| p != own) {
                return Err(GeneralError::NotFound.into());
            }
            Ok(Asking {
                party: own,
                initiator: OnboardingInitiator::Customer,
                by: own.to_string(),
                second: None,
                staff: Vec::new(),
            })
        }
        Caller::Staff => {
            admitted.demand(&[Approval::FourEyes, Approval::Reason])?;
            let signed = admitted.evidence().signed();
            let signed = signed.ok_or(GeneralError::NotAllowed)?;
            let first = signed.staff();
            let second = signed.second().filter(|second| *second != first);
            let second = second.ok_or(GeneralError::ApprovalRequired)?;
            Ok(Asking {
                party: party.ok_or(Fault::invalid("party_id"))?,
                initiator: OnboardingInitiator::Institution,
                by: first.to_string(),
                second: Some(second.to_string()),
                staff: vec![first, second],
            })
        }
        _ => Err(GeneralError::NotAllowed.into()),
    }
}

fn reason_of(initiator: OnboardingInitiator, given: Option<&Code>) -> Result<Option<&str>, Fault> {
    let given = given.map(Code::as_str);
    let fits = match (initiator, given) {
        (OnboardingInitiator::Customer, None) => true,
        (OnboardingInitiator::Customer, Some(class)) => OF_CUSTOMER.contains(&class),
        (_, class) => class.is_some_and(|class| OF_INSTITUTION.contains(&class)),
    };
    if fits {
        Ok(given)
    } else {
        Err(Fault::invalid("reason_class"))
    }
}

/// An obligation as the answer shows it.
fn shown(obligation: Obligation) -> Result<OnboardingObligation, Fault> {
    Ok(OnboardingObligation {
        kind: code(obligation.kind.code())?,
        reference: obligation.reference,
        next_step: obligation.action,
    })
}

impl<P: Ports> OnboardingModule<P> {
    /// Nobody acts on his own relationship or that of a relative; not knowing refuses.
    async fn unrelated(&self, staff: StaffId, party: PartyId) -> Result<(), Fault> {
        match self.ports.related(staff, party).await {
            Some(false) => Ok(()),
            Some(true) => Err(GeneralError::NotAllowed.into()),
            None => Err(Fault::unanswered()),
        }
    }

    /// The open obligations of a customer; a participant that is silent counts as one
    /// (`ONB-071`).
    async fn refuse_obliged(&self, party: PartyId) -> Result<(), Fault> {
        let obligations = match self.ports.obligations(party).await {
            Some(found) if found.is_empty() => return Ok(()),
            Some(found) => found.into_iter().map(shown).collect::<Result<_, _>>()?,
            None => vec![OnboardingObligation {
                kind: code("other")?,
                reference: None,
                next_step: code("try_later")?,
            }],
        };
        Err(OnboardingError::ClosureBlocked { obligations }.into())
    }

    pub(crate) async fn first_of<A: kit_contract::Wire + Send + 'static>(
        &self,
        ctx: &mut Context,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing",
            "first_of 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("onboarding.Repeat"), |tx| {
            Box::pin(async move { self.first_answer(tx, once).await })
        })
        .await
    }

    pub(crate) async fn request_close(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestClosure>,
        request: RequestClosureRequest,
    ) -> Result<RequestClosureResponse, Fault> {
        let asking = asking(admitted, request.party_id)?;
        let reason = reason_of(asking.initiator, request.reason_class.as_ref())?;
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_of(ctx, &once).await? {
            return Ok(first);
        }
        let pack = self.pack().await?;
        let notice = if asking.initiator == OnboardingInitiator::Customer {
            self.refuse_obliged(asking.party).await?;
            pack.settings.closure_wait
        } else {
            for staff in &asking.staff {
                self.unrelated(*staff, asking.party).await?;
            }
            // A notice that is not known is not a notice of nothing.
            Some(pack.settings.closure_notice)
                .filter(|notice| *notice > 0)
                .ok_or(Fault::unanswered())?
        };
        let id = CaseId::new(&*self.clock, &*self.random);
        let (asking, once) = (&asking, &once);
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing",
            "request_close 1",
            Moment::BeforeChange,
        ));
        let (answer, new) = ctx
            .transaction_boxed(Cause::operation("onboarding.RequestClosure"), |tx| {
                Box::pin(async move {
                    if let Some(first) = self.first_answer(tx, once).await? {
                        return Ok::<_, Fault>((first, None));
                    }
                    let party = asking.party.to_string();
                    let params = (
                        RowId::new(id.to_bytes()),
                        party.as_str(),
                        asking.initiator.code(),
                        reason,
                        asking.by.as_str(),
                        asking.second.as_deref(),
                        notice,
                    );
                    // The database holds one open closing for a party.
                    if tx.optional::<AddClosure>(params).await?.is_none() {
                        return Err(GeneralError::NotAllowed.into());
                    }
                    let closure = lock_closure(tx, id).await?.ok_or(DAMAGED)?;
                    tell::closure_requested(tx, &closure).await?;
                    let answer = RequestClosureResponse {
                        closure: closure.view()?,
                    };
                    self.keep_answer(tx, once, &answer).await?;
                    Ok((answer, Some(closure.effective)))
                })
            })
            .await?;
        if let Some(effective) = new {
            let notice = Notice::ClosingAsked(effective);
            self.ports.notify_party(asking.party, notice).await;
            // The closing is stored; what does not work now is done by the sweep.
            let _later = self.advance_closure(ctx, &pack, id).await;
        }
        Ok(answer)
    }

    async fn whole_closure(&self, ctx: &mut Context, id: CaseId) -> Result<Closure, Fault> {
        let found = ctx
            .read_boxed(|rx| Box::pin(async move { read_in(rx, id).await }))
            .await?;
        Ok(found.ok_or(GeneralError::NotFound)?)
    }

    pub(crate) async fn closure_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetClosure>,
        request: GetClosureRequest,
    ) -> Result<GetClosureResponse, Fault> {
        let closure = self.whole_closure(ctx, request.closure_id).await?;
        let principal = admitted.principal();
        match principal.caller() {
            Caller::Customer if principal.party() == Some(closure.party) => {}
            Caller::Staff => {}
            _ => return Err(GeneralError::NotFound.into()),
        }
        Ok(GetClosureResponse {
            closure: closure.view()?,
        })
    }

    pub(crate) async fn undo_close(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelClosure>,
        request: CancelClosureRequest,
    ) -> Result<CancelClosureResponse, Fault> {
        let once = self.once(admitted, &request)?;
        if let Some(first) = self.first_of(ctx, &once).await? {
            return Ok(first);
        }
        let found = self.whole_closure(ctx, request.closure_id).await?;
        let principal = admitted.principal();
        match principal.caller() {
            // Another customer learns nothing, not even that it exists.
            Caller::Customer if principal.party() == Some(found.party) => {
                if found.initiator != OnboardingInitiator::Customer
                    || principal.acting_for().is_some()
                {
                    return Err(GeneralError::NotAllowed.into());
                }
            }
            Caller::Staff => {
                request
                    .reason_code
                    .as_ref()
                    .ok_or(Fault::invalid("reason_code"))?;
                let staff = principal.staff_id().ok_or(GeneralError::NotAllowed)?;
                self.unrelated(staff, found.party).await?;
            }
            _ => return Err(GeneralError::NotFound.into()),
        }
        let (request, once) = (&request, &once);
        self.boundaries.step_boundary(Boundary::new(
            "onboarding.closing",
            "undo_close 1",
            Moment::BeforeChange,
        ));
        let (answer, new) = ctx
            .transaction_boxed(Cause::operation("onboarding.CancelClosure"), |tx| {
                Box::pin(async move {
                    if let Some(first) = self.first_answer(tx, once).await? {
                        return Ok::<_, Fault>((first, false));
                    }
                    let closure = lock_closure(tx, request.closure_id).await?;
                    let mut closure = closure.ok_or(GeneralError::NotFound)?;
                    if closure.state != OnboardingClosureState::Waiting {
                        return Err(GeneralError::NotAllowed.into());
                    }
                    if request.etag.as_str() != closure.version.to_string() {
                        return Err(GeneralError::ChangedMeanwhile.into());
                    }
                    closure.state = OnboardingClosureState::Cancelled;
                    closure.save(tx, None).await?;
                    tell::closure_cancelled(tx, &closure).await?;
                    let closure = lock_closure(tx, closure.id).await?.ok_or(DAMAGED)?;
                    let answer = CancelClosureResponse {
                        closure: closure.view()?,
                    };
                    self.keep_answer(tx, once, &answer).await?;
                    Ok((answer, true))
                })
            })
            .await?;
        if new {
            self.ports
                .notify_party(found.party, Notice::ClosingUndone)
                .await;
            let pack = self.pack().await?;
            // The restrictions are lifted at once, and again by the sweep if this fails.
            let _later = self.advance_closure(ctx, &pack, found.id).await;
        }
        Ok(answer)
    }

    pub(crate) async fn closures_listed(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListClosures>,
        request: ListClosuresRequest,
    ) -> Result<ListClosuresResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(20).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => row_of(token.as_str()).ok_or(Fault::invalid("page_token"))?,
            None => RowId::new([0; 16]),
        };
        let state = request.state.map(OnboardingClosureState::code);
        let initiator = request.initiator.map(OnboardingInitiator::code);
        let due = request.due_before.map(kit_ids::Instant::unix_millis);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (state, initiator, after, due, size);
                    Ok::<_, Fault>(rx.all::<ListClosures>(params).await?)
                })
            })
            .await?;
        let found: Vec<Closure> = rows
            .iter()
            .map(|r| Closure::parse(&r.0))
            .collect::<Result<_, _>>()?;
        let full = i64::try_from(found.len()).is_ok_and(|n| n == size);
        let next_page_token = found
            .last()
            .filter(|_| full)
            .map(|c| {
                Token::parse(&crate::checks::hex(c.row())).map_err(|_| Fault::Damaged("token"))
            })
            .transpose()?;
        Ok(ListClosuresResponse {
            closures: found.iter().map(Closure::view).collect::<Result<_, _>>()?,
            next_page_token,
            as_of: self.clock.now(),
        })
    }
}

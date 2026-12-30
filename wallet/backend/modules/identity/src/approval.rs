// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions that a person confirms: a change is prepared, another phone is asked, and the
//! answer is taken (identity.md §4.7).

use kit_contract::{Admitted, Channel, Code, Halt, PersonalText, Principal};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, DeviceId, Instant, PartyId};
use proofs::{Binding, Reference, Word};

use crate::held::{Held, Step};
use crate::module::{Browser, Declaration, Fault, Outside, SignIn, row, unanswered};
use crate::once::Intention;
use crate::op;
use crate::queries::TrustedPhones;
use crate::queries::{
    AddApproval, AddQuestion, AddState, ApprovalById, ApprovalRow, CloseAccess, FreshPhone,
};
use crate::queries::{FindQuestion, ListQuestions, LockAccessAlone, ProofsOf, QuestionRow};
use crate::risk::{About, RiskMoment, Verdict};
use crate::secrets::{base64, to_base64};
use crate::session::{Asking, Need};
use crate::stops::Gives;
use crate::tell::tell;
use crate::verify::{level_code, of_a_part, sha256};
use crate::{AnswerApprovalRequest, AnswerApprovalResponse, GetApprovalRequest};
use crate::{GetApprovalResponse, IdentityAnswer, IdentityApprovalState, IdentityAsked};
use crate::{IdentityChannel, IdentityError, IdentityLevel, IdentityOrigin};
use crate::{IdentityPlanned, IdentityPlannedChange, IdentityQuestion, IdentityQuestionKind};
use crate::{ListOpenApprovalsRequest, ListOpenApprovalsResponse, PrepareApprovalRequest};
use crate::{PrepareApprovalResponse, RequestSecondProofRequest, RequestSecondProofResponse};

const REFUSED: Fault = Fault::General(GeneralError::ApprovalRequired);
/// Lowering a limit needs a session only, so an approval of this operation raises one.
pub(crate) const RAISES_LIMIT: &str = "pricing.SetOwnLimit";
const UNKNOWN: Fault = Fault::General(GeneralError::NotFound);

/// Who asks, with the phone of the session.
pub(crate) struct Holder {
    pub(crate) asking: Asking,
    pub(crate) person: RowId,
    pub(crate) phone: RowId,
}

/// A question is read and answered in the app on a phone, never in the browser that asked it
/// or in another one (`IDN-079`).
fn on_a_phone(principal: &Principal) -> Result<(), Fault> {
    if principal.channel() == Channel::App {
        Ok(())
    } else {
        Err(REFUSED)
    }
}

/// Browser and place are kept with a question, to show them to the person who is asked.
pub(crate) struct Shown;

impl kit_class::Purpose for Shown {
    fn name(&self) -> &'static str {
        "identity.question"
    }
}

/// Who asks for a confirmation: from the app with its phone, from a browser with none.
pub(crate) struct Asker {
    pub(crate) asking: Asking,
    pub(crate) person: RowId,
    pub(crate) phone: Option<RowId>,
}

/// An approval of a change as it is about to be kept.
struct Prepared<'a> {
    id: ApprovalId,
    subject: &'a str,
    person: RowId,
    session: RowId,
    level: IdentityLevel,
    text: &'a str,
    until: Instant,
    held: bool,
}

/// The state as it counts now: a waiting approval whose time is over is expired.
fn state_of(state: &str, expired: bool) -> Result<IdentityApprovalState, Fault> {
    let waiting = matches!(state, "review" | "open" | "partial" | "granted");
    let state = if waiting && expired { "expired" } else { state };
    IdentityApprovalState::of(state).ok_or_else(Fault::damaged)
}

fn level_of(code: &str) -> IdentityLevel {
    if code == "approve" {
        IdentityLevel::Approve
    } else {
        IdentityLevel::ApprovePlus
    }
}

/// The approval of this person that can still be answered.
pub(crate) async fn waiting(
    tx: &mut Tx<'_>,
    id: RowId,
    person: RowId,
) -> Result<ApprovalRow, Fault> {
    let found = tx.optional::<ApprovalById>((id,)).await?;
    let found = found.filter(|found| found.3 == person).ok_or(UNKNOWN)?;
    if found.9 {
        return Err(IdentityError::ApprovalExpired.into());
    }
    if !matches!(found.10.as_str(), "open" | "partial") {
        return Err(REFUSED);
    }
    Ok(found)
}

/// One question as the phone shows it.
fn question(found: QuestionRow, asked_for: PartyId) -> Result<IdentityQuestion, Fault> {
    let (
        approval,
        about,
        content,
        level,
        state,
        channel,
        At(since),
        At(until),
        late,
        browser,
        place,
    ) = found;
    let id = ApprovalId::from_bytes(*approval.as_bytes()).map_err(|_| Fault::damaged())?;
    // A question of a guardian is asked for the child that its content names.
    let named = proofs::Content::read(content.as_bytes()).ok();
    let named = named.as_ref().and_then(proofs::Content::for_party);
    let asked_for = match named {
        Some(named) => PartyId::parse(&Word::write(named)).map_err(|_| Fault::damaged())?,
        None => asked_for,
    };
    let kind = if about == "request" {
        "second_device"
    } else {
        about.as_str()
    };
    Ok(IdentityQuestion {
        approval_id: id,
        kind: IdentityQuestionKind::of(kind).ok_or_else(Fault::damaged)?,
        content: to_base64(content.as_bytes()).ok_or_else(Fault::damaged)?,
        level: level_of(&level),
        state: state_of(&state, late)?,
        asked_for,
        origin: IdentityOrigin {
            channel: match channel.as_str() {
                "browser" => IdentityChannel::Business,
                word => IdentityChannel::of(word).ok_or_else(Fault::damaged)?,
            },
            model: None,
            browser: browser.map(PersonalText::new),
            place: place.map(PersonalText::new),
        },
        asked_at: since,
        expires_at: until,
    })
}

/// A no and "This was not me" take away and are never held up (`IDN-124`).
pub(crate) fn answer_need(answer: IdentityAnswer) -> Need {
    if answer == IdentityAnswer::Allow {
        Need::Use
    } else {
        Need::TakeAway
    }
}

/// The state after this answer. An allow needs the signature of this phone, kept by
/// `VerifyApproval`.
async fn answered(
    tx: &mut Tx<'_>,
    answer: IdentityAnswer,
    (id, phone): (RowId, RowId),
    level: &str,
) -> Result<&'static str, Fault> {
    if answer != IdentityAnswer::Allow {
        return Ok("refused");
    }
    let proofs = tx.all::<ProofsOf>((id,)).await?;
    if !proofs.iter().any(|(device, _)| *device == phone) {
        return Err(REFUSED);
    }
    // Each phone has one row here, so the rows are different proofs.
    let needed = usize::from(level != "approve").saturating_add(1);
    Ok(if proofs.len() >= needed {
        "granted"
    } else {
        "partial"
    })
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    pub(crate) async fn holder(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        (need, operation): (Need, &'static str),
    ) -> Result<Holder, Fault> {
        let asking = Asking::of(principal)?;
        let own = self.standing(ctx, &asking, (need, operation)).await?;
        Ok(Holder {
            person: row(asking.party.to_bytes()),
            phone: own.device,
            asking,
        })
    }

    /// The session of a phone or of a browser, checked as each of them is.
    async fn asker(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        operation: &'static str,
    ) -> Result<Asker, Fault> {
        let asking = Asking::of(principal)?;
        let phone = if self.of_browser(ctx, asking.session).await? {
            self.browser_standing(ctx, &asking, operation).await?;
            None
        } else {
            let need = (Need::Use, operation);
            Some(self.standing(ctx, &asking, need).await?.device)
        };
        Ok(Asker {
            person: row(asking.party.to_bytes()),
            phone,
            asking,
        })
    }

    /// `identity.PrepareApproval`: the content of a change, made from the declaration of its
    /// operation and from nothing else (`IDN-074`). Payments are not prepared here yet.
    ///
    /// # Errors
    /// `WLT-0001` for an operation without a declaration, those of `risk` and of the session.
    pub async fn prepare_approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareApproval>,
        request: PrepareApprovalRequest,
    ) -> Result<PrepareApprovalResponse, Halt<IdentityError>> {
        let intention = self.intention(admitted, &request);
        let intention = intention.map_err(|fault| Halt::from(fault.refusal()))?;
        let IdentityPlanned::Change(change) = request.planned else {
            return Err(GeneralError::InvalidRequest { field: "planned" }.into());
        };
        let principal = admitted.principal();
        let done = self.prepare(ctx, principal, &change, &intention).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn prepare(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        change: &IdentityPlannedChange,
        intention: &Intention,
    ) -> Result<PrepareApprovalResponse, Fault> {
        let operation = "identity.PrepareApproval";
        let holder = self.asker(ctx, principal, operation).await?;
        self.open_access(ctx, holder.asking.party).await?;
        if change.operation.as_str() == RAISES_LIMIT {
            let who = (Some(holder.asking.party), None);
            self.may_give(ctx, who, Gives::NamedNewMeans).await?;
            self.not_cooling(ctx, holder.asking.party).await?;
        }
        let id = ApprovalId::new(&*self.clock, &*self.random);
        let lifetime = self.settings.approval_seconds;
        let millis = self.clock.now().unix_millis();
        let millis = millis.saturating_add(i64::from(lifetime).saturating_mul(1000));
        let until = Instant::from_unix_millis(millis).map_err(|_| Fault::damaged())?;
        let binding = Binding {
            reference: Reference::read(&id.to_string()).map_err(|_| Fault::damaged())?,
            until: u64::try_from(millis)
                .ok()
                .and_then(|millis| proofs::Instant::from_millis(millis).ok())
                .ok_or_else(Fault::damaged)?,
        };
        let session = holder.asking.session;
        // What a browser asks is shown with browser and place: without them nobody is asked.
        let browser = if principal.channel() == Channel::App {
            None
        } else {
            let named = self.outside.browser_of(session).await;
            Some(named.ok_or_else(unanswered)?)
        };
        let subject = change.operation.as_str();
        let asked = base64(change.request.as_str()).ok_or(Fault::invalid("request"))?;
        let Declaration {
            content,
            level,
            question,
        } = self
            .outside
            .declared(subject, &asked, &binding)
            .await
            .ok_or(Fault::invalid("operation"))?;
        let other = content
            .for_party()
            .is_some_and(|named| Word::write(named) != holder.asking.party.to_string());
        if *content.binding() != binding || other || !of_a_part(content.act()) {
            return Err(Fault::damaged());
        }
        let asked_of = (&holder, id, principal.channel());
        let (level, held) = self
            .judged(ctx, asked_of, (subject, question, &asked), level)
            .await?;
        let text = content.write().map_err(|_| Fault::damaged())?;
        let prepared = Prepared {
            id,
            subject,
            person: holder.person,
            session: row(session.to_bytes()),
            level,
            text: text.as_str(),
            until,
            held,
        };
        let expires = self
            .keep_prepared(ctx, prepared, browser.as_ref(), intention)
            .await?;
        if held {
            return Err(IdentityError::UnderReview.into());
        }
        Ok(PrepareApprovalResponse {
            approval_id: id,
            content: to_base64(text.as_bytes()).ok_or_else(Fault::damaged)?,
            level,
            methods: self.permitted_methods(),
            state: IdentityApprovalState::Open,
            expires_at: expires,
        })
    }

    /// The approval, its first state and, for a browser, its question in one change.
    async fn keep_prepared(
        &self,
        ctx: &mut Context,
        prepared: Prepared<'_>,
        browser: Option<&Browser>,
        intention: &Intention,
    ) -> Result<Instant, Fault> {
        let lifetime = self.settings.approval_seconds;
        let lifetime = i32::try_from(lifetime).map_err(|_| Fault::damaged())?;
        let hash = sha256(prepared.text.as_bytes());
        let approval = row(prepared.id.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.approval",
            "prepare 1",
            Moment::BeforeChange,
        ));
        let cause = Cause::operation("identity.PrepareApproval");
        ctx.transaction_boxed(cause, |tx| {
            let reference = prepared.id.to_string();
            Box::pin(async move {
                let kind = if browser.is_some() {
                    "request"
                } else {
                    "change"
                };
                let values = (
                    approval,
                    reference.as_str(),
                    kind,
                    prepared.subject,
                    prepared.person,
                    level_code(prepared.level),
                    Some(prepared.text),
                    hash.as_slice(),
                    Some(prepared.session),
                    At(prepared.until),
                    lifetime,
                );
                let added = tx.optional::<AddApproval>(values).await?;
                added.ok_or_else(Fault::damaged)?;
                let state = if prepared.held { "review" } else { "open" };
                tx.run::<AddState>((approval, state)).await?;
                if let Some(browser) = browser.filter(|_| !prepared.held) {
                    let name = Some(browser.name.reveal_for(&Shown).as_str());
                    let place = Some(browser.place.reveal_for(&Shown).as_str());
                    let values = (approval, None, "browser", name, place);
                    tx.run::<AddQuestion>(values).await?;
                }
                let found = tx.optional::<ApprovalById>((approval,)).await?;
                // One in review is refused, and a repeat hears that again.
                if !prepared.held {
                    intention.ends_with(tx, None).await?;
                }
                Ok::<_, Fault>(found.ok_or_else(Fault::damaged)?.8.0)
            })
        })
        .await
    }

    /// The effect of `new_payee`, `card_online`, `phone_change` and `limit_change` (§4.9): the
    /// level of the approval, and whether it waits in review. A change of the number and a
    /// higher own limit are asked about whatever their declaration says.
    async fn judged(
        &self,
        ctx: &mut Context,
        (holder, id, channel): (&Asker, ApprovalId, Channel),
        (subject, question, asked): (&str, Option<RiskMoment>, &[u8]),
        level: IdentityLevel,
    ) -> Result<(IdentityLevel, bool), Fault> {
        let moment = match subject {
            RAISES_LIMIT => Some(RiskMoment::LimitChange),
            "identity.ChangePhone" => Some(RiskMoment::PhoneChange),
            _ => question,
        };
        let Some(moment) = moment else {
            return Ok((level, false));
        };
        if matches!(
            moment,
            RiskMoment::SignIn | RiskMoment::NewDevice | RiskMoment::Recovery
        ) {
            return Err(Fault::damaged());
        }
        let about = About {
            subject: id.to_string(),
            device: holder
                .phone
                .and_then(|phone| DeviceId::from_bytes(*phone.as_bytes()).ok()),
            channel: if channel == Channel::App {
                IdentityChannel::App
            } else {
                IdentityChannel::Business
            },
            methods: Vec::new(),
        };
        let party = holder.asking.party;
        match self.ask_risk(ctx, moment, party, about).await?.verdict {
            Verdict::Allow => Ok((level, false)),
            Verdict::Challenge => Ok((IdentityLevel::ApprovePlus, false)),
            Verdict::Hold => {
                let step = Step {
                    party,
                    kind: "change",
                    parts: &[subject.as_bytes(), asked],
                };
                let held = self.held(ctx, step, id).await? == Held::Waiting;
                Ok((level, held))
            }
            Verdict::Refuse => Err(IdentityError::RefusedByCheck.into()),
        }
    }

    /// `identity.GetApproval`: the state of a question that this session has asked, and nothing
    /// else.
    ///
    /// # Errors
    /// `WLT-0004` for every other approval, and those of the session.
    pub async fn get_approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetApproval>,
        request: GetApprovalRequest,
    ) -> Result<GetApprovalResponse, Halt<IdentityError>> {
        let done = async {
            let operation = "identity.GetApproval";
            let holder = self.asker(ctx, admitted.principal(), operation).await?;
            let id = row(request.approval_id.to_bytes());
            let found = ctx
                .read_boxed(|rx| {
                    Box::pin(async move {
                        rx.optional::<ApprovalById>((id,))
                            .await
                            .map_err(Fault::from)
                    })
                })
                .await?;
            let session = Some(row(holder.asking.session.to_bytes()));
            let found = found
                .filter(|found| found.3 == holder.person && found.7 == session)
                .ok_or(UNKNOWN)?;
            let state = state_of(&found.10, found.9)?;
            Ok::<_, Fault>(GetApprovalResponse { state })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    /// `identity.ListOpenApprovals`: the questions for this phone, newest first.
    ///
    /// # Errors
    /// `WLT-0001` for a page that cannot be asked for, and those of the session.
    pub async fn list_open_approvals(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListOpenApprovals>,
        request: ListOpenApprovalsRequest,
    ) -> Result<ListOpenApprovalsResponse, Halt<IdentityError>> {
        let done = self.questions(ctx, admitted.principal(), &request).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn questions(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &ListOpenApprovalsRequest,
    ) -> Result<ListOpenApprovalsResponse, Fault> {
        on_a_phone(principal)?;
        let operation = "identity.ListOpenApprovals";
        let holder = self.holder(ctx, principal, (Need::Use, operation)).await?;
        // Few questions live at one time: one page holds them.
        if request.page_token.is_some() {
            return Err(Fault::invalid("page_token"));
        }
        let size = i64::from(request.page_size.unwrap_or(20).clamp(1, 100));
        let (person, phone) = (holder.person, holder.phone);
        let session = row(holder.asking.session.to_bytes());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let values = (person, session, phone, size);
                    rx.all::<ListQuestions>(values).await.map_err(Fault::from)
                })
            })
            .await?;
        let asked_for = holder.asking.party;
        let questions = rows
            .into_iter()
            .map(|found| question(found, asked_for))
            .collect::<Result<_, Fault>>()?;
        Ok(ListOpenApprovalsResponse {
            questions,
            next_page_token: None,
            as_of: self.clock.now(),
        })
    }

    /// `identity.RequestSecondProof`: asks another trusted phone of the same person. No right
    /// of another person to decide is known here, so none is asked.
    ///
    /// # Errors
    /// `WLT-1393` for another person, `WLT-0012` for an approval that cannot be asked about or a
    /// phone that cannot answer, and those of the session.
    pub async fn request_second_proof(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestSecondProof>,
        request: RequestSecondProofRequest,
    ) -> Result<RequestSecondProofResponse, Halt<IdentityError>> {
        let IdentityAsked::DeviceId(asked) = request.asked else {
            let methods = ["other_phone", "pin"].iter();
            let methods = methods.filter_map(|m| Code::parse(m).ok()).collect();
            return Err(IdentityError::MethodNotAccepted { methods }.into());
        };
        let done = self.ask(ctx, admitted.principal(), request.approval_id, asked);
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn ask(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        approval: ApprovalId,
        asked: DeviceId,
    ) -> Result<RequestSecondProofResponse, Fault> {
        let operation = "identity.RequestSecondProof";
        let holder = self.holder(ctx, principal, (Need::Use, operation)).await?;
        let (id, phone) = (row(approval.to_bytes()), row(asked.to_bytes()));
        let (person, own) = (holder.person, holder.phone);
        self.boundaries.step_boundary(Boundary::new(
            "identity.approval",
            "ask 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccessAlone>(&[person]).await?;
                let found = waiting(tx, id, person).await?;
                let phones = tx.all::<TrustedPhones>((person,)).await?;
                let fresh = tx.optional::<FreshPhone>((phone,)).await?;
                let fresh = fresh.is_none_or(|(fresh,)| fresh);
                if phone == own || fresh || !phones.contains(&(phone,)) || found.5.is_none() {
                    return Err(REFUSED);
                }
                let values = (id, Some(phone), "app", None, None);
                tx.run::<AddQuestion>(values).await?;
                Ok(RequestSecondProofResponse {
                    state: state_of(&found.10, false)?,
                    expires_at: found.8.0,
                })
            })
        })
        .await
    }

    /// `identity.AnswerApproval`. An allow counts only with the signature of this phone, which
    /// `VerifyApproval` has checked and kept; "This was not me" blocks the access.
    ///
    /// # Errors
    /// `WLT-0012` without that signature or for a question that this phone cannot answer,
    /// `WLT-1392` for a late answer, and those of the session.
    pub async fn answer_approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerApproval>,
        request: AnswerApprovalRequest,
    ) -> Result<AnswerApprovalResponse, Halt<IdentityError>> {
        let done = async {
            on_a_phone(admitted.principal())?;
            match self.browser_question(ctx, request.approval_id).await? {
                Some(asked) => self.answer_browser(ctx, admitted, &request, asked).await,
                None if request.web_number.is_some() => Err(Fault::invalid("web_number")),
                None => self.decide(ctx, admitted.principal(), &request).await,
            }
        };
        let done = done.await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn decide(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &AnswerApprovalRequest,
    ) -> Result<AnswerApprovalResponse, Fault> {
        let operation = "identity.AnswerApproval";
        let need = answer_need(request.answer);
        let holder = self.holder(ctx, principal, (need, operation)).await?;
        let id = row(request.approval_id.to_bytes());
        let (person, phone) = (holder.person, holder.phone);
        let session = row(holder.asking.session.to_bytes());
        let answer = request.answer;
        self.boundaries.step_boundary(Boundary::new(
            "identity.approval",
            "decide 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccessAlone>(&[person]).await?;
                let found = waiting(tx, id, person).await?;
                let question = tx.optional::<FindQuestion>((id,)).await?;
                let for_this =
                    question.is_some_and(|(asked,)| asked.is_none_or(|asked| asked == phone));
                if !for_this || found.7 == Some(session) {
                    return Err(REFUSED);
                }
                let state = answered(tx, answer, (id, phone), &found.4).await?;
                if state != found.10 {
                    tx.run::<AddState>((id, state)).await?;
                }
                if answer == IdentityAnswer::NotMe {
                    tx.run::<CloseAccess>((person, "customer", "not_me"))
                        .await?;
                    tell(tx).await?;
                }
                Ok(AnswerApprovalResponse {
                    state: state_of(state, false)?,
                })
            })
        })
        .await
    }
}

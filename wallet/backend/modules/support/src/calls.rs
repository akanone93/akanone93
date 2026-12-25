// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls and calls back (SUP-030 to SUP-034): a code proves a caller once, the app says
//! whether the institution is calling, and a confirmation only says who is on the phone.

use kit_contract::{Admitted, Halt, Token, UuidText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, StaffId};

use crate::convo::{row_from, seconds, uuid};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    AnswerConfirmation, AskConfirmation, Asked, CallbacksQueued, Calling, CodesAlerted,
    ConfirmationOf, ExpireConfirmations, GuessesBlocked, LookAtBlock, MissCallbacks, NoteAttempt,
    OpenCall, RegisterCall, RequestCallback, ServeCallback, StartCall, UnqueuedCallbacks, UseCode,
    WrongCodes,
};
use crate::{
    Alert, AnswerCallConfirmationRequest, AnswerCallConfirmationResponse,
    AskCallConfirmationRequest, AskCallConfirmationResponse, CallbackWanted, CheckCallCodeRequest,
    CheckCallCodeResponse, GetCallStateRequest, GetCallStateResponse, Ports,
    ReleaseCallCheckRequest, ReleaseCallCheckResponse, RequestCallbackRequest,
    RequestCallbackResponse, StartCallRequest, StartCallResponse, SupportCallbackMissed,
    SupportCallbackState, SupportConfirmationState, SupportError, SupportEvent, SupportModule,
    VerifyCallerRequest, VerifyCallerResponse, hours, op,
};

/// How often a new code is drawn when another call has the same one.
const DRAWS: usize = 4;

fn cause() -> Cause {
    Cause::operation("support.Calls")
}

fn party_of(principal: &kit_contract::Principal) -> Result<RowId, Fault> {
    let party = principal.party().ok_or_else(Fault::not_found)?;
    Ok(RowId::new(party.to_bytes()))
}

fn staff_of(principal: &kit_contract::Principal) -> Result<StaffId, Fault> {
    principal.staff_id().ok_or_else(Fault::not_found)
}

fn party_id(row: RowId) -> Result<PartyId, Fault> {
    PartyId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("party"))
}

impl<P: Ports> SupportModule<P> {
    /// Six digits without bias.
    fn code(&self) -> String {
        loop {
            let mut bytes = [0_u8; 4];
            self.random.fill(&mut bytes);
            let value = u32::from_be_bytes(bytes);
            if value < 4_294_000_000 {
                return format!("{:06}", value % 1_000_000);
            }
        }
    }

    fn code_hash(&self, code: &str) -> Vec<u8> {
        self.keys.hash(&format!("call-code:{code}"))
    }

    pub(crate) async fn start_call_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartCall>,
        request: StartCallRequest,
    ) -> Result<StartCallResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let number = settings.call_number.ok_or_else(Fault::unanswered)?;
        let party = party_of(admitted.principal())?;
        let lifetime = seconds(settings.call_code_lifetime);
        let topic = request.topic.as_str();
        // A loop of a few draws, not of queries over rows: a taken code is rare.
        for _ in 0..DRAWS {
            let (id, code) = (self.new_row(), self.code());
            let hash = self.code_hash(&code);
            let params = (id, party, topic, &*hash, lifetime);
            let until = tx.optional::<StartCall>(params).await?.and_then(|r| r.0);
            let Some(until) = until else { continue };
            let answer = StartCallResponse {
                call_id: uuid(id)?,
                number,
                call_code: Token::parse(&code).map_err(|_| Fault::Damaged("code"))?,
                expires_at: until.0,
            };
            once.keep(&self.keys, tx, &answer).await?;
            return Ok(answer);
        }
        Err(Fault::unanswered())
    }

    /// The code proves the caller once. A wrong one is recorded, so the refusal comes after
    /// the transaction that records it.
    pub(crate) async fn check_call_code_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckCallCode>,
        request: CheckCallCodeRequest,
    ) -> Result<CheckCallCodeResponse, Halt<SupportError>> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        let staff = staff_of(admitted.principal())?;
        let settings = self.settings().await?;
        let open = seconds(settings.outgoing_call_lifetime);
        let hash = self.code_hash(request.call_code.as_str());
        let (this, once, hash) = (self, &once, &hash);
        self.boundaries.step_boundary(Boundary::new(
            "support.CheckCallCode",
            "check_call_code_now 1",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(cause(), |tx| {
                Box::pin(async move { this.use_code(tx, once, staff, hash, open).await })
            })
            .await?;
        if let Some(answer) = found {
            return Ok(answer);
        }
        self.alert_wrong_codes(ctx).await?;
        Err(Halt::Module(SupportError::CallCodeInvalid))
    }

    /// Uses the code; nothing, and a recorded attempt, where it proves nobody.
    async fn use_code(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        staff: StaffId,
        hash: &[u8],
        open: i64,
    ) -> Result<Option<CheckCallCodeResponse>, Fault> {
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(Some(first));
        }
        let by = staff.to_string();
        // The lock and the question come first: guesses on two connections are counted.
        let blocked = tx.optional::<GuessesBlocked>((&*by,)).await?;
        if blocked.and_then(|b| b.0) != Some(false) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let used = tx.optional::<UseCode>((hash, &*by, open)).await?;
        let Some((call, party)) = used else {
            tx.run::<NoteAttempt>((self.new_row(), &*by)).await?;
            return Ok(None);
        };
        self.not_conflicted(staff, party).await?;
        let answer = CheckCallCodeResponse {
            call_id: uuid(call)?,
            party_id: party_id(party)?,
        };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(Some(answer))
    }

    /// Alerts for every member of staff with three wrong codes within a day, at least once
    /// for each new attempt.
    async fn alert_wrong_codes(&self, ctx: &mut Context) -> Result<(), Fault> {
        let many = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WrongCodes>(()).await?) })
            })
            .await?;
        for (by, count) in many {
            let staff = StaffId::parse(&by).map_err(|_| Fault::Damaged("staff"))?;
            let count = u32::try_from(count).unwrap_or(u32::MAX);
            let alert = Alert::WrongCallCodes(staff, count);
            self.boundaries.step_boundary(Boundary::new(
                "support.calls",
                "alert_wrong_codes 1",
                Moment::BeforeSending,
            ));
            if self.ports.alert(alert).await.is_some() {
                self.boundaries.step_boundary(Boundary::new(
                    "support.calls",
                    "alert_wrong_codes 2",
                    Moment::BeforeStoring,
                ));
                ctx.transaction_boxed(cause(), |tx| {
                    let by = by.clone();
                    Box::pin(async move {
                        tx.run::<CodesAlerted>((&by,)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
        }
        Ok(())
    }

    /// A team lead has looked: the member of staff may check codes again. Never the own.
    pub(crate) async fn release_call_check_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReleaseCallCheck>,
        request: ReleaseCallCheckRequest,
    ) -> Result<ReleaseCallCheckResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let lead = staff_of(admitted.principal())?;
        if lead == request.staff_id {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        if request.reason_code.as_str().is_empty() {
            return Err(Fault::invalid("reasonCode"));
        }
        let (staff, lead) = (request.staff_id.to_string(), lead.to_string());
        let params = (&*staff, &*lead, request.reason_code.as_str());
        if tx.run::<LookAtBlock>(params).await? != 1 {
            return Err(Fault::not_found());
        }
        let answer = ReleaseCallCheckResponse {
            staff_id: request.staff_id,
        };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn verify_caller_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::VerifyCaller>,
        request: VerifyCallerRequest,
    ) -> Result<VerifyCallerResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff = staff_of(admitted.principal())?;
        let party = RowId::new(request.party_id.to_bytes());
        self.not_conflicted(staff, party).await?;
        let id = self.new_row();
        let by = staff.to_string();
        let lifetime = seconds(settings.outgoing_call_lifetime);
        let params = (id, party, request.reason_code.as_str(), &*by, lifetime);
        let (until,) = tx
            .optional::<RegisterCall>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        tx.run::<ServeCallback>((party,)).await?;
        let answer = VerifyCallerResponse {
            call_id: uuid(id)?,
            expires_at: until.0,
        };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn ask_call_confirmation_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AskCallConfirmation>,
        request: AskCallConfirmationRequest,
    ) -> Result<AskCallConfirmationResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff = staff_of(admitted.principal())?;
        let by = staff.to_string();
        let call = row_from(&request.call_id)?;
        // Only the own call, and only while it is open.
        let (party,) = tx
            .optional::<OpenCall>((call, &*by))
            .await?
            .ok_or_else(Fault::not_found)?;
        self.not_conflicted(staff, party).await?;
        let id = self.new_row();
        let lifetime = seconds(settings.confirm_lifetime);
        let params = (call, &*by, id, lifetime);
        let (until,) = tx
            .optional::<AskConfirmation>(params)
            .await?
            .ok_or_else(|| Fault::invalid("call_id"))?;
        let answer = AskCallConfirmationResponse {
            confirmation_id: uuid(id)?,
            expires_at: until.0,
        };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn answer_call_confirmation_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AnswerCallConfirmation>,
        request: AnswerCallConfirmationRequest,
    ) -> Result<AnswerCallConfirmationResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let party = party_of(admitted.principal())?;
        let approval = admitted.principal().evidence().approval();
        let approval =
            approval.ok_or(Fault::General(kit_errors::GeneralError::ApprovalRequired))?;
        let approval = RowId::new(approval.id().to_bytes());
        let id = row_from(&request.confirmation_id)?;
        let (word, state) = if request.confirmed {
            ("confirmed", SupportConfirmationState::Confirmed)
        } else {
            ("declined", SupportConfirmationState::Declined)
        };
        let params = (id, party, word, approval);
        if tx.run::<AnswerConfirmation>(params).await? == 0 {
            let found = tx.optional::<ConfirmationOf>((id, party)).await?;
            let Some((was, late)) = found else {
                return Err(Fault::not_found());
            };
            return Err(if was == "expired" || was == "asked" && late {
                SupportError::ConfirmationExpired.into()
            } else {
                Fault::invalid("confirmation_id")
            });
        }
        let answer = AnswerCallConfirmationResponse { state };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    /// What the app shows: only an open call of the institution is one.
    pub(crate) async fn get_call_state_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCallState>,
        _: GetCallStateRequest,
    ) -> Result<GetCallStateResponse, Fault> {
        let party = party_of(admitted.principal())?;
        let (until, asked): (Option<At>, Option<RowId>) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let until = rx.optional::<Calling>((party,)).await?.and_then(|r| r.0);
                    let asked = rx.optional::<Asked>((party,)).await?.map(|r| r.0);
                    Ok::<_, Fault>((until, asked))
                })
            })
            .await?;
        let confirmation = match asked {
            Some(_) => SupportConfirmationState::Asked,
            None => SupportConfirmationState::None,
        };
        let confirmation_id: Option<UuidText> = asked.map(uuid).transpose()?;
        Ok(GetCallStateResponse {
            institution_calling: until.is_some(),
            calling_until: until.map(|u| u.0),
            confirmation_id,
            confirmation,
        })
    }

    pub(crate) async fn request_callback_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestCallback>,
        request: RequestCallbackRequest,
    ) -> Result<RequestCallbackResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let team = settings.teams.first().ok_or_else(Fault::unanswered)?;
        let party = party_of(admitted.principal())?;
        let (from, to) = (request.wanted_from, request.wanted_to);
        if to <= from || to <= self.clock.now() {
            return Err(Fault::invalid("wanted_to"));
        }
        let open = |at: i64| hours::at(team, at).0;
        if !open(from.unix_millis()) || !open(to.unix_millis().saturating_sub(1)) {
            return Err(SupportError::OutsideHours.into());
        }
        let id = self.new_row();
        let params = (id, party, At(from), At(to), request.topic.as_str());
        tx.optional::<RequestCallback>(params).await?;
        let answer = RequestCallbackResponse {
            request_id: uuid(id)?,
            state: SupportCallbackState::Requested,
        };
        once.keep(&self.keys, tx, &answer).await?;
        Ok(answer)
    }

    /// The ends of confirmations and calls back that time brings, and what staff must get.
    pub(crate) async fn sweep_calls(&self, ctx: &mut Context) -> Result<(), Fault> {
        let now = At(self.clock.now());
        self.boundaries.step_boundary(Boundary::new(
            "support.calls",
            "sweep_calls 1",
            Moment::BeforeChange,
        ));
        let missed = ctx
            .transaction(cause(), async |tx| {
                tx.run::<ExpireConfirmations>(()).await?;
                let missed = tx.all::<MissCallbacks>((now,)).await?;
                for (request, party) in &missed {
                    let event = SupportEvent::CallbackMissed(SupportCallbackMissed {
                        party_id: party_id(*party)?,
                        request_id: uuid(*request)?,
                    });
                    kit_events::write(tx, party_id(*party)?, &event).await?;
                }
                Ok::<_, Fault>(missed.len())
            })
            .await?;
        if missed > 0 {
            // The event is stored; the alert is a hint beside it.
            self.boundaries.step_boundary(Boundary::new(
                "support.calls",
                "sweep_calls 2",
                Moment::BeforeSending,
            ));
            let _ = self.ports.alert(Alert::CallbacksMissed(missed)).await;
        }
        self.queue_callbacks(ctx).await?;
        self.alert_wrong_codes(ctx).await
    }

    async fn queue_callbacks(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<UnqueuedCallbacks>(()).await?) })
            })
            .await?;
        let mut queued = Vec::new();
        for (id, party, from, to, topic) in waiting {
            let callback = CallbackWanted {
                request: uuid(id)?,
                party: party_id(party)?,
                from: from.0,
                to: to.0,
                topic,
            };
            self.boundaries.step_boundary(Boundary::new(
                "support.calls",
                "queue_callbacks 1",
                Moment::BeforeSending,
            ));
            if self.ports.queue_callback(callback).await.is_some() {
                queued.push(id);
            }
        }
        if !queued.is_empty() {
            self.boundaries.step_boundary(Boundary::new(
                "support.calls",
                "queue_callbacks 2",
                Moment::BeforeStoring,
            ));
            ctx.transaction(cause(), async |tx| {
                tx.run::<CallbacksQueued>((&queued,)).await?;
                Ok::<_, Fault>(())
            })
            .await?;
        }
        Ok(())
    }
}

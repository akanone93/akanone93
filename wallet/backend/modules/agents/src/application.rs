// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Application, suitability, contract and training (AGT-001..006).

use kit_contract::Admitted;
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApplicationId, OutletId};

use crate::change::change;
use crate::core::{
    changed_state, money, person, prepared, preparer, read_id, record, signers, staff,
};
use crate::fault::{CHANGED, DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::queries::{
    AcceptContract, AgentByApplication, ApprovalFacts, Approve, CloseOutlets, DayTotals, Failures,
    InsertAgent, InsertAttempt, InsertOutlet, LockAgent, LockAttempts, PassTraining, PreparedBy,
    RecordCheck, RecordJson, SetPrepared, SetState, TrainingDone,
};
use crate::{
    AcceptContractRequest, AcceptContractResponse, AgentDecision, AgentError, AgentFloatLevel,
    AgentModule, AgentSupervised, AgentSupervisedOutlet, ApplyRequest, ApplyResponse,
    ApproveContractRequest, ApproveContractResponse, Class, DecideApplicationRequest,
    DecideApplicationResponse, GetAgentRequest, GetAgentResponse, GetTrainingRequest,
    GetTrainingResponse, Outside, SubmitTestRequest, SubmitTestResponse, Values, op,
};

/// The class of this code.
pub(crate) fn class_of<'v>(values: &'v Values, code: &str) -> Result<&'v Class, Fault> {
    let found = values.classes.iter().find(|class| class.code == code);
    found.ok_or_else(|| GeneralError::InvalidRequest { field: "classCode" }.into())
}

impl<O: Outside> AgentModule<O> {
    pub(crate) async fn apply_for(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Apply>,
        request: ApplyRequest,
    ) -> Result<ApplyResponse, Fault> {
        let principal = admitted.principal();
        // A person applies for the own party; the staff name the applicant.
        let party = match principal.party() {
            Some(own) if request.party_id.is_none_or(|named| named == own) => own,
            Some(_) => return Err(NOT_FOUND),
            None => {
                let party = request
                    .party_id
                    .ok_or(GeneralError::InvalidRequest { field: "partyId" })?;
                self.not_own(principal, party).await?;
                party
            }
        };
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let values = self.values().await?;
        let class = class_of(&values, request.class_code.as_str())?;
        if u32::try_from(request.wished_outlets.len()).unwrap_or(u32::MAX) > class.max_outlets {
            return Err(GeneralError::InvalidRequest {
                field: "wishedOutlets",
            }
            .into());
        }
        let application = self.outside.application(request.application_id).await?;
        let application = application.filter(|a| a.party == party).ok_or(NOT_FOUND)?;
        if !application.open_agent_application {
            return Err(GeneralError::InvalidRequest {
                field: "applicationId",
            }
            .into());
        }
        if values.one_institution
            && (request.serves_another_institution || self.outside.serves_elsewhere(party).await?)
        {
            return Err(AgentError::AgentAlreadyBound.into());
        }
        let rhythm = class.payout.code();
        let earlier = self.agent(ctx, party).await?;
        if earlier.is_some_and(|agent| agent.state != "terminated") {
            // The same request at the same time may be what has made the record.
            let bound = AgentError::AgentAlreadyBound;
            return once.known(ctx).await?.ok_or(bound.into());
        }
        let wished: Vec<_> = request
            .wished_outlets
            .iter()
            .map(|wished| {
                (
                    OutletId::new(&*self.clock, &*self.random).to_string(),
                    wished,
                )
            })
            .collect();
        let (party, application) = (party.to_string(), request.application_id.to_string());
        for (outlet, _) in &wished {
            self.boundaries.step_boundary(Boundary::new(
                "agent.Apply",
                "relation",
                Moment::BeforeSending,
            ));
            let relation = crate::Relation::OperatesOutlet;
            self.outside.relate(relation, &party, outlet).await?;
        }
        let superior = request.super_agent_id.map(|id| id.to_string());
        let (party, application, superior) = (&party, &application, superior.as_deref());
        let (request, wished, exclusive) = (&request, &wished, values.one_institution);
        let by = preparer(principal)?;
        let by = by.as_deref();
        change!(self, ctx, once, "agent.Apply", tx => {
            let row = tx.optional::<InsertAgent>((party, application, request.class_code.as_str(),
                superior, exclusive, &request.payout_account_ref.to_string(), rhythm)).await?;
            let (row,) = row.ok_or(AgentError::AgentAlreadyBound)?;
            prepared(tx, row, by).await?;
            for (id, wished) in wished {
                let location = kit_contract::Wire::write(&wished.location).to_string();
                tx.optional::<InsertOutlet>((id, row, party,
                    wished.public_name.reveal_for(&crate::core::Use),
                    wished.address_text.reveal_for(&crate::core::Use),
                    &location, "", "[]", false, "", None)).await?;
            }
            ApplyResponse { agent: record(tx, row).await? }
        })
    }

    /// The agent record for the agent and the staff; a super-agent sees a reduced view
    /// without customers and personal data (AGT-012).
    pub(crate) async fn get_record(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetAgent>,
        request: GetAgentRequest,
    ) -> Result<GetAgentResponse, Fault> {
        let principal = admitted.principal();
        let own = principal.party();
        let wanted = request.agent_id.or(own).ok_or(NOT_FOUND)?;
        let agent = self.agent(ctx, wanted).await?.ok_or(NOT_FOUND)?;
        let full = own.is_none_or(|own| own == agent.party);
        if !full && agent.superior != own {
            return Err(NOT_FOUND);
        }
        if let Some(actor) = own
            && !self
                .outside
                .has_right(actor, &wanted.to_string(), "view")
                .await?
        {
            return Err(NOT_FOUND);
        }
        let row = agent.row;
        if full {
            let agent = ctx
                .read_boxed(|tx| {
                    Box::pin(
                        async move { Ok::<_, Fault>(tx.optional::<RecordJson>((row,)).await?) },
                    )
                })
                .await?
                .ok_or(DAMAGED)?;
            let agent = crate::core::read(&agent.0)?;
            return Ok(GetAgentResponse {
                agent: Some(agent),
                supervised: None,
            });
        }
        let outlets = self.outlets(ctx, row).await?;
        let totals = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<DayTotals>((row,)).await?) })
            })
            .await?;
        let currency = self.values().await?.currency;
        let mut seen = Vec::new();
        for (outlet, state, wallet, _) in outlets {
            // Only what is recorded for today; nothing recorded is not said to be nothing.
            let day = totals.iter().find(|total| total.0 == outlet);
            seen.push(AgentSupervisedOutlet {
                outlet_id: read_id(&outlet)?,
                state: crate::core::outlet_state(&state)?,
                float_level: match wallet {
                    Some(wallet) => self.level(ctx, &outlet, read_id(&wallet)?).await?,
                    None => AgentFloatLevel::Unknown,
                },
                day_in: day.map(|d| money(&currency, d.1)).transpose()?,
                day_out: day.map(|d| money(&currency, d.2)).transpose()?,
            });
        }
        let supervised = AgentSupervised {
            agent_id: agent.party,
            class_code: crate::core::code(&agent.class)?,
            state: crate::core::agent_state(&agent.state)?,
            outlets: seen,
        };
        Ok(GetAgentResponse {
            agent: None,
            supervised: Some(supervised),
        })
    }

    pub(crate) async fn decide(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApplication>,
        request: DecideApplicationRequest,
    ) -> Result<DecideApplicationResponse, Fault> {
        let principal = admitted.principal();
        let (first, second) = staff(principal)?;
        second
            .filter(|s| *s != first)
            .ok_or(GeneralError::ApprovalRequired)?;
        self.not_own(principal, request.agent_id).await?;
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let agent = self.agent(ctx, request.agent_id).await?.ok_or(NOT_FOUND)?;
        let approve = request.decision == AgentDecision::Approve;
        if approve {
            let values = self.values().await?;
            let class = class_of(&values, &agent.class)?;
            let passed = |wanted: &String| {
                request
                    .checks
                    .iter()
                    .any(|c| c.check_code.as_str() == wanted && c.passed)
            };
            if !class.checks.iter().all(passed) || request.checks.iter().any(|c| !c.passed) {
                return Err(AgentError::ApprovalIncomplete.into());
            }
        }
        let signer = first.to_string();
        let both = signers(principal)?;
        let both = &both;
        let party = agent.party.to_string();
        let (row, state, request) = (agent.row, &agent.state, &request);
        let (signer, party) = (&signer, &party);
        change!(self, ctx, once, "agent.DecideApplication", tx => {
            tx.optional::<LockAgent>((row,)).await?;
            if approve {
                if state.as_str() != "checking" {
                    return Err(CHANGED);
                }
                for check in &request.checks {
                    tx.run::<RecordCheck>((row, check.check_code.as_str(), check.passed, signer)).await?;
                }
                tx.run::<SetPrepared>((row, both)).await?;
            } else {
                let reason = request.reason_code.as_str();
                if !matches!(state.as_str(), "applied" | "checking")
                    || tx.optional::<SetState>((row, state, "terminated", Some(reason))).await?.is_none()
                {
                    return Err(CHANGED);
                }
                tx.run::<CloseOutlets>((row,)).await?;
                changed_state(tx, party, state, "terminated", reason).await?;
            }
            DecideApplicationResponse { agent: record(tx, row).await? }
        })
    }

    pub(crate) async fn accept_contract_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptContract>,
        request: AcceptContractRequest,
    ) -> Result<AcceptContractResponse, Fault> {
        let owner = person(admitted.principal())?;
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let agent = self.agent(ctx, owner).await?.ok_or(NOT_FOUND)?;
        // A contract accepted in an old version is no accepted contract.
        if request.contract_version.as_str() != self.values().await?.contract_version {
            return Err(AgentError::ApprovalIncomplete.into());
        }
        let (row, request) = (agent.row, &request);
        change!(self, ctx, once, "agent.AcceptContract", tx => {
            let version = request.contract_version.as_str();
            tx.optional::<AcceptContract>((row, version)).await?.ok_or(CHANGED)?;
            AcceptContractResponse { agent: record(tx, row).await? }
        })
    }

    /// The last of the steps before approval (AGT-003).
    pub(crate) async fn approve_contract_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveContract>,
        request: ApproveContractRequest,
    ) -> Result<ApproveContractResponse, Fault> {
        let principal = admitted.principal();
        let (first, second) = staff(principal)?;
        let second = second
            .filter(|s| *s != first)
            .ok_or(GeneralError::ApprovalRequired)?;
        self.not_own(principal, request.agent_id).await?;
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let agent = self.agent(ctx, request.agent_id).await?.ok_or(NOT_FOUND)?;
        let values = self.values().await?;
        let class = class_of(&values, &agent.class)?;
        let current = request.contract_version.as_str() == values.contract_version;
        if !current || !self.outside.screened_clear(agent.party).await? {
            return Err(AgentError::ApprovalIncomplete.into());
        }
        let signers = format!("{first},{second}");
        let (row, version) = (agent.row, request.contract_version.as_str());
        let (facts, prepared) = ctx
            .read_boxed(|tx| {
                let signers = signers.as_str();
                Box::pin(async move {
                    let facts = tx.optional::<ApprovalFacts>((row, Some(version))).await?;
                    let prepared = tx.optional::<PreparedBy>((row, signers)).await?;
                    Ok::<_, Fault>((facts, prepared))
                })
            })
            .await?;
        approvable(facts, prepared)?;
        if let Some(superior) = agent.superior {
            self.boundaries.step_boundary(Boundary::new(
                "agent.ApproveContract",
                "relation",
                Moment::BeforeSending,
            ));
            let relation = crate::Relation::SuperAgentOf;
            self.outside
                .relate(relation, &superior.to_string(), &agent.party.to_string())
                .await?;
        }
        let party = agent.party.to_string();
        let (request, signers, party) = (&request, &signers, &party);
        let (deposit, currency) = (class.deposit_minor, &values.currency);
        change!(self, ctx, once, "agent.ApproveContract", tx => {
            tx.optional::<LockAgent>((row,)).await?;
            let version = request.contract_version.as_str();
            let facts = tx.optional::<ApprovalFacts>((row, Some(version))).await?;
            approvable(facts, tx.optional::<PreparedBy>((row, signers)).await?)?;
            let currency = deposit.map(|_| currency.as_str());
            tx.optional::<Approve>((row, signers, deposit, currency)).await?.ok_or(CHANGED)?;
            changed_state(tx, party, "checking", "approved", "approved").await?;
            if deposit.is_none() {
                tx.optional::<SetState>((row, "approved", "training", None)).await?;
                changed_state(tx, party, "approved", "training", "no_deposit").await?;
            }
            ApproveContractResponse { agent: record(tx, row).await? }
        })
    }

    pub(crate) async fn training(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetTraining>,
        request: GetTrainingRequest,
    ) -> Result<GetTrainingResponse, Fault> {
        let learner = person(admitted.principal())?;
        let values = self.values().await?;
        let course = self
            .outside
            .course(request.language.as_str())
            .await?
            .ok_or(NOT_FOUND)?;
        let party = learner.to_string();
        let (done, failed, next) = ctx
            .read_boxed(|tx| {
                let party = &party;
                let values = &values;
                Box::pin(async move {
                    let done = tx.optional::<TrainingDone>((party,)).await?;
                    let params = (
                        party.as_str(),
                        i64::from(values.test_attempts),
                        values.test_wait_seconds,
                    );
                    let (failed, next) = tx.optional::<Failures>(params).await?.ok_or(DAMAGED)?;
                    Ok::<_, Fault>((done, failed, next))
                })
            })
            .await?;
        let (passed, due) = done.unwrap_or((None, None));
        let language = |l: &String| kit_contract::Language::parse(l).map_err(|_| DAMAGED);
        Ok(GetTrainingResponse {
            course_version: crate::core::code(&course.version)?,
            languages: course
                .languages
                .iter()
                .map(language)
                .collect::<Result<_, _>>()?,
            question_codes: course
                .questions
                .iter()
                .map(|q| crate::core::code(q))
                .collect::<Result<_, _>>()?,
            passed_at: passed.map(|at| at.0),
            due_at: due.map(|at| at.0),
            failed_attempts: u32::try_from(failed).unwrap_or(u32::MAX),
            next_attempt_at: next.map(|at| at.0),
        })
    }

    /// Records an attempt; after too many failures the next one waits (AGT-006).
    pub(crate) async fn test_attempt(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitTest>,
        request: SubmitTestRequest,
    ) -> Result<SubmitTestResponse, Fault> {
        let learner = person(admitted.principal())?;
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        let answers: Vec<_> = request
            .answers
            .iter()
            .map(|a| {
                (
                    a.question_code.as_str().to_owned(),
                    a.answer_code.as_str().to_owned(),
                )
            })
            .collect();
        let version = request.course_version.as_str();
        let score = self.outside.grade(version, &answers).await?;
        let score = score.filter(|s| *s <= 100).ok_or(NOT_FOUND)?;
        let passed = score >= values.pass_mark;
        let number = i32::try_from(score).map_err(|_| DAMAGED)?;
        let party = learner.to_string();
        let (party, values) = (&party, &values);
        let answer = change!(self, ctx, once, "agent.SubmitTest", tx => {
            tx.optional::<LockAttempts>((party,)).await?;
            if failures(tx, party, values).await?.1.is_some() {
                return Err(AgentError::TrainingRequired.into());
            }
            tx.run::<InsertAttempt>((party, version, number, passed)).await?;
            if passed {
                tx.run::<PassTraining>((party, values.training_validity_seconds)).await?;
            }
            let next = failures(tx, party, values).await?.1;
            SubmitTestResponse { passed, score_percent: score, next_attempt_at: next.map(|at| at.0) }
        })?;
        self.advance(ctx, learner).await?;
        Ok(answer)
    }

    /// What `onboarding` tells about an application: `completed` starts the checks, every
    /// other end stops the record (AGT-001). The same news again changes nothing.
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn onboarding_ended(
        &self,
        ctx: &mut Context,
        application: ApplicationId,
        completed: bool,
    ) -> crate::Answer<()> {
        let application = application.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "agent.OnboardingEnded",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(kit_db::Cause::operation("agent.OnboardingEnded"), |tx| {
            let application = &application;
            Box::pin(async move {
                let found = tx.optional::<AgentByApplication>((application,)).await?;
                let Some((row, party, state)) = found else {
                    return Ok::<_, Fault>(());
                };
                let (new, reason) = match (completed, state.as_str()) {
                    (true, "applied") => ("checking", "identified"),
                    (false, "applied" | "checking") => ("terminated", "identification_failed"),
                    _ => return Ok(()),
                };
                if tx
                    .optional::<SetState>((row, &state, new, Some(reason)))
                    .await?
                    .is_some()
                {
                    if !completed {
                        tx.run::<CloseOutlets>((row,)).await?;
                    }
                    changed_state(tx, &party, &state, new, reason).await?;
                }
                Ok(())
            })
        })
        .await
        .map_err(|_| crate::Unanswered)
    }
}

async fn failures(
    tx: &mut kit_db::Tx<'_>,
    party: &str,
    values: &Values,
) -> Result<(i64, Option<At>), Fault> {
    let attempts = i64::from(values.test_attempts);
    let params = (party, attempts, values.test_wait_seconds);
    tx.optional::<Failures>(params).await?.ok_or(DAMAGED)
}

/// Whether these two may approve now: who prepared does not, and every part is there (AGT-003).
fn approvable(
    facts: Option<(bool, bool, bool, bool)>,
    prepared: Option<(bool,)>,
) -> Result<(), Fault> {
    let (suitable, accepted, visited, _) = facts.ok_or(DAMAGED)?;
    if prepared != Some((false,)) {
        return Err(GeneralError::NotAllowed.into());
    }
    if suitable && accepted && visited {
        Ok(())
    } else {
        Err(AgentError::ApprovalIncomplete.into())
    }
}

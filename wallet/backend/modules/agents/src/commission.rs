// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Commission (AGT-072, AGT-073, AGT-075). `movement` pays; this module says what is due.

use kit_contract::{Admitted, Principal, Token};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId};

use crate::core::{money, person, read, read_id, tell};
use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::queries::{ClawBack, CommissionPage, MakePayouts, PaidOut, StatementLines, Unpaid};
use crate::{
    AgentCommissionPaid, AgentEvent, AgentModule, Answer, GetCommissionRequest,
    GetCommissionResponse, GetStatementRequest, GetStatementResponse, Outside, Unanswered, Values,
};

impl<O: Outside> AgentModule<O> {
    /// The agent whose figures are asked: the own ones, or for the staff the named record.
    async fn figures_of(
        &self,
        principal: &Principal,
        named: Option<PartyId>,
    ) -> Result<PartyId, Fault> {
        if principal.party().is_some() {
            let own = person(principal)?;
            return if named.is_none_or(|n| n == own) {
                Ok(own)
            } else {
                Err(NOT_FOUND)
            };
        }
        let agent = named.ok_or(GeneralError::InvalidRequest { field: "agentId" })?;
        self.not_own(principal, agent).await?;
        Ok(agent)
    }

    pub(crate) async fn commission_of<A>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<A>,
        r: GetCommissionRequest,
    ) -> Result<GetCommissionResponse, Fault>
    where
        A: kit_contract::Declared,
    {
        let agent = self.figures_of(admitted.principal(), r.agent_id).await?;
        let agent = agent.to_string();
        let after = r.page_token.as_ref().map(Token::as_str);
        if after.is_some_and(|t| kit_contract::UuidText::parse(t).is_err()) {
            return Err(GeneralError::InvalidRequest { field: "pageToken" }.into());
        }
        let found = ctx
            .read_boxed(|tx| {
                let params = (&*agent, after);
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<CommissionPage>(params).await?) },
                )
            })
            .await?;
        read(&found.ok_or(DAMAGED)?.0)
    }

    pub(crate) async fn statement_of<A>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<A>,
        r: GetStatementRequest,
    ) -> Result<GetStatementResponse, Fault>
    where
        A: kit_contract::Declared,
    {
        let agent = self.figures_of(admitted.principal(), r.agent_id).await?;
        let offset = self.values().await?.utc_offset_seconds;
        let (id, period) = (agent.to_string(), r.period.to_string());
        let now = At(self.clock.now());
        let found = ctx
            .read_boxed(|tx| {
                let params = (&*id, &*period, now, offset);
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<StatementLines>(params).await?) },
                )
            })
            .await?;
        let lines = found.and_then(|(lines,)| lines);
        let lines = lines.ok_or(GeneralError::InvalidRequest { field: "period" })?;
        let document = self.outside.statement(agent, &period, &lines).await?;
        Ok(GetStatementResponse {
            document_id: kit_contract::EntityRef::parse(&document).map_err(|_| DAMAGED)?,
        })
    }

    /// Takes back the commission of a reversed movement (AGT-072). A second time changes
    /// nothing.
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn movement_reversed(&self, ctx: &mut Context, movement: MovementId) -> Answer<()> {
        let offset = self
            .values()
            .await
            .map_err(|_| Unanswered)?
            .utc_offset_seconds;
        let (movement, now) = (movement.to_string(), At(self.clock.now()));
        self.boundaries.step_boundary(Boundary::new(
            "agent.MovementReversed",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.MovementReversed"), |tx| {
            let movement = &movement;
            Box::pin(async move {
                let params = (&**movement, now, offset);
                Ok::<_, Fault>(tx.optional::<ClawBack>(params).await.map(|_| ())?)
            })
        })
        .await
        .map_err(|_| Unanswered)
    }

    /// One payout for each agent and period; a repeat asks for the same payout (AGT-073).
    pub(crate) async fn payouts(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        let (now, offset) = (At(self.clock.now()), values.utc_offset_seconds);
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "payouts", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            Box::pin(async move {
                tx.optional::<MakePayouts>((now, offset, page)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let unpaid = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<Unpaid>((page,)).await?) })
            })
            .await?;
        for (payout, agent, currency, amount) in unpaid {
            self.pay(ctx, &payout, read_id(&agent)?, money(&currency, amount)?)
                .await?;
        }
        Ok(())
    }

    async fn pay(
        &self,
        ctx: &mut Context,
        payout: &str,
        agent: PartyId,
        amount: kit_money::Money,
    ) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "pay", Moment::BeforeSending));
        // Nothing where `movement` refuses; the payout waits and is asked again.
        let Some(movement) = self.outside.pay_commission(payout, agent, amount).await? else {
            return Ok(());
        };
        let moved = movement.to_string();
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "paid", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            let moved = &moved;
            Box::pin(async move {
                let found = tx.optional::<PaidOut>((payout, moved)).await?;
                if let Some((Some(_), Some(period))) = found {
                    let event = AgentCommissionPaid {
                        agent_id: agent,
                        period: crate::core::code(&period)?,
                        amount,
                        movement_id: movement,
                    };
                    tell(tx, &agent.to_string(), AgentEvent::CommissionPaid(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The lists of staff (AGT-111). The permission is checked when the call is let in.

use kit_contract::Admitted;
use kit_db::{At, Context};
use kit_errors::GeneralError;

use crate::core::read;
use crate::fault::{DAMAGED, Fault};
use crate::queries::{AgentsPage, OutletsPage, VisitsPage};
use crate::{
    AgentModule, ListAgentsRequest, ListAgentsResponse, ListOutletsRequest, ListOutletsResponse,
    ListVisitsRequest, ListVisitsResponse, Outside, op,
};

fn page_token() -> Fault {
    let field = "pageToken";
    GeneralError::InvalidRequest { field }.into()
}

impl<O: Outside> AgentModule<O> {
    pub(crate) async fn list_agents_of(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListAgents>,
        r: ListAgentsRequest,
    ) -> Result<ListAgentsResponse, Fault> {
        let after = match &r.page_token {
            Some(token) => token.as_str().parse::<i64>().map_err(|_| page_token())?,
            None => 0,
        };
        let state = r.state.map(crate::AgentState::code);
        let class = r.class_code.as_ref().map(kit_contract::Code::as_str);
        let due = r.training_due_before.map(At);
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let params = (state, class, due, after);
                    Ok::<_, Fault>(tx.optional::<AgentsPage>(params).await?)
                })
            })
            .await?;
        read(&found.ok_or(DAMAGED)?.0)
    }

    pub(crate) async fn list_outlets_of(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListOutlets>,
        r: ListOutletsRequest,
    ) -> Result<ListOutletsResponse, Fault> {
        let after = r
            .page_token
            .as_ref()
            .map_or("", kit_contract::Token::as_str);
        let state = r.state.map(crate::AgentOutletState::code);
        let agent = r.agent_id.map(|a| a.to_string());
        let found = ctx
            .read_boxed(|tx| {
                let agent = agent.as_deref();
                Box::pin(async move {
                    let params = (state, agent, after);
                    Ok::<_, Fault>(tx.optional::<OutletsPage>(params).await?)
                })
            })
            .await?;
        read(&found.ok_or(DAMAGED)?.0)
    }

    pub(crate) async fn list_visits_of(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::ListVisits>,
        r: ListVisitsRequest,
    ) -> Result<ListVisitsResponse, Fault> {
        let after = r
            .page_token
            .as_ref()
            .map(|t| kit_contract::UuidText::parse(t.as_str()).map_err(|_| page_token()))
            .transpose()?;
        let outlet = r.outlet_id.map(|o| o.to_string());
        let from = r.from_date.map(|d| d.to_string());
        let found = ctx
            .read_boxed(|tx| {
                let (outlet, from) = (outlet.as_deref(), from.as_deref());
                let after = after.as_ref().map(kit_contract::UuidText::as_str);
                Box::pin(async move {
                    let params = (outlet, from, after);
                    Ok::<_, Fault>(tx.optional::<VisitsPage>(params).await?)
                })
            })
            .await?;
        read(&found.ok_or(DAMAGED)?.0)
    }
}

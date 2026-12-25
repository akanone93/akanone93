// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connectors and the call log in pages (§8).

use kit_contract::Module;
use kit_db::{At, Context};

use crate::decode::parsed;
use crate::fault::Fault;
use crate::items::page;
use crate::module::ConnectorModule;
use crate::queries::{ListCallsQuery, ListConnectorsQuery};
use crate::records::{row, uuid};
use crate::registry::read_json;
use crate::{
    ConnectorAnswerClass, ConnectorCallState, ConnectorStatus, ListCallsRequest, ListCallsResponse,
    ListConnectorsRequest, ListConnectorsResponse,
};

impl ConnectorModule {
    /// Adds the slots that this instance holds for a connector, which the database does not
    /// know.
    pub(crate) fn with_slots(&self, mut status: ConnectorStatus) -> ConnectorStatus {
        let (used, total) = self.slots_of(status.connector_id.as_str());
        status.slots_used = used;
        status.slots_total = total;
        status
    }

    pub(crate) async fn connectors(
        &self,
        ctx: &mut Context,
        request: &ListConnectorsRequest,
    ) -> Result<ListConnectorsResponse, Fault> {
        let size = page(request.page_size)?;
        let kind = request.r#type.as_ref().map(kit_contract::Code::as_str);
        let after = request.page_token.as_ref().map(kit_contract::Token::as_str);
        let limit = i64::try_from(size.saturating_add(1)).map_err(|_| Fault::Damaged)?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move {
                Ok::<_, Fault>(rx.all::<ListConnectorsQuery>((kind, after, limit)).await?)
            })
        });
        let mut found = found.await?;
        let more = found.len() > size;
        found.truncate(size);
        let next = found.last().filter(|_| more).map(|r| parsed(&r.0));
        let connectors = found
            .iter()
            .map(|r| {
                let status = read_json(r.1.as_deref().ok_or(Fault::Damaged)?)?;
                Ok(self.with_slots(status))
            })
            .collect::<Result<_, Fault>>()?;
        Ok(ListConnectorsResponse {
            connectors,
            next_page_token: next.transpose()?,
            as_of: self.0.clock.now(),
        })
    }

    /// The call log; a module sees only the calls it owns.
    pub(crate) async fn calls(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        request: &ListCallsRequest,
    ) -> Result<ListCallsResponse, Fault> {
        let size = page(request.page_size)?;
        let after = request.page_token.as_ref().map(|t| row(t.as_str()));
        let after = after.transpose()?;
        let movement = request.movement_id.map(|m| m.to_string());
        let movement = movement.as_deref();
        let owner = module.map(Module::name);
        let limit = i64::try_from(size.saturating_add(1)).map_err(|_| Fault::Damaged)?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move {
                let filters = (
                    request
                        .connector_id
                        .as_ref()
                        .map(kit_contract::Code::as_str),
                    request.state.map(ConnectorCallState::code),
                    request.class.map(ConnectorAnswerClass::code),
                    movement,
                    request.from.map(At),
                    request.until.map(At),
                    after,
                    owner,
                    limit,
                );
                Ok::<_, Fault>(rx.all::<ListCallsQuery>(filters).await?)
            })
        });
        let mut found = found.await?;
        let more = found.len() > size;
        found.truncate(size);
        let next = found.last().filter(|_| more).map(|r| parsed(&uuid(r.0)));
        let calls = found
            .iter()
            .map(|r| read_json(r.1.as_deref().ok_or(Fault::Damaged)?))
            .collect::<Result<_, _>>()?;
        Ok(ListCallsResponse {
            calls,
            next_page_token: next.transpose()?,
            as_of: self.0.clock.now(),
        })
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Outlets, visits, devices and codes (AGT-020, AGT-024, AGT-026).

use kit_contract::{Admitted, Wire};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{OutletId, QrCodeId};

use crate::change::change;
use crate::core::{Need, Use, outlet_record, person, prepared, preparer, staff, tell};
use crate::fault::{CHANGED, DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::queries::{
    Bind, DecideMove, InsertOutlet, InsertVisit, IssueCode, LockAgent, LockRow, MoveFacts,
    OutletCount, RequestMove, Unbind, UpdateOutlet, VoidCodes,
};
use crate::{
    AddOutletRequest, AddOutletResponse, AgentBinding, AgentCashClass, AgentDecision,
    AgentDeviceAction, AgentError, AgentEvent, AgentModule, AgentOutletMoved, AgentVisit,
    AgentVisitResult, BindDeviceRequest, BindDeviceResponse, DecideOutletMoveRequest,
    DecideOutletMoveResponse, Outside, RecordVisitRequest, RecordVisitResponse, Relation,
    ReplaceOutletCodeRequest, ReplaceOutletCodeResponse, RequestOutletMoveRequest,
    RequestOutletMoveResponse, UpdateOutletRequest, UpdateOutletResponse, op,
};

/// The words of a list as one text; the queries make an array of it.
pub(crate) fn words(list: impl Iterator<Item = &'static str>) -> String {
    list.collect::<Vec<_>>().join(",")
}

impl<O: Outside> AgentModule<O> {
    pub(crate) async fn add_outlet_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddOutlet>,
        request: AddOutletRequest,
    ) -> Result<AddOutletResponse, Fault> {
        let principal = admitted.principal();
        let owner = match principal.party() {
            Some(own) if request.agent_id.is_none_or(|named| named == own) => own,
            Some(_) => return Err(NOT_FOUND),
            None => {
                let named = request
                    .agent_id
                    .ok_or(GeneralError::InvalidRequest { field: "agentId" })?;
                self.not_own(principal, named).await?;
                named
            }
        };
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let agent = self.agent(ctx, owner).await?.ok_or(NOT_FOUND)?;
        if matches!(
            agent.state.as_str(),
            "suspended" | "terminating" | "terminated"
        ) {
            return Err(AgentError::OutletNotAvailable.into());
        }
        let values = self.values().await?;
        self.class_services(ctx, &values, agent.row, &agent.class, &request.services)
            .await?;
        let most = i64::from(crate::application::class_of(&values, &agent.class)?.max_outlets);
        let row = agent.row;
        let count = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<OutletCount>((row,)).await?) })
            })
            .await?;
        if count.ok_or(DAMAGED)?.0 >= most {
            // The same request at the same time may be what has filled the last place.
            let full = GeneralError::InvalidRequest { field: "agentId" };
            return once.known(ctx).await?.ok_or(full.into());
        }
        let id = OutletId::new(&*self.clock, &*self.random).to_string();
        let party = owner.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "agent.AddOutlet",
            "relation",
            Moment::BeforeSending,
        ));
        self.outside
            .relate(Relation::OperatesOutlet, &party, &id)
            .await?;
        let location = request.location.write().to_string();
        let hours =
            serde_json::Value::Array(request.hours.iter().map(Wire::write).collect()).to_string();
        let services = words(request.services.iter().map(|s| s.code()));
        let languages = request
            .languages
            .iter()
            .map(kit_contract::Language::as_str)
            .collect::<Vec<_>>()
            .join(",");
        let ussd = request.ussd_phone_ref.map(|r| r.to_string());
        let (row, request, id, party) = (agent.row, &request, &id, &party);
        let (location, hours, services, languages, ussd) =
            (&location, &hours, &services, &languages, &ussd);
        let by = preparer(principal)?;
        let by = by.as_deref();
        change!(self, ctx, once, "agent.AddOutlet", tx => {
            tx.optional::<LockAgent>((row,)).await?;
            prepared(tx, row, by).await?;
            if tx.optional::<OutletCount>((row,)).await?.ok_or(DAMAGED)?.0 >= most {
                return Err(GeneralError::InvalidRequest { field: "agentId" }.into());
            }
            tx.optional::<InsertOutlet>((id, row, party,
                request.public_name.reveal_for(&Use), request.address_text.reveal_for(&Use),
                location, services, hours, request.accessible, languages, ussd.as_deref())).await?;
            AddOutletResponse { outlet: outlet_record(tx, id).await? }
        })
    }

    pub(crate) async fn update_outlet_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::UpdateOutlet>,
        request: UpdateOutletRequest,
    ) -> Result<UpdateOutletResponse, Fault> {
        let principal = admitted.principal();
        let outlet = match principal.party() {
            Some(_) => {
                self.outlet_for(ctx, principal, request.outlet_id, Need::Owner)
                    .await?
            }
            None => {
                self.outlet_for_staff(ctx, principal, request.outlet_id)
                    .await?
            }
        };
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        self.class_services(ctx, &values, outlet.row, &outlet.class, &request.services)
            .await?;
        let services = (!request.services.is_empty())
            .then(|| words(request.services.iter().map(|s| s.code())));
        let hours = (!request.hours.is_empty()).then(|| {
            serde_json::Value::Array(request.hours.iter().map(Wire::write).collect()).to_string()
        });
        let languages = (!request.languages.is_empty()).then(|| {
            request
                .languages
                .iter()
                .map(kit_contract::Language::as_str)
                .collect::<Vec<_>>()
                .join(",")
        });
        let id = request.outlet_id.to_string();
        let (id, request, services, hours, languages) =
            (&id, &request, &services, &hours, &languages);
        let by = preparer(principal)?;
        let (row, by) = (outlet.row, by.as_deref());
        change!(self, ctx, once, "agent.UpdateOutlet", tx => {
            prepared(tx, row, by).await?;
            let name = request.public_name.as_ref().map(|n| n.reveal_for(&Use).as_str());
            tx.optional::<UpdateOutlet>((id, name, services.as_deref(), hours.as_deref(),
                request.accessible, languages.as_deref(), request.cash_class.map(AgentCashClass::code)))
                .await?.ok_or(CHANGED)?;
            UpdateOutletResponse { outlet: outlet_record(tx, id).await? }
        })
    }

    /// The outlet keeps its old place until staff decide (AGT-024).
    pub(crate) async fn request_move(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestOutletMove>,
        request: RequestOutletMoveRequest,
    ) -> Result<RequestOutletMoveResponse, Fault> {
        let principal = admitted.principal();
        let outlet = match principal.party() {
            Some(_) => {
                self.outlet_for(ctx, principal, request.outlet_id, Need::Owner)
                    .await?
            }
            None => {
                self.outlet_for_staff(ctx, principal, request.outlet_id)
                    .await?
            }
        };
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let id = request.outlet_id.to_string();
        let location = request.location.write().to_string();
        let (id, request, location) = (&id, &request, &location);
        let by = preparer(principal)?;
        let (row, by) = (outlet.row, by.as_deref());
        change!(self, ctx, once, "agent.RequestOutletMove", tx => {
            prepared(tx, row, by).await?;
            let address = request.address_text.reveal_for(&Use);
            tx.optional::<RequestMove>((id, address, location)).await?.ok_or(CHANGED)?;
            RequestOutletMoveResponse { outlet: outlet_record(tx, id).await? }
        })
    }

    /// A move needs a passed visit of the new place or evidence.
    pub(crate) async fn decide_move(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideOutletMove>,
        request: DecideOutletMoveRequest,
    ) -> Result<DecideOutletMoveResponse, Fault> {
        self.outlet_for_staff(ctx, admitted.principal(), request.outlet_id)
            .await?;
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let approve = request.decision == AgentDecision::Approve;
        let id = request.outlet_id.to_string();
        let visit = request.visit_id.as_ref().map(ToString::to_string);
        let (outlet_id, id, visit, request) = (request.outlet_id, &id, &visit, &request);
        change!(self, ctx, once, "agent.DecideOutletMove", tx => {
            tx.optional::<LockRow>((id,)).await?;
            let facts = tx.optional::<MoveFacts>((id, visit.as_deref())).await?.ok_or(NOT_FOUND)?;
            let (old, Some(new), visited) = facts else { return Err(CHANGED) };
            if approve && !visited && request.evidence.is_empty() {
                return Err(AgentError::ApprovalIncomplete.into());
            }
            tx.optional::<DecideMove>((id, approve)).await?.ok_or(CHANGED)?;
            if approve {
                let moved = AgentOutletMoved {
                    outlet_id,
                    old_location: crate::core::read(&old)?,
                    new_location: crate::core::read(&new)?,
                };
                tell(tx, id, AgentEvent::OutletMoved(moved)).await?;
            }
            DecideOutletMoveResponse { outlet: outlet_record(tx, id).await? }
        })
    }

    pub(crate) async fn visit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RecordVisit>,
        request: RecordVisitRequest,
    ) -> Result<RecordVisitResponse, Fault> {
        let principal = admitted.principal();
        let (signer, _) = staff(principal)?;
        self.not_own(principal, request.agent_id).await?;
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let agent = self.agent(ctx, request.agent_id).await?.ok_or(NOT_FOUND)?;
        if let Some(outlet) = request.outlet_id
            && self.outlet_for_staff(ctx, principal, outlet).await?.row != agent.row
        {
            return Err(NOT_FOUND);
        }
        let located = request.location.is_some();
        if request.result == AgentVisitResult::Passed
            && (!located || request.photographs.is_empty())
        {
            return Err(AgentError::ApprovalIncomplete.into());
        }
        let photographs = request
            .photographs
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let outlet = request.outlet_id.map(|o| o.to_string());
        let (signer, note) = (signer.to_string(), request.note_ref.map(|n| n.to_string()));
        let (date, party, row) = (
            request.planned_date.to_string(),
            request.agent_id,
            agent.row,
        );
        let (request, outlet, signer, note, date, photographs) =
            (&request, &outlet, &signer, &note, &date, &photographs);
        let answer = change!(self, ctx, once, "agent.RecordVisit", tx => {
            prepared(tx, row, Some(signer)).await?;
            let visit = tx.optional::<InsertVisit>((row, outlet.as_deref(), request.kind.code(),
                request.result.code(), date, signer, photographs, located, note.as_deref())).await?;
            let visit_id = kit_contract::UuidText::parse(&visit.ok_or(DAMAGED)?.0).map_err(|_| DAMAGED)?;
            RecordVisitResponse { visit: AgentVisit { visit_id, agent_id: party,
                outlet_id: request.outlet_id, kind: request.kind, result: request.result,
                planned_date: request.planned_date } }
        })?;
        self.advance(ctx, party).await?;
        Ok(answer)
    }

    /// One device serves one outlet at a time (AGT-020).
    pub(crate) async fn bind(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::BindDevice>,
        request: BindDeviceRequest,
    ) -> Result<BindDeviceResponse, Fault> {
        let principal = admitted.principal();
        let outlet = match principal.party() {
            Some(_) => {
                self.outlet_for(ctx, principal, request.outlet_id, Need::Owner)
                    .await?
            }
            None => {
                self.outlet_for_staff(ctx, principal, request.outlet_id)
                    .await?
            }
        };
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let by = match principal.party() {
            Some(_) => person(principal)?.to_string(),
            None => staff(principal)?.0.to_string(),
        };
        let bind = request.action == AgentDeviceAction::Bind;
        if bind && (outlet.state == "closed" || outlet.agent_state == "suspended") {
            return Err(AgentError::OutletNotAvailable.into());
        }
        let (id, device) = (request.outlet_id.to_string(), request.device_id.to_string());
        let (outlet_id, device_id) = (request.outlet_id, request.device_id);
        let (id, device, by) = (&id, &device, &by);
        let staffed = preparer(principal)?;
        let (row, staffed) = (outlet.row, staffed.as_deref());
        let answer = change!(self, ctx, once, "agent.BindDevice", tx => {
            prepared(tx, row, staffed).await?;
            let (bound_at, unbound_at) = if bind {
                let at = tx.optional::<Bind>((device, id, by)).await?;
                (at.ok_or(GeneralError::InvalidRequest { field: "deviceId" })?.0, None)
            } else {
                let ended = tx.optional::<Unbind>((device, id)).await?.ok_or(NOT_FOUND)?;
                (ended.0, Some(ended.1))
            };
            let at = |text: &str| crate::core::read::<kit_ids::Instant>(&format!("\"{text}\""));
            BindDeviceResponse { binding: AgentBinding { device_id, outlet_id,
                bound_at: at(&bound_at)?, unbound_at: unbound_at.as_deref().map(at).transpose()? } }
        })?;
        self.advance(ctx, outlet.agent).await?;
        Ok(answer)
    }

    pub(crate) async fn replace_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReplaceOutletCode>,
        request: ReplaceOutletCodeRequest,
    ) -> Result<ReplaceOutletCodeResponse, Fault> {
        let principal = admitted.principal();
        let outlet = match principal.party() {
            Some(_) => {
                self.outlet_for(ctx, principal, request.outlet_id, Need::Owner)
                    .await?
            }
            None => {
                self.outlet_for_staff(ctx, principal, request.outlet_id)
                    .await?
            }
        };
        let once = Once::of(admitted, &request)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let code_id = QrCodeId::new(&*self.clock, &*self.random);
        let (id, text) = (request.outlet_id.to_string(), code_id.to_string());
        let (id, text) = (&id, &text);
        let by = preparer(principal)?;
        let (row, by) = (outlet.row, by.as_deref());
        let answer = change!(self, ctx, once, "agent.ReplaceOutletCode", tx => {
            prepared(tx, row, by).await?;
            tx.optional::<LockRow>((id,)).await?;
            tx.run::<VoidCodes>((id,)).await?;
            let at = tx.optional::<IssueCode>((text, id)).await?.ok_or(DAMAGED)?.0;
            ReplaceOutletCodeResponse { code_id, issued_at: crate::core::read(&format!("\"{at}\""))? }
        })?;
        self.advance(ctx, outlet.agent).await?;
        Ok(answer)
    }
}

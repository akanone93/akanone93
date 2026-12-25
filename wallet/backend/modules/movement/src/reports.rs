// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the outside and the staff tell of a movement that has left: the signed statement of a
//! connector (`movement.ReportResult`) and the decision of two persons with evidence
//! (`movement.Resolve`). Both only store a verdict in the transaction of the call; the job
//! books it.

use kit_contract::{Admitted, Approval, Caller};
use kit_db::{Digest, Tx};
use kit_errors::GeneralError;
use kit_ids::MovementId;

use crate::booking::key_bytes;
use crate::engine::{Fault, outbound, row};
use crate::outbound::{Answer, Class, Request};
use crate::queries::Settle;
use crate::quote::code;
use crate::stored::{Stored, load};
use crate::{
    Engine, MovementError, MovementResult, MovementStanding, ReportResultRequest,
    ReportResultResponse, ResolveRequest, ResolveResponse, op,
};

/// A movement that left; any other is answered as one that does not exist.
async fn gone(tx: &mut Tx<'_>, id: MovementId) -> Result<Stored, Fault> {
    let unknown = || Fault::General(GeneralError::NotFound);
    let stored = load(tx, id).await?.ok_or_else(unknown)?;
    let left = outbound(stored.movement.movement_type.as_str()) && stored.movement.route.is_some();
    if left { Ok(stored) } else { Err(unknown()) }
}

impl Engine {
    /// A result of a connector with its signed statement. What the statement says counts; the
    /// request must say the same. A repeat has no second effect (MOV-027), and a result
    /// against a final state changes nothing and is raised (MOV-026).
    ///
    /// # Errors
    /// `EvidenceMissing` without a genuine statement of the calling connector, `NotFound` and
    /// a malformed request. A module reports on no type that is built.
    pub(crate) async fn report_result(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReportResult>,
        request: ReportResultRequest,
    ) -> Result<ReportResultResponse, Fault> {
        let principal = admitted.principal();
        if principal.caller() != Caller::Connector {
            return Err(MovementError::TypeNotAvailable.into());
        }
        if request.amount.is_some() || !request.last && request.result != MovementResult::Unknown {
            return Err(Fault::invalid("amount"));
        }
        let outbound = self.outbound.as_ref();
        let outbound = outbound.ok_or(MovementError::EvidenceMissing)?;
        let name = principal.name();
        let statement = request.statement.as_ref();
        let answer = statement
            .and_then(|statement| outbound.network.read(&name, statement.as_str()))
            .filter(|answer| answer.connector == name)
            .ok_or(MovementError::EvidenceMissing)?;
        let says = matches!(
            (request.result, answer.class),
            (MovementResult::Confirmed, Class::Done)
                | (MovementResult::Refused, Class::Refused)
                | (MovementResult::Unknown, Class::Unknown | Class::Accepted)
        );
        if !says {
            return Err(Fault::invalid("result"));
        }
        let stored = gone(tx, request.movement_id).await?;
        // Only the connector that carries the request learns anything of it.
        if stored
            .movement
            .route
            .as_ref()
            .map(kit_contract::Code::as_str)
            != Some(name.as_str())
        {
            return Err(Fault::General(GeneralError::NotFound));
        }
        let id = stored.movement.movement_id;
        self.judge(tx, id, "callback", &answer).await?;
        Ok(ReportResultResponse {
            standing: MovementStanding {
                movement_id: id,
                state: stored.movement.state,
                outcome: stored.movement.outcome,
                reason: stored.movement.reason,
            },
        })
    }

    /// Two persons of the staff settle an outcome that stayed unknown, with the statement or
    /// line of the external system behind their first reference (MOV-025).
    ///
    /// # Errors
    /// `EvidenceMissing` without that proof, `NotAllowed` while the outcome is not old enough
    /// or not unknown, `NotFound` and a malformed request.
    pub(crate) async fn resolve(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Resolve>,
        request: ResolveRequest,
    ) -> Result<ResolveResponse, Fault> {
        admitted
            .demand(&[Approval::FourEyes, Approval::Reason])
            .map_err(Fault::General)?;
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
        let second = signed
            .second()
            .ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let staff = [signed.staff().to_string(), second.to_string()];
        let done = match request.result {
            MovementResult::Confirmed => true,
            MovementResult::Refused => false,
            _ => return Err(Fault::invalid("result")),
        };
        let stored = gone(tx, request.movement_id).await?;
        let answer = self.proof_of(tx, &stored, &request).await?;
        let fits = answer.amount == stored.movement.received
            && answer.class == if done { Class::Done } else { Class::Refused };
        if !fits {
            return Err(MovementError::EvidenceMissing.into());
        }
        let age = self
            .parts
            .configuration
            .sending(
                stored.movement.movement_type.as_str(),
                stored.movement.amount.currency(),
            )
            .map(|rules| rules.unknown_alert_ms)
            .ok_or(Fault::General(GeneralError::NotAllowed))?;
        let reference = request
            .network_ref
            .as_ref()
            .map(|one| one.as_str().to_owned());
        let reason = code(request.reason_code.as_str())?;
        let kept = tx
            .optional::<Settle>((
                row(request.movement_id.to_bytes()),
                done,
                Digest::new(answer.proof),
                reference.as_deref(),
                &staff,
                reason.as_str(),
                self.now(),
                age,
            ))
            .await?;
        if kept != Some((true,)) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let movement = load(tx, request.movement_id).await?;
        let movement = movement.ok_or(Fault::Damaged("movement"))?.movement;
        Ok(ResolveResponse { movement })
    }

    /// The answer behind the evidence, only if it is of exactly the recorded request.
    async fn proof_of(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        request: &ResolveRequest,
    ) -> Result<Answer, Fault> {
        let missing = || Fault::from(MovementError::EvidenceMissing);
        let outbound = self.outbound.as_ref().ok_or_else(missing)?;
        let reference = request.evidence.first().ok_or_else(missing)?;
        let id = stored.movement.movement_id;
        let way = self.way_of(tx, id).await?.ok_or_else(missing)?;
        let sent = way.sent.ok_or_else(missing)?;
        let asked = Request {
            movement: id,
            connector: &sent.connector,
            request_key: key_bytes(id, crate::booking::REQUEST),
        };
        let found = outbound.network.evidence(asked, reference.as_str()).await;
        let answer = found.ok().flatten().ok_or_else(missing)?;
        let same = answer.connector == sent.connector && answer.request_key == sent.key;
        same.then_some(answer).ok_or_else(missing)
    }
}

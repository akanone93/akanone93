// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part that a module delivers for a copy (§2.4, CNS-046).

use kit_contract::{Admitted, Wire};
use kit_db::Tx;
use kit_errors::GeneralError;

use crate::fault::Fault;
use crate::module::ConsentModule;
use crate::once::row_of;
use crate::queries::{LockRequest, Part, Parts, PutPart};
use crate::{
    ConsentError, ConsentPartState, ConsentRequestState, SubmitPartRequest, SubmitPartResponse, op,
};

impl ConsentModule {
    pub(crate) async fn submit(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SubmitPart>,
        request: &SubmitPartRequest,
    ) -> Result<SubmitPartResponse, Fault> {
        let module = admitted.principal().calling_module();
        // A module delivers its own part and nobody else's.
        if module.map(kit_contract::Module::name) != Some(request.module.as_str()) {
            return Err(GeneralError::NotAllowed.into());
        }
        // Kept categories belong to a deletion, which is not built.
        if !request.kept.is_empty() {
            return Err(Fault::invalid("kept"));
        }
        let (id, module) = (request.request_id.as_str(), request.module.as_str());
        let row = row_of(id).ok_or(Fault::invalid("requestId"))?;
        tx.lock::<LockRequest>(&[row]).await?;
        let stored = self.stored(tx, id).await?;
        let part = tx.optional::<Part>((id, module)).await?;
        let (state, old) = part.ok_or(ConsentError::RecordNotFound)?;
        let reference = request.part_ref.as_ref().map(Wire::write);
        let reference = reference.as_ref().and_then(|r| r.as_str());
        let hash = reference
            .map(|r| self.secrets.hash("part", &[r.as_bytes()]))
            .transpose()?;
        let answer = |state| SubmitPartResponse {
            request_id: stored.request.id.clone(),
            state,
        };
        if state == "delivered" {
            // The same delivery again is answered; another one changes nothing.
            return (hash == old)
                .then(|| answer(stored.request.state))
                .ok_or_else(|| ConsentError::IllegalStateChange.into());
        }
        if !matches!(stored.state.as_str(), "running" | "waiting") {
            return Err(ConsentError::IllegalStateChange.into());
        }
        match request.state {
            ConsentPartState::Delivered => {
                let reference = reference.ok_or(Fault::invalid("partRef"))?;
                let sealed = self
                    .secrets
                    .seal(&format!("part:{id}:{module}"), reference)?;
                let params = (id, module, "delivered", Some(&*sealed), hash);
                tx.run::<PutPart>(params).await?;
            }
            ConsentPartState::Failed => {
                tx.run::<PutPart>((id, module, "failed", None, None))
                    .await?;
                if stored.state == "running" {
                    let reason = "a module could not deliver its part";
                    self.move_to(tx, id, "waiting", None, Some(reason)).await?;
                }
                crate::jobs::alert(tx, "part_failed", id).await?;
                return Ok(answer(ConsentRequestState::Waiting));
            }
        }
        let parts = tx.all::<Parts>((id,)).await?;
        if parts.iter().all(|(_, state, _)| state == "delivered") {
            if stored.state == "waiting" {
                self.move_to(tx, id, "running", None, None).await?;
            }
            self.build_later(tx, id).await?;
            return Ok(answer(ConsentRequestState::Running));
        }
        Ok(answer(stored.request.state))
    }
}

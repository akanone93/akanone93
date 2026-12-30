// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Entries of the audit log that other modules hand over (`OPS-070`, `OPS-074`).

use kit_contract::{Code, EntityRef, Principal};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{AuditEntryId, PartyId, StaffId};

use crate::OpsError;
use crate::fault::{Fault, refusal};
use crate::module::OpsModule;
use crate::peers::Peers;
use crate::queries::ForeignAudit;
use kit_contract::Refusal;

/// Who may see an entry (`OPS-078`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restriction {
    /// Every holder of the right to the audit log.
    Open,
    /// Holders of the right for money laundering cases.
    Aml,
    /// Holders of the right for cases about staff.
    Insider,
}

/// An entry of an action of another module: IDs and codes, no value.
#[derive(Debug, Clone)]
pub struct ForeignEntry {
    /// Its ID; a repeated delivery of one ID is stored once.
    pub id: AuditEntryId,
    /// The member of staff or customer who acted; neither is the module itself.
    pub staff: Option<StaffId>,
    /// The customer concerned.
    pub party: Option<PartyId>,
    /// The customer acted, not a member of staff.
    pub by_customer: bool,
    /// The operation, which begins with the name of the sending module.
    pub action: Code,
    /// The entities acted on, at most 20.
    pub subjects: Vec<EntityRef>,
    /// The reason.
    pub reason: Option<Code>,
    /// The code of a refusal; `None` where the action was done.
    pub refused: Option<Code>,
    /// Who may see it.
    pub restriction: Restriction,
}

impl<P: Peers> OpsModule<P> {
    /// Takes the entry of another module into the chain. The sender keeps it until this
    /// has answered.
    ///
    /// # Errors
    ///
    /// The caller is no module, the action is not one of that module, or the database did
    /// not answer; nothing was stored.
    pub async fn receive(
        &self,
        context: &mut Context,
        principal: &Principal,
        entry: &ForeignEntry,
    ) -> Result<(), Refusal<OpsError>> {
        self.take_in_entry(context, principal, entry)
            .await
            .map_err(refusal)
    }

    async fn take_in_entry(
        &self,
        context: &mut Context,
        principal: &Principal,
        entry: &ForeignEntry,
    ) -> Result<(), Fault> {
        let denied = || Fault::General(GeneralError::NotAllowed);
        let module = principal.calling_module().ok_or_else(denied)?.name();
        let own = entry
            .action
            .as_str()
            .split_once('.')
            .map(|(first, _)| first);
        if own != Some(module) || entry.subjects.len() > 20 {
            return Err(denied());
        }
        let (kind, actor) = match (entry.staff, entry.party, entry.by_customer) {
            (Some(staff), _, false) => ("staff", staff.to_string()),
            (None, Some(party), true) => ("customer", party.to_string()),
            (None, _, false) => ("system", module.to_owned()),
            _ => return Err(denied()),
        };
        let restriction = match entry.restriction {
            Restriction::Open => "",
            Restriction::Aml => "aml",
            Restriction::Insider => "insider",
        };
        let subjects: Vec<String> = entry
            .subjects
            .iter()
            .map(|s| s.as_str().to_owned())
            .collect();
        let party = entry.party.map_or_else(String::new, |p| p.to_string());
        let (id, module) = (entry.id.to_string(), module.to_owned());
        let boundary = Boundary::new("ops.TakeInEntry", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation("ops.ReceiveEntry"), |tx| {
                let (id, actor, module) = (id.clone(), actor.clone(), module.clone());
                let (subjects, party) = (subjects.clone(), party.clone());
                Box::pin(async move {
                    let values = (
                        &*id,
                        kind,
                        &*actor,
                        &*module,
                        entry.action.as_str(),
                        subjects.as_slice(),
                        &*party,
                        entry.reason.as_ref().map(Code::as_str),
                        entry.refused.as_ref().map_or("ok", Code::as_str),
                        restriction,
                    );
                    tx.run::<ForeignAudit>(values).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One entry of the audit log, written in the transaction of its action (`OPS-070`).

use kit_contract::{Code, Principal};
use kit_db::Tx;
use kit_ids::{AuditEntryId, PartyId};

use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::queries::WriteAudit;

/// Who did what to whom. IDs and codes only, never a value.
#[derive(Clone)]
pub(crate) struct Entry {
    id: String,
    actor_kind: &'static str,
    actor: String,
    channel: String,
    action: &'static str,
    role: Option<String>,
    subjects: Vec<String>,
    party: String,
    reason: Option<String>,
    result: String,
    restriction: &'static str,
}

/// Who may see entries about an item (`OPS-078`): the right that each restriction needs.
pub(crate) fn restriction(kind: &str, reason: &str) -> &'static str {
    match (kind, reason) {
        (_, "insider") => "insider",
        ("aml_alerts" | "screening_hits", _) | (_, "aml" | "sar") => "aml",
        _ => "",
    }
}

impl<P> OpsModule<P> {
    /// An entry of this caller with result `ok` and no subject.
    pub(crate) fn entry(
        &self,
        principal: &Principal,
        action: &'static str,
        role: Option<&Code>,
    ) -> Entry {
        let (actor_kind, actor) = match (principal.staff_id(), principal.party()) {
            (Some(staff), _) => ("staff", staff.to_string()),
            (None, Some(party)) => ("customer", party.to_string()),
            (None, None) => ("system", principal.name()),
        };
        Entry {
            id: AuditEntryId::new(&*self.clock, &*self.random).to_string(),
            actor_kind,
            actor,
            channel: format!("{:?}", principal.channel()).to_lowercase(),
            action,
            role: role.map(|role| role.as_str().to_owned()),
            subjects: Vec::new(),
            party: String::new(),
            reason: None,
            result: "ok".to_owned(),
            restriction: "",
        }
    }
}

impl Entry {
    /// What the module does of itself, on an item.
    pub(crate) fn of_system<P>(module: &OpsModule<P>, action: &'static str, item: &str) -> Self {
        Self {
            id: AuditEntryId::new(&*module.clock, &*module.random).to_string(),
            actor_kind: "system",
            actor: "operations".to_owned(),
            channel: "job".to_owned(),
            action,
            role: None,
            subjects: Vec::new(),
            party: String::new(),
            reason: Some(item.to_owned()),
            result: "ok".to_owned(),
            restriction: "",
        }
    }

    pub(crate) fn subject(mut self, id: &(impl ToString + ?Sized)) -> Self {
        self.subjects.push(id.to_string());
        self
    }

    pub(crate) fn party(mut self, party: Option<PartyId>) -> Self {
        self.party = party.map_or_else(String::new, |p| p.to_string());
        self
    }

    pub(crate) fn reason(mut self, reason: &str) -> Self {
        self.reason = Some(reason.to_owned());
        self
    }

    pub(crate) fn refused(mut self, code: &str) -> Self {
        code.clone_into(&mut self.result);
        self
    }

    pub(crate) fn restricted(mut self, restriction: &'static str) -> Self {
        self.restriction = restriction;
        self
    }

    /// Writes the entry. Without it, the transaction and so the action does not happen.
    pub(crate) async fn write(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let row = (
            self.id.as_str(),
            self.actor_kind,
            self.actor.as_str(),
            self.role.as_deref(),
            self.channel.as_str(),
            self.action,
            self.subjects.as_slice(),
            self.party.as_str(),
            self.reason.as_deref(),
            self.result.as_str(),
            self.restriction,
        );
        if tx.run::<WriteAudit>(row).await? != 1 {
            return Err(DAMAGED);
        }
        Ok(())
    }
}

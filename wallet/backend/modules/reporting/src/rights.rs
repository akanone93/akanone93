// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who may see a report and its columns (RPT-026, RPT-027). The permissions are those that
//! the request layer proved; nothing is taken from the request.

use kit_contract::{Admitted, Declared, PersonalText, Signed};
use kit_errors::GeneralError;
use kit_ids::StaffId;

use crate::runs::Spec;
use crate::{DATA_SETS, Definition, Fault, ReportError, ReportModule};

pub(crate) const VIEW: &str = "wallet.report.view";
pub(crate) const PERSONAL: &str = "wallet.report.personal";
pub(crate) const FINANCE: &str = "wallet.report.finance";

/// A member of staff with what was proven about them.
pub(crate) struct Person {
    signed: Signed,
    areas: Vec<String>,
}

/// The permission that the class asks for beside `wallet.report.view`.
pub(crate) fn class_permission(class: &str) -> Option<&'static str> {
    match class {
        "open" => Some(VIEW),
        "confidential" => Some("wallet.report.confidential"),
        "secret" => Some("wallet.report.secret"),
        _ => None,
    }
}

/// Whether a definition uses a field that is about one person; an unknown field counts so.
pub(crate) fn personal(data_set: &str, names: &[&[String]]) -> bool {
    let set = DATA_SETS.iter().find(|set| set.code == data_set);
    let is_personal = |name: &String| {
        let field = set.and_then(|set| set.fields.iter().find(|field| field.name == name));
        field.is_none_or(|field| field.personal)
    };
    names.iter().any(|list| list.iter().any(is_personal))
}

pub(crate) fn personal_definition(definition: &Definition) -> bool {
    let names: [&[String]; 2] = [&definition.columns, &definition.grouping];
    personal(&definition.data_set, &names)
}

impl Person {
    pub(crate) const fn staff(&self) -> StaffId {
        self.signed.staff()
    }

    pub(crate) const fn second(&self) -> Option<StaffId> {
        self.signed.second()
    }

    pub(crate) const fn reason(&self) -> Option<&PersonalText> {
        self.signed.reason()
    }

    pub(crate) fn holds(&self, permission: &str) -> bool {
        self.signed.holds(permission)
    }

    /// Whether a report of this class and area may be seen. A `confidential` report is for
    /// the own area only.
    pub(crate) fn reads(&self, class: &str, area: &str) -> bool {
        let own = class != "confidential" || self.areas.iter().any(|own| own == area);
        let needed = class_permission(class);
        self.holds(VIEW) && own && needed.is_some_and(|needed| self.holds(needed))
    }

    /// Refuses a run that the person may not see. Where a reason is asked, personal columns
    /// need one.
    pub(crate) fn may_see(&self, spec: &Spec, with_reason: bool) -> Result<(), Fault> {
        // A suspicious-activity report does not exist for these operations (RPT-041).
        if spec.kind == "suspicious" {
            return Err(GeneralError::NotFound.into());
        }
        let personal_fits =
            !spec.personal || self.holds(PERSONAL) && (!with_reason || self.reason().is_some());
        if self.reads(&spec.class, &spec.area) && personal_fits {
            Ok(())
        } else {
            Err(ReportError::ReportNotPermitted.into())
        }
    }
}

impl ReportModule {
    pub(crate) async fn person<O: Declared>(
        &self,
        admitted: &Admitted<O>,
    ) -> Result<Person, Fault> {
        let signed = admitted.evidence().signed().cloned();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let areas = self.outside.staff.areas(signed.staff()).await?;
        Ok(Person { signed, areas })
    }
}

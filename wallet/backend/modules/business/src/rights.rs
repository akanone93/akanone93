// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which rights can be given (BUS-002, BUS-006).

use std::collections::BTreeSet;

use crate::access::Member;
use crate::{BusinessAction, BusinessError, BusinessRight, BusinessRightService, Fault};

/// The pairs of service and action that a row of §10.2 names; no other right can be given.
pub(crate) const PAIRS: [(&str, &[&str]); 10] = [
    ("payments", &["view", "create", "approve"]),
    ("files", &["view", "create", "approve"]),
    ("salary", &["view", "create", "approve"]),
    ("suppliers", &["view", "create", "approve"]),
    ("invoices", &["view", "create"]),
    ("collections", &["view", "create"]),
    ("statements", &["view", "export"]),
    ("position", &["view"]),
    ("loans", &["view", "create"]),
    ("partner", &["view", "create", "approve"]),
];

/// Whether these rights can be given in this company (BUS-002, BUS-006).
pub(crate) fn check_rights(
    member: &Member,
    rights: &[BusinessRight],
    administer: bool,
    external: bool,
) -> Result<(), Fault> {
    let writes = |a: &BusinessAction| !matches!(a.code(), "view" | "export");
    let limited = administer || rights.iter().any(|r| r.actions.iter().any(writes));
    if external && limited {
        return Err(BusinessError::ExternalUserLimited.into());
    }
    let mut services = BTreeSet::new();
    for right in rights {
        let service: &BusinessRightService = &right.service;
        let named = PAIRS.iter().find(|(name, _)| *name == service.code());
        let fits = |a: &BusinessAction| named.is_some_and(|(_, ok)| ok.contains(&a.code()));
        let own = right
            .wallet_scope
            .iter()
            .all(|w| member.wallets.contains(&w.to_string()));
        let positive = right.max_amount.is_none_or(|m| m.minor_units() > 0);
        if !own {
            // The account of another company does not exist for this one.
            return Err(Fault::not_found());
        }
        if right.actions.is_empty()
            || !right.actions.iter().all(fits)
            || right.all_accounts != right.wallet_scope.is_empty()
            || !positive
            || !services.insert(service.code())
        {
            return Err(Fault::invalid("rights"));
        }
    }
    Ok(())
}

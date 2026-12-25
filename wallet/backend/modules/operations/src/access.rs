// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which records are closed to a member of staff (`OPS-017`, `OPS-018`, `OPS-046`).

use kit_contract::Principal;
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::{PartyId, StaffId};

use crate::fault::Fault;
use crate::peers::Peers;
use crate::queries::OwnParties;

/// Why a record is closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closed {
    /// The own, a relative's or a colleague's.
    Own,
    /// Protected, and the person lacks the right for it.
    Protected,
}

/// Those of the parties that are closed to the person, the own ones first.
pub(crate) async fn closed<P: Peers>(
    peers: &P,
    context: &mut Context,
    pass: &Principal,
    person: StaffId,
    parties: &[PartyId],
) -> Result<Vec<(PartyId, Closed)>, Fault> {
    if parties.is_empty() {
        return Ok(Vec::new());
    }
    let unit = peers.unit_of(pass, person).await?;
    let unit = unit.ok_or(Fault::General(GeneralError::NotAllowed))?;
    let ids: Vec<String> = parties.iter().map(ToString::to_string).collect();
    let staff = person.to_string();
    let own = context
        .read_boxed(|rx| {
            let (ids, staff, unit) = (ids.clone(), staff.clone(), unit.clone());
            Box::pin(async move {
                let found = rx.all::<OwnParties>((&ids, &staff, unit.as_str())).await?;
                Ok::<_, Fault>(found)
            })
        })
        .await?;
    let mut shut = Vec::new();
    for (party,) in own {
        let party =
            PartyId::parse(&party).map_err(|_| Fault::General(GeneralError::StoppedForSafety))?;
        shut.push((party, Closed::Own));
    }
    let signed = pass.evidence().signed();
    if !signed.is_some_and(|s| s.holds("wallet.ops.view.protected")) {
        let protected = peers.protected(pass, parties).await?;
        shut.extend(
            protected
                .into_iter()
                .map(|party| (party, Closed::Protected)),
        );
    }
    Ok(shut)
}

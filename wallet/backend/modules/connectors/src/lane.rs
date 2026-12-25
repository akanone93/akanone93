// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the target of a delivery permits, and the lane of a request (`CNX-070`, `CNX-073`).

use kit_db::Tx;

use crate::fault::Fault;
use crate::outside::Exchange;
use crate::queries::TargetState;
use crate::records::Json;

/// What the target of a delivery permits.
#[derive(PartialEq, Eq)]
pub(crate) enum Target {
    /// Since when its breaker passes again, if it has blocked.
    Open(Option<i64>),
    /// Waits for its test or its breaker.
    Held,
    /// Removed or changed since the call was stored: the call is never sent.
    Gone,
}

/// The state of the target of a stored call.
pub(crate) async fn target_of(
    tx: &mut Tx<'_>,
    reference: &str,
    call: &Json,
) -> Result<Target, Fault> {
    let Some((.., state, version, blocked, recovered)) =
        tx.optional::<TargetState>((reference,)).await?
    else {
        return Ok(Target::Gone);
    };
    Ok(
        if state == "removed" || version != call.number("target_version")? {
            Target::Gone
        } else if state != "active" || blocked {
            Target::Held
        } else {
            Target::Open(recovered)
        },
    )
}

/// The slots and queue of a request: those of its connector, or of its target alone.
pub(crate) fn lane(exchange: &Exchange) -> String {
    match &exchange.target_ref {
        Some(target) => format!("{}/{target}", exchange.connector_id),
        None => exchange.connector_id.clone(),
    }
}

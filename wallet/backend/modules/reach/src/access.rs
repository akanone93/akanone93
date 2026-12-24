// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Whether country, institution and customer allow USSD (`RCH-064`). What is not known is not
//! allowed.

use core::time::Duration;
use std::sync::Arc;

use kit_contract::{Admitted, Refusal};
use kit_db::{Context, DbError, RowId};
use kit_errors::GeneralError;

use crate::queries::UssdChoice;
use crate::{CheckUssdAccessRequest, CheckUssdAccessResponse, ReachError, op};

/// The settings of the cell that decide on USSD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UssdSettings {
    /// `ussd.channelAllowed` of the country pack.
    pub channel_allowed: bool,
    /// `reach.ussdEnabled`.
    pub enabled: bool,
    /// `ussd.optInRequired` of the country pack.
    pub opt_in_required: bool,
    /// `reach.ussdSessionLimit` in seconds.
    pub session_limit_seconds: u32,
}

/// Where the module reads its settings.
pub trait Configuration: Send + Sync {
    /// The present settings of USSD; `None` if they cannot be told.
    fn ussd(&self) -> Option<UssdSettings>;
}

/// The longest life of a token for a customer with this choice.
fn decide(
    settings: Option<UssdSettings>,
    choice: Option<&str>,
) -> Result<u32, Refusal<ReachError>> {
    let refused = || Refusal::from(ReachError::UssdNotEnabled);
    let settings = settings.ok_or_else(refused)?;
    let wanted = match choice {
        Some("on") => true,
        None => !settings.opt_in_required,
        Some(_) => false,
    };
    if !(settings.channel_allowed && settings.enabled && wanted) {
        return Err(refused());
    }
    if !(30..=180).contains(&settings.session_limit_seconds) {
        return Err(GeneralError::StoppedForSafety.into());
    }
    Ok(settings.session_limit_seconds)
}

pub(crate) async fn check(
    configuration: &Arc<dyn Configuration>,
    ctx: &mut Context,
    _: &Admitted<op::CheckUssdAccess>,
    request: CheckUssdAccessRequest,
) -> Result<CheckUssdAccessResponse, Refusal<ReachError>> {
    let party = RowId::new(request.party_id.to_bytes());
    let choice = ctx
        .read_boxed(|rx| Box::pin(async move { rx.optional::<UssdChoice>((party,)).await }))
        .await
        .map_err(|_: DbError| GeneralError::DependencyUnavailable {
            after: Duration::from_secs(1),
        })?;
    let choice = choice.and_then(|row| row.0);
    let session_limit_seconds = decide(configuration.ussd(), choice.as_deref())?;
    Ok(CheckUssdAccessResponse {
        session_limit_seconds,
    })
}

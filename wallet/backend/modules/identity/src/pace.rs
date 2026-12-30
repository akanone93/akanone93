// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `identity.tokenRate` (`IDN-059`): no more tokens in a minute than the rate, renewals before
//! new sign-ins, and the watch hears of it.

use core::time::Duration;

use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::TokenClaims;
use crate::module::{Fault, SignIn, row};
use crate::queries::{AddSignal, CountToken, TokenRateTold};
use crate::tell::tell;

/// Whether a token continues a session or opens one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pace {
    /// The next token of a session that runs.
    Renewal,
    /// The first token of a sign-in.
    SignIn,
}

impl<P, O> SignIn<P, O> {
    /// The last fifth of each minute is kept for renewals.
    fn ceiling(&self, pace: Pace) -> i32 {
        let rate = self.settings.token_rate;
        let reserve = match pace {
            Pace::Renewal => 0,
            Pace::SignIn => rate.div_ceil(5),
        };
        i32::try_from(rate.saturating_sub(reserve)).unwrap_or(0)
    }

    /// Counts one token before it is signed.
    ///
    /// # Errors
    /// `WLT-0009` at the rate.
    pub(crate) async fn count_token(
        &self,
        ctx: &mut Context,
        claims: &TokenClaims,
        pace: Pace,
    ) -> Result<(), Fault> {
        let now = self.clock.now().unix_millis();
        let start = now.saturating_sub(now.rem_euclid(60_000));
        let minute = At(Instant::from_unix_millis(start).map_err(|_| Fault::damaged())?);
        let ceiling = self.ceiling(pace);
        let party = row(claims.party.to_bytes());
        let session = row(claims.session.to_bytes());
        let device = claims.device.map(|device| row(device.to_bytes()));
        self.boundaries.step_boundary(Boundary::new(
            "identity.pace",
            "count_token 1",
            Moment::BeforeChange,
        ));
        let counted = ctx
            .transaction_boxed(Cause::operation("identity.SignToken"), |tx| {
                Box::pin(async move {
                    let counted = tx.optional::<CountToken>((minute, ceiling)).await?;
                    if counted.is_some() {
                        return Ok::<_, Fault>(true);
                    }
                    if tx.optional::<TokenRateTold>((minute,)).await?.is_some() {
                        let values = ("token_rate_reached", party, Some(session), device, None);
                        tx.run::<AddSignal>(values).await?;
                        tell(tx).await?;
                    }
                    Ok(false)
                })
            })
            .await?;
        if counted {
            Ok(())
        } else {
            let after = Duration::from_mins(1);
            Err(GeneralError::TooManyRequests { after }.into())
        }
    }
}

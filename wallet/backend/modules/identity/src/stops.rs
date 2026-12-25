// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stop orders and the service level (identity.md §4.11, `IDN-124`). They are asked before
//! and after whatever gives access; without a clear answer nothing is given. What blocks,
//! removes or stops never asks.

use core::time::Duration;
use kit_flow::{Boundaries, Boundary, Moment};

use kit_contract::Refusal;
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_ids::PartyId;
use proofs::Word;

use crate::IdentityError;
use crate::module::{Fault, Outside, SignIn, TokenClaims, row, unanswered};
use crate::queries::{EndSessions, LiveSessions, LockAccessAlone, LockSession};
use crate::secrets::hex;
use crate::tell::tell;

/// The time of §4.11 within which a stop order is obeyed: a later answer is none.
const WAIT: Duration = Duration::from_secs(1);

/// The service level of the cell (recovery.md §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceLevel {
    /// Everything works.
    Normal,
    /// Lower caps.
    Tightened,
    /// No new phone, new PIN or higher limit, as at the levels below.
    Safe,
    /// Only reading.
    ReadOnly,
    /// Nothing.
    Closed,
}

/// What the stop orders say now about a person and a key, with every wider scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopState {
    /// A stop order holds.
    pub stopped: bool,
    /// The level of the cell.
    pub level: ServiceLevel,
}

/// What an operation gives.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gives {
    /// Access, or something that acts for the person.
    Access,
    /// A new phone, a new PIN or a higher limit (`WLT-0017`).
    NewMeans,
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// Refuses what a stop order or the service level forbids. A stop order for the person
    /// also ends the sessions.
    pub(crate) async fn may_give(
        &self,
        ctx: &mut Context,
        (party, key): (Option<PartyId>, Option<&str>),
        gives: Gives,
    ) -> Result<(), Fault> {
        let said = tokio::time::timeout(WAIT, self.outside.stops(party, key)).await;
        let said = said.ok().flatten().ok_or_else(unanswered)?;
        if said.stopped {
            if let Some(party) = party {
                end_for_stop(&self.boundaries, ctx, party).await?;
            }
            return Err(GeneralError::StoppedForSafety.into());
        }
        let level = said.level;
        let held = !matches!(level, ServiceLevel::Normal | ServiceLevel::Tightened);
        if held && gives == Gives::NewMeans {
            return Err(GeneralError::ReducedService.into());
        }
        Ok(())
    }

    /// Asks once more when the token is made: a stop may have come since the proof.
    pub(crate) async fn may_hand_out(
        &self,
        ctx: &mut Context,
        claims: &TokenClaims,
        gives: Gives,
    ) -> Result<(), Fault> {
        // The thumbprint as the interface types it: hexadecimal.
        let key = proofs::Hash::read(&claims.key).map(|key| hex(key.as_bytes()));
        let key = key.as_deref().unwrap_or(&claims.key);
        self.may_give(ctx, (Some(claims.party), Some(key)), gives)
            .await
    }

    /// A stop order for this person has arrived: the sessions end at once. It gives nothing,
    /// and the program calls it for each order, also for one of a wider scope.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn stop_arrived(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), Refusal<IdentityError>> {
        end_for_stop(&self.boundaries, ctx, party)
            .await
            .map_err(Fault::refusal)
    }
}

async fn end_for_stop(bounds: &Boundaries, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
    let person = row(party.to_bytes());
    bounds.step_boundary(Boundary::new(
        "identity.stops",
        "end_for_stop 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("identity.WatchEnded"), |tx| {
        Box::pin(async move {
            tx.lock::<LockAccessAlone>(&[person]).await?;
            let live = tx.all::<LiveSessions>((person,)).await?;
            let live: Vec<_> = live.into_iter().map(|(id,)| id).collect();
            tx.lock::<LockSession>(&live).await?;
            tx.run::<EndSessions>((&live, "stop_order")).await?;
            tell(tx).await
        })
    })
    .await
}

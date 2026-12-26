// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The token of a new or renewed session, under a key that every part has known for
//! `identity.keyOverlap` (`IDN-051`).

use kit_contract::SessionToken;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::fault::Fault;
use crate::module::Core;
use crate::queries::{Session, SigningKey};
use crate::signin::{Made, TOKEN_LIFE};
use crate::{Outside, StaffError, StaffSession};

impl<O: Outside + 'static> Core<O> {
    /// The token of a session, which is given only if the session is still open afterwards.
    pub(crate) async fn tokened(
        &self,
        ctx: &mut Context,
        made: Made,
    ) -> Result<(StaffSession, SessionToken, Instant), Fault> {
        let row = RowId::new(made.claims.session.to_bytes());
        let overlap = i32::try_from(made.overlap).map_err(|_| Fault::Damaged)?;
        let signer = ctx
            .read_boxed(move |rx| {
                Box::pin(async move {
                    let found = rx.optional::<SigningKey>((overlap, row)).await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        let (signer,) = signer.ok_or_else(Fault::unanswered)?;
        let token = self.outside.token(&made.claims, &signer).await;
        self.boundaries.step_boundary(Boundary::new(
            "staff.signin",
            "tokened 1",
            Moment::BeforeChange,
        ));
        let open = ctx
            .transaction_boxed(Cause::operation("staff.FinishSignIn"), move |tx| {
                Box::pin(async move {
                    let found = tx.optional::<Session>((row,)).await?;
                    Ok::<_, Fault>(found.is_some_and(|session| session.8))
                })
            })
            .await?;
        let token = token.ok_or_else(Fault::unanswered)?;
        if !open {
            return Err(StaffError::StaffNotSignedIn.into());
        }
        let ends = made.claims.at.unix_millis().saturating_add(TOKEN_LIFE);
        let ends = Instant::from_unix_millis(ends).map_err(|_| Fault::Damaged)?;
        Ok((made.view, token, ends))
    }
}

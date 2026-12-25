// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A recovery as it is told: its state, its proofs and the ways that are left. Nothing in it
//! names a person or holds a secret.

use kit_contract::{Base64, Code};
use kit_db::{At, Context};
use kit_ids::{ApprovalId, Instant};

use crate::module::{Fault, Outside, SignIn};
use crate::queries::RecoveryGiven;
use crate::recovery::{Recovery, Set};
use crate::{IdentityProofKind, IdentityProofResult, IdentityProofSet, IdentityProofState};
use crate::{IdentityRecovery, IdentityRecoveryState as State};

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// The recovery as it is told: its state, proofs and the ways that are left.
    pub(crate) async fn shown_recovery(
        &self,
        ctx: &mut Context,
        id: ApprovalId,
    ) -> Result<IdentityRecovery, Fault> {
        let found = self.recovery(ctx, id).await?;
        let key = found.row();
        let given = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<RecoveryGiven>((key,)).await.map_err(Fault::from) })
            })
            .await?;
        let proofs = given.into_iter().filter_map(|(kind, At(at))| {
            Some(IdentityProofResult {
                kind: IdentityProofKind::of(&kind)?,
                state: IdentityProofState::Given,
                given_at: Some(at),
            })
        });
        let proofs = proofs.collect();
        let sets = self.ways(ctx, &found).await?;
        let content = self.recovery_content(ctx, &found).await?;
        let expired = !found.open() && found.expired && found.end_reason.is_none();
        let (state, reason) = match found.state {
            State::Completed => (State::Completed, None),
            _ if expired => (State::Expired, Some("expired".to_owned())),
            state => (state, found.end_reason),
        };
        Ok(IdentityRecovery {
            approval_id: id,
            case: found.case,
            state,
            end_reason: reason.and_then(|reason| Code::parse(&reason).ok()),
            content,
            proofs,
            sets,
            wait_until: found.wait_until,
            expires_at: found.expires_at,
            started_by_staff: found.started_by.is_some(),
        })
    }

    async fn ways(
        &self,
        ctx: &mut Context,
        found: &Recovery,
    ) -> Result<Vec<IdentityProofSet>, Fault> {
        if !found.open() || !matches!(found.state, State::Proving | State::Waiting) {
            return Ok(Vec::new());
        }
        let sets = self.sets(ctx, found.id).await?;
        if sets.iter().any(|set| set.missing.is_empty()) {
            return Ok(Vec::new());
        }
        let wait = self.settings.recovery_wait().unwrap_or(0);
        let from_now = i64::from(wait).saturating_mul(1000);
        let from_now = self.clock.now().unix_millis().saturating_add(from_now);
        let possible = found
            .wait_until
            .or_else(|| Instant::from_unix_millis(from_now).ok());
        let way = |set: Set| IdentityProofSet {
            possible_at: possible.filter(|_| set.missing.contains(&IdentityProofKind::Wait)),
            missing: set.missing,
        };
        Ok(sets.into_iter().map(way).collect())
    }

    /// The content that names the keys of the waiting phone. Where none waits there is nothing
    /// to sign: the field then names the recovery, which no signature check accepts.
    async fn recovery_content(&self, ctx: &mut Context, found: &Recovery) -> Result<Base64, Fault> {
        let waiting = match found.session.filter(|_| found.open()) {
            Some(session) => self.pending_of(ctx, session).await?,
            None => None,
        };
        let text = match waiting {
            Some(pending) => pending.content_for(&found.id, found.expires_at)?,
            None => found.id.to_string(),
        };
        crate::secrets::to_base64(text.as_bytes()).ok_or_else(Fault::damaged)
    }
}

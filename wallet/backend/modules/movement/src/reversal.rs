// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reversals by the institution: the whole mirror of a completed movement, by two staff
//! (movement.md `MOV-042`, `MOV-044`). A part, a block and a claim are refused: the ledger
//! reverses a journal only whole (`LED-022`).

use crate::booking::{Act, POST, Stopped};
use crate::engine::{Engine, Fault, row};
use crate::process::step;
use crate::queries::{HashOf, PutReversal, ReasonOf, Reversible};
use crate::stored::load;
use crate::{MovementError, MovementState, ReverseRequest, ReverseResponse, op};
use kit_contract::{Admitted, Approval, Call, Module, Principal};
use kit_db::{Cause, Context, Digest, ProofClass, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{Instant, JournalId, MovementId, MovementReference};
use std::sync::PoisonError;
use wallets::provider::{FirstThenBook as _, ReverseRequest as Mirror};

/// What the first part of the booking stores.
pub(crate) struct Reversal {
    original: MovementId,
    principal: String,
    key: RowId,
    staff: [String; 2],
    reason: String,
    reference: String,
}

impl Engine {
    /// Undoes a completed movement as a new movement of the type `reversal`. The same key of the
    /// same person answers the movement that it made.
    ///
    /// # Errors
    /// `NotReversible` for a movement that is not completed, has charges or another type, and
    /// for a part; `RefundExceedsPayment` once money has been given back; the refusals of the
    /// wallet and the ledger, among them money that is no longer there.
    pub async fn reverse(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Reverse>,
        request: ReverseRequest,
    ) -> Result<ReverseResponse, Fault> {
        admitted
            .demand(&[Approval::FourEyes, Approval::Reason])
            .map_err(Fault::General)?;
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
        let second = signed
            .second()
            .ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        let id = MovementId::new(&*self.parts.clock, &*self.parts.random);
        let one = Reversal {
            original: request.movement_id,
            principal: format!("staff:{}", signed.staff()),
            key: crate::submit::key_of(admitted.key())?,
            staff: [signed.staff().to_string(), second.to_string()],
            reason: request.reason_code.as_str().to_owned(),
            reference: MovementReference::new(&*self.parts.random).to_string(),
        };
        if request.rest.is_some() {
            return Err(MovementError::NotReversible { possible: None }.into());
        }
        let amount = request.amount;
        let cause = Cause::operation("movement.Reverse");
        let found = ctx.transaction_boxed(cause, |tx| Box::pin(Self::reversible(tx, &one, amount)));
        let (journal, hash) = match found.await? {
            Found::Made(made) => return self.reversal(ctx, made).await,
            Found::Journal(journal, hash) => (journal, hash),
        };
        let request = Mirror {
            posting_id: journal,
            lines: Vec::new(),
            reason_code: request.reason_code,
        };
        let proof = (ProofClass::Staff, hash);
        let principal = Principal::module(self.parts.cell, Module::Movement, "movement.Submit")
            .ok_or(Fault::Damaged("purpose"))?;
        let deadline = Instant::from_unix_millis(self.now().saturating_add(30_000))
            .map_err(|_| Fault::Damaged("instant"))?;
        let call = Call::new(principal, deadline).with_key(crate::booking::key_of_step(id, POST)?);
        let admitted = Admitted::check(&call).map_err(Fault::General)?;
        let booking = self.booking(id, Act::Reversed(Box::new(one)), proof);
        let provider = &self.parts.provider;
        let posted = provider.reverse_after(ctx, &admitted, request, &booking, &booking);
        if let Err(halt) = posted.await {
            let stopped = booking.stopped.into_inner();
            return Err(match stopped.unwrap_or_else(PoisonError::into_inner) {
                Some(Stopped::Failed(fault)) => *fault,
                _ => match halt.pass() {
                    kit_contract::Halted::Refused(refused) => Fault::Booking(Box::new(refused)),
                    kit_contract::Halted::Unknown(_) => Fault::Unresolved,
                },
            });
        }
        self.reversal(ctx, id).await
    }

    async fn reversible(
        tx: &mut Tx<'_>,
        one: &Reversal,
        amount: Option<kit_money::Money>,
    ) -> Result<Found, Fault> {
        if let Some(made) = Self::made(tx, one, amount).await? {
            return Ok(Found::Made(made));
        }
        let original = load(tx, one.original).await?;
        let original = original
            .ok_or(MovementError::NotReversible { possible: None })?
            .movement;
        let journal = tx
            .optional::<Reversible>((row(one.original.to_bytes()),))
            .await?
            .and_then(|(found,)| found)
            .ok_or(MovementError::NotReversible { possible: None })?;
        if amount.is_some_and(|asked| asked != original.received) {
            return Err(MovementError::NotReversible { possible: None }.into());
        }
        let journal = JournalId::from_bytes(*journal.as_bytes());
        let text = format!("{} {}", one.original, one.reason);
        let hash = tx.optional::<HashOf>((text.as_str(),)).await?;
        let (hash,) = hash.ok_or(Fault::Damaged("hash"))?;
        let journal = journal.map_err(|_| Fault::Damaged("journal"))?;
        Ok(Found::Journal(journal, hash))
    }

    /// The movement that this key has made before, for the same original, reason and amount.
    async fn made(
        tx: &mut Tx<'_>,
        one: &Reversal,
        amount: Option<kit_money::Money>,
    ) -> Result<Option<MovementId>, Fault> {
        let found = tx
            .optional::<crate::queries::FindKey>((one.principal.as_str(), one.key))
            .await?;
        let Some((id,)) = found else {
            return Ok(None);
        };
        let id = MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        let kept = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let reason = tx.optional::<ReasonOf>((row(id.to_bytes()),)).await?;
        if kept.movement.parent_id != Some(one.original)
            || reason.is_none_or(|(reason,)| reason != one.reason)
            || amount.is_some_and(|asked| asked != kept.movement.amount)
        {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        Ok(Some(id))
    }

    async fn reversal(&self, ctx: &mut Context, id: MovementId) -> Result<ReverseResponse, Fault> {
        let cause = Cause::operation("movement.Reverse");
        let found = ctx.transaction_boxed(cause, |tx| Box::pin(load(tx, id)));
        let movement = found.await?.ok_or(Fault::Damaged("movement"))?.movement;
        Ok(ReverseResponse {
            movement,
            rest: None,
        })
    }

    /// The first part of the booking: the movement and its end, with the mirror.
    pub(crate) async fn reversed(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        one: &Reversal,
    ) -> Result<bool, Fault> {
        use MovementState::{Authorised, Checking, Completed, Received};
        let stored = tx
            .optional::<PutReversal>((
                row(id.to_bytes()),
                one.reference.as_str(),
                row(one.original.to_bytes()),
                one.principal.as_str(),
                one.key,
                one.staff[0].as_str(),
                one.staff[1].as_str(),
                one.reason.as_str(),
                self.now(),
            ))
            .await?;
        if stored != Some((true,)) {
            return Err(MovementError::NotReversible { possible: None }.into());
        }
        for change in [
            (Received, Checking),
            (Checking, Authorised),
            (Authorised, Completed),
        ] {
            step(tx, id, change, None, self.now()).await?;
        }
        Ok(true)
    }
}

enum Found {
    Made(MovementId),
    Journal(JournalId, Digest),
}

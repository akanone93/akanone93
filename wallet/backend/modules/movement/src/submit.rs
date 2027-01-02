// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement.Submit`: a movement is stored as `received` in one transaction and carried out in
//! the next. Both happen once: the key names one movement for ever, and only a movement that is
//! still `received` and locked is carried out.

use kit_contract::{Admitted, Approval, Approved, Declared, Strength, UuidText};
use kit_db::{Cause, Context, DbError, Digest, IdempotencyKey, ProofClass, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, MovementId, MovementReference, PrivateTextId};

use crate::engine::{Asker, Customer, Fault, row};
use crate::exchange::act;
use crate::queries::{FindQuote, Receive};
use crate::stored::load;
use crate::{Engine, Movement, MovementError, MovementProof, SubmitRequest, SubmitResponse, op};

/// The approval as the database compares it.
pub(crate) struct Proof {
    pub(crate) id: ApprovalId,
    pub(crate) hash: [u8; 32],
    pub(crate) act: String,
    pub(crate) plus: bool,
    /// The approval as the call carries it; nothing for an execution of a mandate.
    pub(crate) approved: Option<Approved>,
}

pub(crate) fn bytes(hex: &str) -> Option<[u8; 32]> {
    let digits: Vec<u8> = hex
        .chars()
        .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
        .collect::<Option<_>>()?;
    let (pairs, rest) = digits.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let pairs: Vec<u8> = pairs
        .iter()
        .map(|pair| pair.iter().fold(0, |sum, d| (sum << 4) | d))
        .collect();
    pairs.try_into().ok()
}

pub(crate) fn proof<O: Declared>(admitted: &Admitted<O>) -> Result<Proof, Fault> {
    let weak = || Fault::General(GeneralError::ApprovalRequired);
    admitted
        .demand(&[Approval::Approve])
        .map_err(Fault::General)?;
    let approved = admitted.evidence().approval().ok_or_else(weak)?;
    Ok(Proof {
        id: approved.id(),
        hash: bytes(approved.content().as_str()).ok_or_else(weak)?,
        act: approved.act().as_str().to_owned(),
        plus: approved.strength() >= Strength::ApprovePlus,
        approved: Some(approved.clone()),
    })
}

/// The key of the intention as the database holds it.
pub(crate) fn key_of(key: Option<&UuidText>) -> Result<RowId, Fault> {
    let key = key.ok_or(Fault::invalid("idempotency_key"))?;
    Ok(IdempotencyKey::parse(&key.to_string())
        .map_err(Fault::General)?
        .row())
}

/// What fails after the movement may be stored leaves its outcome open: the job finishes it.
fn unsettled(id: MovementId, fault: Fault) -> Fault {
    match fault {
        // The test ends the program here; there is no answer to give.
        #[cfg(feature = "crash")]
        Fault::Stopped => Fault::Stopped,
        other => Fault::Unsettled(id, Box::new(other)),
    }
}

/// The movement that was stored or found, or the refusal.
fn stored(answer: Option<(String, Option<RowId>, Option<i64>)>) -> Result<MovementId, Fault> {
    let Some((outcome, movement, duplicate)) = answer else {
        return Err(Fault::Damaged("answer"));
    };
    match (outcome.as_str(), movement) {
        ("stored" | "known", Some(found)) => {
            MovementId::from_bytes(*found.as_bytes()).map_err(|_| Fault::Damaged("movement"))
        }
        ("reused", _) => Err(Fault::General(GeneralError::KeyReused)),
        ("expired", _) => Err(MovementError::QuoteExpired.into()),
        ("approval", _) => Err(MovementError::ApprovalInvalid.into()),
        ("duplicate", _) => {
            let submitted_at = duplicate
                .and_then(|ms| kit_ids::Instant::from_unix_millis(ms).ok())
                .ok_or(Fault::Damaged("instant"))?;
            Err(MovementError::DuplicateSuspected { submitted_at }.into())
        }
        _ => Err(Fault::Damaged("answer")),
    }
}

impl Engine {
    /// Carries out a quote of this customer with their approval of exactly its content. A
    /// repeat of the key answers the first movement as it now stands.
    ///
    /// # Errors
    /// `QuoteExpired`, `ApprovalInvalid`, `DuplicateSuspected`, a reused key and a failure of
    /// the database. After a failure a repeat with the same key tells what stands.
    pub async fn submit(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Submit>,
        request: SubmitRequest,
    ) -> Result<SubmitResponse, Fault> {
        if admitted.principal().calling_module().is_some() {
            let owed = |one: &MovementProof| {
                matches!(one, MovementProof::Rule(_) | MovementProof::Statement(_))
            };
            if request.proofs.iter().any(owed) {
                return self.submit_owed(ctx, admitted, &request).await;
            }
            return self.submit_mandate(ctx, admitted, &request).await;
        }
        let agent = admitted.principal().caller() == kit_contract::Caller::Agent;
        let mut asker = if agent {
            self.submitting_agent(ctx, admitted, request.quote_id)
                .await?
        } else {
            Customer::or_helper(admitted)?.asker()
        };
        let proof = proof(admitted)?;
        if !request.proofs.is_empty() {
            // The approval is that of the call; a second one is not taken on trust.
            return Err(Fault::invalid("proofs"));
        }
        let key = key_of(admitted.key())?;
        self.asked_help(&mut asker).await?;
        let movement = self
            .accept(ctx, (&asker, &proof), key, &request, "movement.Submit")
            .await?;
        Ok(SubmitResponse {
            movement,
            permit: None,
        })
    }

    /// Stores the movement of a quote and carries it out.
    pub(crate) async fn accept(
        &self,
        ctx: &mut Context,
        (asker, proof): (&Asker, &Proof),
        key: RowId,
        request: &SubmitRequest,
        operation: &'static str,
    ) -> Result<Movement, Fault> {
        // A movement is stored after the stream has been read once, so that nothing of its
        // time is missed. Silence does not stop it from being stored.
        self.learn_ends(ctx).await?;
        let cause = Cause::operation(operation);
        let new = MovementId::new(&*self.parts.clock, &*self.parts.random);
        let boundary = Boundary::new("movement.Accept", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let received = ctx.transaction_boxed(cause, |tx| {
            let intent = (new, asker.principal.as_str(), key);
            Box::pin(self.receive(tx, asker, proof, intent, request))
        });
        let id = match received.await {
            // Another refund of the same payment took the room first (MOV-044).
            Err(Fault::Database(DbError::Refused { name, .. })) if name == "given_back_within" => {
                return Err(self.no_room(ctx, request).await?.into());
            }
            // What goes back of the charges has changed since the quote: a new one is needed.
            Err(Fault::Database(DbError::Refused { name, .. })) if name == "refund_give_back" => {
                return Err(MovementError::QuoteExpired.into());
            }
            Err(error @ Fault::Database(DbError::OutcomeUnknown { .. })) => {
                return Err(unsettled(new, error));
            }
            other => other?,
        };
        let carried = async {
            self.point()?;
            let cause = Cause::operation(operation);
            self.carry_out(ctx, id, cause, proof.approved.as_ref())
                .await?;
            self.movement(ctx, id).await
        };
        // After `movement.submitWait` the work is left as at any stop, the job carries it on,
        // and the answer is the present state (MOV-018).
        match tokio::time::timeout(self.submit_wait(), carried).await {
            Ok(done) => done,
            Err(_) => self.movement(ctx, id).await,
        }
        .map_err(|fault| unsettled(id, fault))
    }

    async fn no_room(
        &self,
        ctx: &mut Context,
        request: &SubmitRequest,
    ) -> Result<MovementError, Fault> {
        let quote = row(request.quote_id.to_bytes());
        let cause = Cause::operation("movement.Submit");
        self.boundaries.step_boundary(Boundary::new(
            "movement.Submit",
            "no_room",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause, |tx| Box::pin(Self::refund_refused(tx, quote)))
            .await
    }

    pub(crate) async fn receive(
        &self,
        tx: &mut Tx<'_>,
        asker: &Asker,
        proof: &Proof,
        (id, principal, key): (MovementId, &str, RowId),
        request: &SubmitRequest,
    ) -> Result<MovementId, Fault> {
        let quote = row(request.quote_id.to_bytes());
        let found = tx.optional::<FindQuote>((quote,)).await?;
        let (window, approved_act) = match &found {
            Some(found) => {
                let currency =
                    kit_money::Currency::parse(&found.6).map_err(|_| Fault::Damaged("currency"))?;
                let rules = self.parts.configuration.rules(&found.0, currency);
                // A type that is off is refused after the movement is stored.
                (
                    rules.map_or(0, |rules| rules.duplicate_window_ms),
                    act(&found.0) == proof.act,
                )
            }
            None => (0, false),
        };
        let now = self.now();
        let reference = MovementReference::new(&*self.parts.random).to_string();
        let note: Option<PrivateTextId> = request.note_ref;
        let approved = if approved_act { proof.hash } else { [0; 32] };
        let answer = tx
            .optional::<Receive>((
                row(id.to_bytes()),
                &reference,
                principal,
                key,
                quote,
                request.confirm_duplicate,
                note.map(|note| row(note.to_bytes())),
                &asker.party.to_string(),
                asker.session,
                &asker.device,
                asker.channel,
                row(proof.id.to_bytes()),
                Digest::new(approved),
                proof.plus,
                now,
                window,
            ))
            .await?;
        let found = stored(answer)?;
        // The repeat of a key is the movement that is counted already.
        if found == id {
            self.take_help(tx, asker, row(id.to_bytes())).await?;
        }
        Ok(found)
    }

    /// A movement as it now stands.
    ///
    /// # Errors
    /// `NotFound` and a failure of the database.
    pub(crate) async fn movement(
        &self,
        ctx: &mut Context,
        id: MovementId,
    ) -> Result<Movement, Fault> {
        let boundary = Boundary::new("movement.Movement", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("movement.Get"), |tx| {
            Box::pin(async move {
                let found = load(tx, id).await?;
                found
                    .map(|stored| stored.movement)
                    .ok_or(Fault::General(GeneralError::NotFound))
            })
        })
        .await
    }

    /// The cause that names the proof on which a movement rests (MOV-110).
    pub(crate) fn proven(cause: Cause, class: ProofClass, hash: [u8; 32]) -> Cause {
        cause.with_proof(class, Digest::new(hash))
    }
}

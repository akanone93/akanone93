// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `guard.RequestPermit`: decide, store, and only then sign.

use core::time::Duration;

use deadpool_postgres::Transaction;
use proofs::{Algorithm, Amount, Common, Draft, Hash, Instant, Text, Word as _};

use super::{Clock, Guard, Operation, Signed, Signer, within};
use crate::decision::decide::{Prepared, prepare};
use crate::decision::facts::Registers;
use crate::decision::order::Order;
use crate::refusal::GuardError;
use crate::request::PermitRequest;
use crate::store::record::{self, Answer, Granted, Stored};
use crate::store::{Fault, books, registers, run};

/// How long between two looks for a newer cover (`guard.coverWait`).
const STEP: u64 = 200;
/// How often a decision is made again because a register has changed meanwhile.
const AGAIN: u32 = 8;

enum Outcome {
    Stored(Box<Stored>),
    /// The cover is too low: a newer statement may come.
    Wait(u64),
    /// The registers have changed.
    Again,
}

impl From<tokio_postgres::Error> for GuardError {
    fn from(_: tokio_postgres::Error) -> Self {
        Self::GuardUnavailable
    }
}

impl From<deadpool_postgres::PoolError> for GuardError {
    fn from(_: deadpool_postgres::PoolError) -> Self {
        Self::GuardUnavailable
    }
}

impl From<Fault> for GuardError {
    fn from(_: Fault) -> Self {
        Self::GuardUnavailable
    }
}

impl<S: Signer, C: Clock> Guard<S, C> {
    /// Permit or refusal for one instruction with its evidence. The same instruction gets the
    /// same answer. Where the guard cannot tell, the answer is `GUARD_UNAVAILABLE`.
    ///
    /// # Errors
    /// The refusal of `modules/guard.md` §8.
    pub async fn request_permit(
        &self,
        caller: &str,
        request: &PermitRequest,
    ) -> Result<Signed, GuardError> {
        let order = self.opened(Operation::RequestPermit, caller, &request.instruction);
        let mut order = self.watched(caller, order).await?;
        let keyed = within(async {
            let keyed = self.signer.keyed(order.to_hash.as_bytes()).await;
            keyed.ok_or(GuardError::GuardUnavailable)
        });
        order.to_stored = keyed.await?;
        let (mut waited, mut again) = (0_u64, 0_u32);
        loop {
            // A stored refusal has its alarm already; every other refusal is raised here.
            match self
                .serve(caller, Box::pin(self.decide_once(request, &order, waited)))
                .await?
            {
                Outcome::Stored(stored) if stored.result == "granted" => {
                    let answer = Box::pin(self.answer(*stored, request, &order));
                    return self.serve(caller, answer).await;
                }
                Outcome::Stored(stored) => {
                    return within(Box::pin(self.answer(*stored, request, &order))).await;
                }
                Outcome::Wait(most) if waited < most => {
                    tokio::time::sleep(Duration::from_millis(STEP)).await;
                    waited = waited.saturating_add(STEP);
                }
                Outcome::Again if again < AGAIN => again = again.saturating_add(1),
                Outcome::Wait(_) | Outcome::Again => return Err(GuardError::GuardUnavailable),
            }
        }
    }

    /// Steps 1 to 9 once. Only what is committed here is ever signed.
    async fn decide_once(
        &self,
        request: &PermitRequest,
        order: &Order,
        waited: u64,
    ) -> Result<Outcome, GuardError> {
        let mut client = self.pool.get().await?;
        if let Some(stored) = record::stored(&**client, order).await? {
            return Ok(Outcome::Stored(Box::new(stored)));
        }
        let now = self.clock.now();
        let registers = self
            .proven_registers(&mut client, request, order, now)
            .await?;
        let prepared = prepare(&self.home, now, request, &registers);
        let transaction = client.transaction().await?;
        let head = crate::store::maybe(&*transaction, "SELECT * FROM guard.lock_head()", &[])
            .await?
            .ok_or(Fault)?;
        let last_at: i64 = head.try_get(0)?;
        let version: i64 = head.try_get(1)?;
        if version != registers.version {
            return Ok(Outcome::Again);
        }
        if let Some(stored) = record::stored(&*transaction, order).await? {
            return Ok(Outcome::Stored(Box::new(stored)));
        }
        // Read under the lock: no permit that is stored is later than this one.
        let times = (last_at, self.clock.now());
        let write = self.write(&transaction, order, (prepared, &registers), times, waited);
        if let Some(most) = write.await? {
            return Ok(Outcome::Wait(most));
        }
        let stored = record::stored(&*transaction, order).await?.ok_or(Fault)?;
        transaction.commit().await?;
        Ok(Outcome::Stored(Box::new(stored)))
    }

    /// Steps 6 to 9 under the lock. The answer is the longest wait for the cover, where the
    /// decision waits for it and nothing was written.
    async fn write(
        &self,
        transaction: &Transaction<'_>,
        order: &Order,
        (prepared, registers): (Result<Prepared, GuardError>, &Registers),
        (last_at, now): (i64, Instant),
        waited: u64,
    ) -> Result<Option<u64>, GuardError> {
        let day_begins = self.home.day_begins();
        let content = &registers.policy.content;
        let decided = match prepared {
            Ok(prepared) => {
                let moment = (last_at, now);
                let client = &**transaction;
                let books = books::load(client, &prepared, content, day_begins, moment).await?;
                if books.taken {
                    // The key of one instruction with another: nothing to store, and an alarm.
                    return Err(GuardError::InstructionInvalid);
                }
                let backed = prepared.backed.clone();
                let part = backed.part(&prepared.order);
                prepared
                    .settle(&self.home, registers, &books, now)
                    .map(|permit| (permit, part, backed))
                    .map_err(|refused| refused.error)
            }
            Err(error) => Err(error),
        };
        let id;
        let answer = match &decided {
            Ok((permit, part, backed)) => {
                id = permit_id(permit.instruction, now)?;
                Answer::Granted(Granted {
                    permit,
                    id: &id,
                    part,
                    backed,
                    policy: registers.policy.version,
                })
            }
            // Nothing is stored where the guard could not decide.
            Err(GuardError::GuardUnavailable) => return Err(GuardError::GuardUnavailable),
            Err(GuardError::NotCovered) if waited < content.cover_wait => {
                return Ok(Some(content.cover_wait));
            }
            Err(error) => Answer::Refused(*error),
        };
        record::record(&**transaction, order, answer, now, day_begins).await?;
        Ok(None)
    }

    /// The stored answer. A permit that is not signed yet, after a stop of the program, is signed
    /// now, unless it has ended or an order holds it back.
    async fn answer(
        &self,
        stored: Stored,
        request: &PermitRequest,
        order: &Order,
    ) -> Result<Signed, GuardError> {
        if stored.result != "granted" {
            let error = GuardError::stored(&stored.result, stored.again);
            return Err(error.unwrap_or(GuardError::GuardUnavailable));
        }
        let id = stored.id.clone().ok_or(Fault)?;
        if let Some(statement) = stored.statement {
            return Ok(signed(id, statement));
        }
        let now = self.clock.now();
        if now >= stored.expires {
            return Err(GuardError::InstructionInvalid);
        }
        self.check_registers().await?;
        if self.proven.lock().await.withdrawn(request, order) {
            return Err(GuardError::EvidenceInvalid);
        }
        let client = self.pool.get().await?;
        // What the decision relied on is read from the record, not from the repeated request.
        let stops = registers::stops(&**client, now).await?;
        let known = crate::people::KnownKeys::new();
        stops.check(order, request, &known, now)?;
        for scope in &stored.relied {
            let scope = proofs::Scope::read(scope).map_err(|_| Fault)?;
            if stops.stopped(&scope, now) {
                return Err(GuardError::Stopped);
            }
        }
        ended_since(&**client, order, stored.at, &stored.keys).await?;
        let statement = self.sign(&id, &stored, order).await?;
        let hash = Hash::of(statement.as_bytes());
        let once = "UPDATE guard.permit SET statement = $2, permit_hash = $3 \
                    WHERE n = $1 AND statement IS NULL";
        run(
            &**client,
            once,
            &[&stored.n, &statement, &hash.as_bytes().as_slice()],
        )
        .await?;
        // Of two that signed at once, the first is the permit.
        let first = record::stored(&**client, order).await?.ok_or(Fault)?;
        Ok(signed(id, first.statement.ok_or(Fault)?))
    }

    async fn sign(&self, id: &str, stored: &Stored, order: &Order) -> Result<String, GuardError> {
        let unavailable = |_| GuardError::GuardUnavailable;
        let text = |value: &str| Text::read(value).map_err(unavailable);
        let mut audience = vec![text(&self.home.engine.identity)?];
        if let Some(name) = &order.connector {
            let parts = [&self.home.connectors, &self.home.gates];
            for part in parts.iter().filter_map(|parts| parts.get(name.as_str())) {
                audience.push(text(&part.identity)?);
            }
        }
        let common = Common {
            iss: text(&self.home.identity)?,
            aud: audience,
            cell: self.home.cell.clone(),
            env: self.home.env,
            iat: stored.at,
            exp: stored.expires,
            jti: text(id)?,
        };
        let permit = proofs::Permit {
            instruction: order.hash,
            request_key: order.request_key.clone(),
            connector: order.connector.clone(),
            op: order.op.clone(),
            amount: Amount::new(stored.amount).map_err(unavailable)?,
            currency: order.amount.currency().clone(),
            to_hash: order.to_hash,
        };
        let draft = Draft::new(Algorithm::Es256, self.signer.key_id(), &common, &permit)
            .map_err(unavailable)?;
        let signature = self.signer.sign(draft.bytes()).await;
        let signature = signature.ok_or(GuardError::GuardUnavailable)?;
        let statement = draft.sign(&signature).map_err(unavailable)?;
        Ok(statement.as_str().to_owned())
    }
}

/// A key of the payer that has ended since the decision signs nothing any more.
async fn ended_since<C: tokio_postgres::GenericClient>(
    client: &C,
    order: &Order,
    decided: Instant,
    keys: &[String],
) -> Result<(), GuardError> {
    let party = order.party().map(proofs::Word::write);
    // Any key of the payer that has ended since, and any key that confirmed, has to count still.
    let query = "SELECT 1 FROM guard.ended_key e WHERE e.thumbprint = ANY($3) \
                 UNION ALL SELECT 1 FROM guard.approval_key k \
                 JOIN guard.ended_key e USING (thumbprint) \
                 WHERE k.party_id = $1 AND e.at >= $2 LIMIT 1";
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 3] =
        [&party, &crate::store::millis(decided)?, &keys];
    match crate::store::maybe(client, query, &values).await? {
        None => Ok(()),
        Some(_) => Err(GuardError::EvidenceInvalid),
    }
}

pub(super) fn signed(id: String, statement: String) -> Signed {
    let hash = Hash::of(statement.as_bytes());
    Signed {
        id,
        statement,
        hash,
    }
}

/// `prm_` and 26 letters: the moment, then the beginning of the hash of the instruction.
fn permit_id(instruction: Hash, now: Instant) -> Result<String, Fault> {
    const LETTERS: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut tail = [0_u8; 16];
    let (front, back) = tail.split_at_mut(6);
    front.copy_from_slice(now.as_millis().to_be_bytes().get(2..).ok_or(Fault)?);
    back.copy_from_slice(instruction.as_bytes().get(..10).ok_or(Fault)?);
    let value = u128::from_be_bytes(tail);
    let mut id = String::from("prm_");
    for place in (0..26_u32).rev() {
        let five = value.checked_shr(place.saturating_mul(5)).ok_or(Fault)? & 31;
        let at = usize::try_from(five).map_err(|_| Fault)?;
        id.push(char::from(*LETTERS.get(at).ok_or(Fault)?));
    }
    Ok(id)
}

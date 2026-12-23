// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Repeated requests: one idempotency key has one effect and one answer.

use std::marker::PhantomData;
use std::time::Duration;

use kit_errors::GeneralError;
use tokio_postgres::types::ToSql;

use crate::context::Work;
use crate::session::{Statement, milliseconds};
use crate::shared::SharedText;
use crate::transaction::REPEATS;
use crate::{Cause, Context, DbError, Deadline, Digest, Owner, Params, RowId, Tx};

/// How long a repeat waits for the answer of the first request.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long one attempt of a repeat may hold a connection. Between two attempts it has none, so
/// that many repeats of one slow request do not take the connections of all others.
const ATTEMPT: Duration = Duration::from_millis(25);
/// The pause between two attempts.
const PAUSE: Duration = Duration::from_millis(100);

crate::shared_queries! {
    list = shared_checks;
    /// What stands under a key.
    read FindRequest = "queries/find_request.sql":
        (RowId, &'a str, &'a str) -> (Digest, Option<bool>, Option<Vec<u8>>);
    /// Stores the first answer.
    write AnswerRequest = "queries/answer_request.sql":
        (RowId, &'a str, &'a str, bool, &'a [u8]) -> ();
    /// Removes requests whose time is over.
    take ForgetRequests = "queries/forget_requests.sql": () -> (RowId);
}

/// The value of the header `Idempotency-Key`: a UUID that the caller has made for one intention
/// of a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IdempotencyKey(RowId);

impl IdempotencyKey {
    /// Reads a UUID in its usual form with 36 characters. Refuses every other form, and the
    /// constant UUIDs without a version, which no caller has made for one intention.
    ///
    /// # Errors
    /// `InvalidRequest` with the field `idempotency_key`.
    pub fn parse(text: &str) -> Result<Self, GeneralError> {
        uuid_bytes(text)
            .map(|bytes| Self(RowId::new(bytes)))
            .ok_or(GeneralError::InvalidRequest {
                field: "idempotency_key",
            })
    }

    /// The key of a request that this program makes itself, for example from the ID of a step.
    #[must_use]
    pub const fn of_row(id: RowId) -> Self {
        Self(id)
    }

    /// The key as the bytes of a column.
    #[must_use]
    pub const fn row(self) -> RowId {
        self.0
    }
}

impl std::fmt::Display for IdempotencyKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (place, byte) in self.0.as_bytes().iter().enumerate() {
            if matches!(place, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

fn uuid_bytes(text: &str) -> Option<[u8; 16]> {
    let groups: Vec<&str> = text.split('-').collect();
    let lengths = groups.iter().map(|group| group.len());
    if !lengths.eq([8, 4, 4, 4, 12]) {
        return None;
    }
    let digits = groups.concat();
    if !digits.bytes().all(|sign| sign.is_ascii_hexdigit()) {
        return None;
    }
    let version = digits.as_bytes().get(12)?;
    let variant = digits.as_bytes().get(16)?;
    if !matches!(version, b'1'..=b'8')
        || !matches!(variant.to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b')
    {
        return None;
    }
    u128::from_str_radix(&digits, 16)
        .ok()
        .map(u128::to_be_bytes)
}

/// The answer to a request in the form in which it is kept. It holds IDs, codes and amounts, and
/// no name, number or text of a person.
pub trait Answer: Sized {
    /// The form that is kept, at most 64 KiB.
    fn keep(&self) -> Vec<u8>;

    /// Reads what `keep` has written; `None` for anything else.
    fn read(kept: &[u8]) -> Option<Self>;
}

/// The refusals of an operation, of which some are final for the intention.
pub trait Refusal: From<DbError> {
    /// The form in which a final refusal is kept. `None` for a refusal after which the same
    /// request may succeed later, and always for one that comes from a [`DbError`].
    fn keep(&self) -> Option<Vec<u8>>;

    /// Reads what `keep` has written; `None` for anything else.
    fn read(kept: &[u8]) -> Option<Self>;
}

/// Results of the database are never final.
impl Refusal for DbError {
    fn keep(&self) -> Option<Vec<u8>> {
        None
    }

    fn read(_: &[u8]) -> Option<Self> {
        None
    }
}

impl Answer for () {
    fn keep(&self) -> Vec<u8> {
        Vec::new()
    }

    fn read(kept: &[u8]) -> Option<Self> {
        kept.is_empty().then_some(())
    }
}

impl Answer for RowId {
    fn keep(&self) -> Vec<u8> {
        self.as_bytes().to_vec()
    }

    fn read(kept: &[u8]) -> Option<Self> {
        kept.try_into().ok().map(Self::new)
    }
}

/// What a person wants once: the key in the storage of one module. Principal and content come
/// from the request of the context, the operation from the cause.
#[derive(Debug, Clone, Copy)]
pub struct Intention<M> {
    key: IdempotencyKey,
    for_ever: bool,
    module: PhantomData<fn() -> M>,
}

impl<M: Owner> Intention<M> {
    /// The intention with this key. Key and answer are kept for 7 days.
    #[must_use]
    pub const fn new(_: M, key: IdempotencyKey) -> Self {
        Self {
            key,
            for_ever: false,
            module: PhantomData,
        }
    }

    /// The same, kept for as long as the movement it leads to, which is for ever.
    #[must_use]
    pub const fn kept_for_ever(self) -> Self {
        Self {
            key: self.key,
            for_ever: true,
            module: PhantomData,
        }
    }
}

/// The answer to a request with an idempotency key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Once<T> {
    /// This request has done the work.
    First(T),
    /// An earlier request with the same key has done it; this is its answer.
    Repeat(T),
}

impl<T> Once<T> {
    /// The answer, which is the same in both cases.
    pub fn answer(self) -> T {
        match self {
            Self::First(answer) | Self::Repeat(answer) => answer,
        }
    }
}

/// What a transaction finds under its key.
enum Claimed {
    First,
    Known(Kept),
}

/// A stored answer.
struct Kept {
    refused: bool,
    answer: Vec<u8>,
}

impl Kept {
    fn read<T: Answer, E: Refusal>(&self) -> Result<Once<T>, E> {
        let unknown = DbError::Form {
            query: "FindRequest",
        };
        if self.refused {
            return Err(E::read(&self.answer).unwrap_or_else(|| unknown.into()));
        }
        T::read(&self.answer)
            .map(Once::Repeat)
            .ok_or_else(|| unknown.into())
    }
}

struct Claim<M>(PhantomData<M>);

impl<M: Owner> Claim<M> {
    const TEXT: &'static SharedText =
        &SharedText::new(include_str!("../queries/claim_request.sql"), M::MODULE);
}

type ClaimParams<'a> = (String, RowId, &'a str, &'a str, Digest, bool, String);

impl<M: Owner> Intention<M> {
    /// Takes the key inside the transaction, or finds what stands under it.
    async fn claim(&self, tx: &mut Tx<'_>, op: &str, usual: Duration) -> Result<Claimed, DbError> {
        let request = tx.request().clone();
        let principal = request.principal.as_str();
        let values: ClaimParams<'_> = (
            milliseconds(ATTEMPT),
            self.key.0,
            principal,
            op,
            request.hash,
            self.for_ever,
            milliseconds(usual),
        );
        let list: Vec<&(dyn ToSql + Sync)> = values.list();
        let statement = Statement {
            name: "ClaimRequest",
            role: M::MODULE.write_role(),
            sql: Claim::<M>::TEXT.as_str(),
            fits: <ClaimParams<'static>>::accepts,
            values: &list,
        };
        let taken = tx.raw(&statement).await.map_err(|error| match error {
            DbError::Locked => DbError::StillRunning,
            other => other,
        })?;
        if !taken.is_empty() {
            return Ok(Claimed::First);
        }
        let known = tx.optional::<FindRequest<M>>((self.key.0, principal, op));
        match known.await? {
            Some((content, _, _)) if content != request.hash => Err(DbError::KeyReused),
            Some((_, Some(refused), Some(answer))) => Ok(Claimed::Known(Kept { refused, answer })),
            Some(_) | None => Err(DbError::StillRunning),
        }
    }

    async fn store(
        &self,
        tx: &mut Tx<'_>,
        op: &str,
        refused: bool,
        answer: &[u8],
    ) -> Result<(), DbError> {
        let principal = tx.request().principal.as_str().to_owned();
        let row = (self.key.0, principal.as_str(), op, refused, answer);
        match tx.run::<AnswerRequest<M>>(row).await? {
            1 => Ok(()),
            _ => Err(DbError::Form {
                query: "AnswerRequest",
            }),
        }
    }
}

/// A transaction that has its key, or the answer that stands under it.
enum Opened<'env> {
    First(Box<Tx<'env>>),
    Known(Kept),
}

impl Context {
    /// Does the work of one intention at most once, in one transaction with its answer, however
    /// often and on however many instances the request arrives.
    ///
    /// A repeat with the same content gets the first answer, also if it was a refusal that is
    /// final ([`Refusal::keep`]). A refusal takes the work back before it is stored. While the
    /// first request is running, a repeat waits for it for up to 5 s.
    ///
    /// An operation with steps outside its own database does its first transaction with this
    /// function and answers the ID of what it has stored; a repeat reads the present state of
    /// this ID instead of doing the steps again.
    ///
    /// # Errors
    /// `KeyReused` for other content under the same key, `StillRunning` when the first request
    /// has not finished in time, and those of [`transaction`](Self::transaction). After
    /// `OutcomeUnknown` a repeat with the same key tells what stands.
    pub async fn once<M, T, E, F>(
        &mut self,
        intention: Intention<M>,
        cause: Cause,
        mut work: F,
    ) -> Result<Once<T>, E>
    where
        M: Owner,
        T: Answer,
        E: Refusal,
        F: AsyncFnMut(&mut Tx<'_>) -> Result<T, E>,
    {
        for _ in 0..=REPEATS {
            let mut tx = match self.open_once(&intention, &cause).await? {
                Opened::First(tx) => tx,
                Opened::Known(kept) => return kept.read(),
            };
            let result = self.deadline.limit(work(&mut tx)).await?;
            if let Some(answer) = self.finish_once(&intention, &cause, *tx, result).await? {
                return Ok(answer);
            }
        }
        Err(DbError::Contention.into())
    }

    /// The same as [`once`](Self::once) for work that is written as
    /// `|tx| Box::pin(async move { … })`, in a future that can move between threads, as a
    /// server needs it.
    ///
    /// # Errors
    /// Those of [`once`](Self::once).
    pub async fn once_boxed<'env, M, T, E, F>(
        &mut self,
        intention: Intention<M>,
        cause: Cause,
        mut work: F,
    ) -> Result<Once<T>, E>
    where
        M: Owner,
        T: Answer,
        E: Refusal,
        F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, T, E> + Send,
    {
        for _ in 0..=REPEATS {
            let mut tx = match self.open_once(&intention, &cause).await? {
                Opened::First(tx) => tx,
                Opened::Known(kept) => return kept.read(),
            };
            let result = self.deadline.limit(work(&mut tx)).await?;
            if let Some(answer) = self.finish_once(&intention, &cause, *tx, result).await? {
                return Ok(answer);
            }
        }
        Err(DbError::Contention.into())
    }

    /// Removes answers of this module whose time is over and returns how many; 1000 or more mean
    /// that there may be others. Keys of movements stay.
    ///
    /// # Errors
    /// Every `DbError` of the transaction.
    pub async fn forget_requests<M: Owner>(&mut self, _: M) -> Result<usize, DbError> {
        self.transaction(Cause::job("kit.ForgetRequests"), async |tx| {
            Ok(tx.take::<ForgetRequests<M>>(()).await?.len())
        })
        .await
    }

    /// Opens a transaction that has taken the key, or finds the answer. Waits for a running
    /// first request without holding a connection for longer than one attempt.
    async fn open_once<'env, M: Owner>(
        &self,
        intention: &Intention<M>,
        cause: &Cause,
    ) -> Result<Opened<'env>, DbError> {
        let patience = Deadline::after(PATIENCE);
        let usual = self.database.limits().lock_wait;
        let mut repeats = REPEATS;
        loop {
            let mut tx = self.open_writing(cause).await?;
            let claim = intention.claim(&mut tx, cause.name(), usual);
            let claimed = self.deadline.limit(claim).await?;
            if matches!(claimed, Ok(Claimed::First)) {
                return Ok(Opened::First(Box::new(tx)));
            }
            tx.take_back(self.deadline).await;
            match claimed {
                Ok(Claimed::Known(kept)) => return Ok(Opened::Known(kept)),
                Ok(Claimed::First) => {}
                Err(DbError::StillRunning) => self.rest(patience).await?,
                Err(DbError::Contention) if repeats > 0 => repeats = repeats.saturating_sub(1),
                Err(error) => return Err(error),
            }
        }
    }

    /// Pauses before the next attempt, or says that the first request is still running.
    async fn rest(&self, patience: Deadline) -> Result<(), DbError> {
        let enough = |deadline: Deadline| {
            deadline
                .remaining()
                .is_ok_and(|left| left > PAUSE.saturating_add(ATTEMPT))
        };
        if enough(patience) && enough(self.deadline) {
            tokio::time::sleep(PAUSE).await;
            Ok(())
        } else {
            Err(DbError::StillRunning)
        }
    }

    /// Completes the transaction with its answer, or keeps the refusal without the work. `None`
    /// means that the work may be done again.
    async fn finish_once<M: Owner, T: Answer, E: Refusal>(
        &self,
        intention: &Intention<M>,
        cause: &Cause,
        mut tx: Tx<'_>,
        result: Result<T, E>,
    ) -> Result<Option<Once<T>>, E> {
        let result = match result {
            Ok(answer) => {
                let bytes = answer.keep();
                let store = intention.store(&mut tx, cause.name(), false, &bytes);
                self.deadline
                    .limit(store)
                    .await?
                    .map(|()| answer)
                    .map_err(E::from)
            }
            Err(refusal) => Err(refusal),
        };
        match tx.end(self.deadline, result).await {
            Ok(answer) => Ok(answer.map(Once::First)),
            Err(refusal) => match refusal.keep() {
                Some(bytes) => self.keep_refusal(intention, cause, refusal, &bytes).await,
                None => Err(refusal),
            },
        }
    }

    /// Stores a final refusal in a transaction of its own, after the work was taken back. If
    /// another request with the same key was faster, its answer is the answer to both.
    async fn keep_refusal<M: Owner, T: Answer, E: Refusal>(
        &self,
        intention: &Intention<M>,
        cause: &Cause,
        refusal: E,
        bytes: &[u8],
    ) -> Result<Option<Once<T>>, E> {
        for _ in 0..=REPEATS {
            let mut tx = match self.open_once(intention, cause).await? {
                Opened::First(tx) => tx,
                Opened::Known(kept) => return kept.read().map(Some),
            };
            let store = intention.store(&mut tx, cause.name(), true, bytes);
            let stored = self.deadline.limit(store).await?;
            if tx.end(self.deadline, stored).await?.is_some() {
                return Err(refusal);
            }
        }
        Err(DbError::Contention.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-055, ARC-030.
    #[test]
    fn a_key_is_a_uuid_that_somebody_has_made() {
        let text = "0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01";
        assert_eq!(IdempotencyKey::parse(text).unwrap().to_string(), text);
        let upper = IdempotencyKey::parse(&text.to_uppercase()).unwrap();
        assert_eq!(upper, IdempotencyKey::parse(text).unwrap());
        for refused in [
            "",
            "00000000-0000-0000-0000-000000000000",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "0193f0a27c4e7d119b6a2f6c0e9d4a01",
            "0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a0",
            "0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a0g",
            "0193f0a2-7c4e-7d11-cb6a-2f6c0e9d4a01",
            "+193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01",
            "{0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01}",
            " 0193f0a2-7c4e-7d11-9b6a-2f6c0e9d4a01",
        ] {
            let field = "idempotency_key";
            let error = GeneralError::InvalidRequest { field };
            assert_eq!(IdempotencyKey::parse(refused), Err(error), "{refused}");
        }
    }
}

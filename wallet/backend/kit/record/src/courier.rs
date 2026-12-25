// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Hands the chains to the watch, in order and from where the watch stands. It runs beside the
//! work of the part: no operation waits for it.

use core::future::Future;
use std::time::Duration;

use kit_db::{Cause, Context, DbError, Owner};
use proofs::{CellId, Hash, Word as _};

use crate::store::{ChainHead, MarkSent, ReadAfter, ReadOne, WaitingChains};
use crate::{Entry, Journal};

/// The other side did not answer or refused. Nothing is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkFault;

/// The collector of the watch.
pub trait WatchLink: Send + Sync {
    /// Number and hash of the last record of a chain that the watch holds.
    fn head(
        &self,
        part: &str,
        chain: &str,
    ) -> impl Future<Output = Result<(u64, Hash), LinkFault>> + Send;

    /// Records that follow that one.
    fn take(
        &self,
        part: &str,
        chain: &str,
        entries: &[Entry],
    ) -> impl Future<Output = Result<(), LinkFault>> + Send;

    /// The signed mark of a chain.
    fn mark(
        &self,
        mark: &Mark,
        signature: &[u8],
    ) -> impl Future<Output = Result<(), LinkFault>> + Send;
}

/// The key of the instance.
pub trait MarkSigner: Send + Sync {
    /// The signature; nothing if the key cannot be used.
    fn sign(&self, content: &[u8]) -> Option<Vec<u8>>;
}

/// The last record of a chain at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The program.
    pub part: &'static str,
    /// The chain of the instance.
    pub chain: String,
    /// Number of the last record.
    pub seq: u64,
    /// Its hash.
    pub hash: Hash,
    /// When, in ms of the database.
    pub at: u64,
}

impl Mark {
    /// What is signed: `mark <part> <instance> <seq> <hash> <at> <cell>`.
    #[must_use]
    pub fn content(&self, cell: &CellId) -> Vec<u8> {
        let (seq, hash, at) = (self.seq.write(), self.hash.write(), self.at.write());
        let (part, chain, cell) = (self.part, &self.chain, cell.write());
        format!("mark {part} {chain} {seq} {hash} {at} {cell}").into_bytes()
    }
}

/// Why a chain was not delivered. All but the first two are an alarm.
#[derive(Debug, PartialEq, Eq)]
pub enum DeliveryFault {
    /// The database did not do it.
    Database(DbError),
    /// The watch did not answer or refused.
    Link,
    /// The watch holds more than the database: a chain was turned back.
    Ahead,
    /// The watch holds another record under a number.
    Differs,
    /// A stored record cannot be read.
    Unreadable,
    /// No mark could be signed.
    Signer,
}

impl From<DbError> for DeliveryFault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

/// Delivers the chains of one module.
pub struct Courier<L> {
    link: L,
    patience: Duration,
}

impl<L: WatchLink> Courier<L> {
    /// A courier that waits this long for each answer of the watch.
    pub const fn new(link: L, patience: Duration) -> Self {
        Self { link, patience }
    }

    async fn ask<T>(
        &self,
        call: impl Future<Output = Result<T, LinkFault>>,
    ) -> Result<T, DeliveryFault> {
        let answer = tokio::time::timeout(self.patience, call).await;
        answer.ok().and_then(Result::ok).ok_or(DeliveryFault::Link)
    }

    /// Delivers what waits, also of instances that have ended, and returns how many records the
    /// watch has taken. A fault of one chain does not hold back the others.
    ///
    /// # Errors
    /// The first fault. What was not delivered waits for the next call.
    pub async fn deliver<M: Owner>(
        &self,
        context: &mut Context,
        _: M,
    ) -> Result<usize, DeliveryFault> {
        let chains = waiting::<M>(context).await?;
        let (mut taken, mut first_fault) = (0_usize, None);
        for (chain, part, _) in chains {
            match self.chain::<M>(context, &part, &chain).await {
                Ok(count) => taken = taken.saturating_add(count),
                Err(fault) => first_fault = first_fault.or(Some(fault)),
            }
        }
        first_fault.map_or(Ok(taken), Err)
    }

    /// Continues one chain from where the watch stands.
    async fn chain<M: Owner>(
        &self,
        context: &mut Context,
        part: &str,
        chain: &str,
    ) -> Result<usize, DeliveryFault> {
        let (seq, hash) = self.ask(self.link.head(part, chain)).await?;
        let mut at = i64::try_from(seq).map_err(|_| DeliveryFault::Ahead)?;
        // Read after the answer of the watch: another courier may have delivered meanwhile.
        let last = head::<M>(context, chain).await?.map_or(0, |found| found.0);
        if at > last {
            return Err(DeliveryFault::Ahead);
        }
        if let Some(own) = one::<M>(context, chain, at).await?
            && Hash::of(own.as_bytes()) != hash
        {
            return Err(DeliveryFault::Differs);
        }
        let mut taken = 0_usize;
        // What is written from now on waits for the next call, so that no chain holds the rest.
        while at < last {
            let rows = after::<M>(context, chain, at).await?;
            let Some(&(newest, _)) = rows.last() else {
                break;
            };
            let entries: Result<Vec<_>, _> = rows.iter().map(|(_, e)| Entry::read(e)).collect();
            let entries = entries.map_err(|_| DeliveryFault::Unreadable)?;
            self.ask(self.link.take(part, chain, &entries)).await?;
            (at, taken) = (newest, taken.saturating_add(entries.len()));
        }
        // What the watch holds is noted, also if an earlier note was lost.
        if at > 0 {
            let chain = chain.to_owned();
            context
                .transaction_boxed(Cause::job("kit.deliverRecords"), |tx| {
                    let chain = chain.clone();
                    Box::pin(async move {
                        tx.run::<MarkSent<M>>((&chain, at)).await?;
                        Ok::<_, DbError>(())
                    })
                })
                .await?;
        }
        Ok(taken)
    }

    /// Signs and hands over the mark of this instance, every second while it runs. Nothing for
    /// an instance that has written nothing.
    ///
    /// # Errors
    /// See [`DeliveryFault`].
    pub async fn mark<M: Owner>(
        &self,
        context: &mut Context,
        _: M,
        journal: &Journal,
        signer: &impl MarkSigner,
        cell: &CellId,
    ) -> Result<Option<Mark>, DeliveryFault> {
        let chain = journal.chain::<M>();
        let Some((seq, hash, now)) = head::<M>(context, &chain).await? else {
            return Ok(None);
        };
        let mark = Mark {
            part: journal.part(),
            chain,
            seq: u64::try_from(seq).map_err(|_| DeliveryFault::Unreadable)?,
            hash: Hash::from(*hash.as_bytes()),
            at: u64::try_from(now).map_err(|_| DeliveryFault::Unreadable)?,
        };
        let signature = signer.sign(&mark.content(cell));
        let signature = signature.ok_or(DeliveryFault::Signer)?;
        self.ask(self.link.mark(&mark, &signature)).await?;
        Ok(Some(mark))
    }
}

async fn waiting<M: Owner>(context: &mut Context) -> Result<Vec<(String, String, i64)>, DbError> {
    context
        .read_boxed(|rx| Box::pin(async move { rx.all::<WaitingChains<M>>(()).await }))
        .await
}

async fn one<M: Owner>(
    context: &mut Context,
    chain: &str,
    seq: i64,
) -> Result<Option<String>, DbError> {
    let chain = chain.to_owned();
    let row = context
        .read_boxed(|rx| {
            let chain = chain.clone();
            Box::pin(async move { rx.optional::<ReadOne<M>>((&chain, seq)).await })
        })
        .await?;
    Ok(row.map(|(entry,)| entry))
}

async fn after<M: Owner>(
    context: &mut Context,
    chain: &str,
    seq: i64,
) -> Result<Vec<(i64, String)>, DbError> {
    let chain = chain.to_owned();
    context
        .read_boxed(|rx| {
            let chain = chain.clone();
            Box::pin(async move { rx.all::<ReadAfter<M>>((&chain, seq)).await })
        })
        .await
}

async fn head<M: Owner>(
    context: &mut Context,
    chain: &str,
) -> Result<Option<(i64, kit_db::Digest, i64)>, DbError> {
    let chain = chain.to_owned();
    context
        .read_boxed(|rx| {
            let chain = chain.clone();
            Box::pin(async move { rx.optional::<ChainHead<M>>((&chain,)).await })
        })
        .await
}

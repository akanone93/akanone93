// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The seal: signed blocks over all journals, their verification and the root statements.

use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::JournalId;

use crate::chain::{block_root, journal_digest};
use crate::queries::{
    AddBlock, BlockContents, BlockOfRoot, Blocks, BrokenRoot, ChainHead, ChainLength,
    LooseJournals, MakeRoot, MarkHanded, RootOfBlock, SealLag, UnsealedContents, WaitingRoots,
};
use crate::values::{Key, count};
use crate::{ChainKey, Fault, Ledger, LedgerBlockSealed, LedgerEvent, RootStatement, Watch};

/// The most journals of one block.
const BLOCK_JOURNALS: i64 = 1000;
/// How many blocks one step of a verification reads.
const BATCH: i64 = 10;

/// What a verification of the seal has found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SealReport {
    /// The first block that does not fit the journals, the chain, the key or a root that was
    /// written down for the watch.
    pub first_wrong_block: Option<u64>,
    /// Journals that are neither in a block nor waiting for one.
    pub loose_journals: Vec<JournalId>,
}

impl SealReport {
    /// Whether nothing was found.
    #[must_use]
    pub const fn is_unbroken(&self) -> bool {
        self.first_wrong_block.is_none() && self.loose_journals.is_empty()
    }
}

/// Whether work is more than 15 minutes late (`LED-074`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SealDelay {
    /// A journal waits for its block.
    pub seal: bool,
    /// A root waits for the watch.
    pub root: bool,
}

struct Stored {
    number: i64,
    first: RowId,
    last: RowId,
    journals: i32,
    root: Vec<u8>,
    previous: Vec<u8>,
    key_name: String,
    signature: Vec<u8>,
}

/// One journal of a block: block, place, ID and content.
type Member = (i64, i32, RowId, Option<String>);

impl Ledger {
    fn chain_key(&self) -> Result<&dyn ChainKey, Fault> {
        let key = self.key.as_deref();
        key.ok_or_else(|| crate::Unavailable.into())
    }

    /// Puts the oldest waiting journals into the next block, signed with the chain key. Answers
    /// the number of journals sealed; 0 where none waits or another instance was faster.
    ///
    /// # Errors
    /// `DependencyUnavailable` without the key service; every `DbError` as `Database`.
    pub async fn seal_next(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let (head, waiting) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let head = rx.optional::<ChainHead>(()).await?;
                    let waiting = rx.all::<UnsealedContents>((BLOCK_JOURNALS,)).await?;
                    Ok::<_, Fault>((head, waiting))
                })
            })
            .await?;
        let Some((last_journal, _)) = waiting.last() else {
            return Ok(0);
        };
        let last_journal = JournalId::read(*last_journal)?;
        let (number, previous) = head.unwrap_or_else(|| (0, vec![0; 32]));
        let number = number.checked_add(1).ok_or(Fault::Damaged("block"))?;
        let digests = waiting
            .iter()
            .map(|(_, content)| journal_digest(content))
            .collect::<Result<Vec<_>, _>>()?;
        let root = block_root(number, &previous, &digests)?;
        let boundary = Boundary::new("ledger.SealNext", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let signed = self.chain_key()?.sign(&root).await?;
        let ids: Vec<RowId> = waiting.iter().map(|(id, _)| *id).collect();
        let event = LedgerBlockSealed {
            block_no: count(number)?,
            last_journal_id: last_journal,
            hash: crate::values::hash(&root)?,
        };
        let block = (number, previous, root, signed, ids);
        let boundary = Boundary::new("ledger.SealNext", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let added = ctx
            .transaction_boxed(Cause::job("ledger.Seal"), |tx| {
                let (number, previous, root, signed, ids) = &block;
                let event = event.clone();
                Box::pin(async move {
                    let params = (
                        *number,
                        previous.as_slice(),
                        root.as_slice(),
                        &*signed.key_name,
                        signed.bytes.as_slice(),
                        ids.as_slice(),
                    );
                    let outcome = tx.optional::<AddBlock>(params).await?;
                    match outcome.as_ref().map(|(text,)| text.as_str()) {
                        Some("DONE") => {
                            self.tell(tx, LedgerEvent::BlockSealed(event)).await?;
                            Ok(ids.len())
                        }
                        Some("BEHIND") => Ok(0),
                        _ => Err(Fault::Damaged("outcome")),
                    }
                })
            })
            .await?;
        Ok(added)
    }

    /// Verifies the seal from a block on, reading only (`LED-073`). `anchor` is the head of a
    /// statement that the watch holds; a chain without it was cut or written anew.
    ///
    /// # Errors
    /// `DependencyUnavailable` without the key service; every `DbError` as `Database`.
    pub async fn verify_seal(
        &self,
        ctx: &mut Context,
        from_block: u64,
        anchor: Option<[u8; 32]>,
    ) -> Result<SealReport, Fault> {
        let from = i64::try_from(from_block.max(1)).map_err(|_| Fault::invalid("from_block"))?;
        let (length, mut previous, broken, anchored, loose) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let length = rx.optional::<ChainLength>(()).await?.map_or(0, |row| row.0);
                    let before = from.saturating_sub(1);
                    let previous = if before == 0 {
                        Some(vec![0; 32])
                    } else {
                        rx.optional::<RootOfBlock>((before,))
                            .await?
                            .map(|row| row.0)
                    };
                    let broken = rx.optional::<BrokenRoot>(()).await?.and_then(|row| row.0);
                    let anchored = match anchor.as_ref() {
                        Some(head) => rx.optional::<BlockOfRoot>((head,)).await?.is_some(),
                        None => true,
                    };
                    let loose = rx.all::<LooseJournals>(()).await?;
                    Ok::<_, Fault>((length, previous, broken, anchored, loose))
                })
            })
            .await?;
        let mut wrong = None;
        if previous.is_none() && from <= length {
            wrong = Some(from.saturating_sub(1));
        }
        let mut next = from;
        while wrong.is_none() && next <= length {
            let to = next.saturating_add(BATCH - 1).min(length);
            let (blocks, members) = read_blocks(ctx, next, to).await?;
            let before = previous.take().unwrap_or_default();
            (wrong, previous) = self
                .verify_batch(next, to, before, &blocks, &members)
                .await?;
            next = to.saturating_add(1);
        }
        let cut = (!anchored).then(|| length.saturating_add(1));
        let first = [wrong, broken, cut].into_iter().flatten().min();
        Ok(SealReport {
            first_wrong_block: first.map(count).transpose()?,
            loose_journals: loose
                .into_iter()
                .map(|(id,)| JournalId::read(id))
                .collect::<Result<_, _>>()?,
        })
    }

    /// The first wrong block of a batch, or the root that the next batch follows.
    async fn verify_batch(
        &self,
        from: i64,
        to: i64,
        mut previous: Vec<u8>,
        blocks: &[Stored],
        members: &[Member],
    ) -> Result<(Option<i64>, Option<Vec<u8>>), Fault> {
        let mut blocks = blocks.iter().peekable();
        for number in from..=to {
            let Some(block) = blocks.next_if(|block| block.number == number) else {
                return Ok((Some(number), None));
            };
            let own: Vec<&Member> = members.iter().filter(|m| m.0 == number).collect();
            let Some(root) = fitting_root(block, &previous, &own)? else {
                return Ok((Some(number), None));
            };
            let key = self.chain_key()?;
            if !key.verify(&block.key_name, &root, &block.signature).await? {
                return Ok((Some(number), None));
            }
            previous = root.to_vec();
        }
        Ok((None, Some(previous)))
    }

    /// Writes down the root of the present chain and hands every waiting statement to the
    /// watch, in their order (`LED-072`). Answers how many were handed over.
    ///
    /// # Errors
    /// `DependencyUnavailable` where the watch does not take one; it stays waiting.
    pub async fn hand_roots(&self, ctx: &mut Context, watch: &dyn Watch) -> Result<usize, Fault> {
        let boundary = Boundary::new("ledger.HandRoots", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let waiting = ctx
            .transaction_boxed(Cause::job("ledger.Root"), |tx| {
                Box::pin(async move {
                    tx.optional::<MakeRoot>(()).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await;
        waiting?;
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WaitingRoots>(()).await?) })
            })
            .await?;
        let mut handed = 0_usize;
        for (n, journals, head, previous) in waiting {
            let statement = RootStatement {
                n: count(n)?,
                count: count(journals)?,
                head: fixed(&head)?,
                previous: fixed(&previous)?,
            };
            watch.hand(&statement).await?;
            let boundary = Boundary::new("ledger.HandRoots", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::job("ledger.Root"), |tx| {
                Box::pin(async move {
                    tx.optional::<MarkHanded>((n,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
            handed = handed.saturating_add(1);
        }
        Ok(handed)
    }

    /// The number and the root of the last block, which name the state of the whole ledger.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn chain_head(&self, ctx: &mut Context) -> Result<Option<(u64, [u8; 32])>, Fault> {
        let read = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<ChainHead>(()).await?) })
        });
        let head = read.await?.map(|(number, root)| {
            let root = <[u8; 32]>::try_from(root).map_err(|_| Fault::Damaged("root"))?;
            Ok((count(number)?, root))
        });
        head.transpose()
    }

    /// Whether the seal or the roots are late.
    ///
    /// # Errors
    /// Every `DbError` as `Database`.
    pub async fn seal_delay(&self, ctx: &mut Context) -> Result<SealDelay, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<SealLag>(()).await?) })
            })
            .await?;
        let (seal, root) = found.ok_or(Fault::Damaged("answer"))?;
        Ok(SealDelay { seal, root })
    }
}

fn fixed(bytes: &[u8]) -> Result<[u8; 32], Fault> {
    <[u8; 32]>::try_from(bytes).map_err(|_| Fault::Damaged("root"))
}

async fn read_blocks(
    ctx: &mut Context,
    from: i64,
    to: i64,
) -> Result<(Vec<Stored>, Vec<Member>), Fault> {
    let (blocks, members) = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                let blocks = rx.all::<Blocks>((from, to)).await?;
                let members = rx.all::<BlockContents>((from, to)).await?;
                Ok::<_, Fault>((blocks, members))
            })
        })
        .await?;
    let blocks = blocks
        .into_iter()
        .map(
            |(number, first, last, journals, root, previous, key_name, signature)| Stored {
                number,
                first,
                last,
                journals,
                root,
                previous,
                key_name,
                signature,
            },
        )
        .collect();
    Ok((blocks, members))
}

/// The root of a block, if the block, the journals in their places and the chain agree.
fn fitting_root(
    block: &Stored,
    previous: &[u8],
    members: &[&Member],
) -> Result<Option<[u8; 32]>, Fault> {
    let placed = members.iter().zip(1_i32..).all(|(m, place)| m.1 == place);
    let whole = usize::try_from(block.journals).is_ok_and(|n| n == members.len())
        && members.first().is_some_and(|m| m.2 == block.first)
        && members.last().is_some_and(|m| m.2 == block.last);
    if !placed || !whole || block.previous != previous {
        return Ok(None);
    }
    let mut digests = Vec::with_capacity(members.len());
    for member in members {
        let Some(content) = member.3.as_deref() else {
            return Ok(None);
        };
        digests.push(journal_digest(content)?);
    }
    let root = block_root(block.number, previous, &digests)?;
    Ok((block.root == root).then_some(root))
}

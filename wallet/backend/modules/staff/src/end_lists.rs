// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists from which every part knows the keys of the tokens of staff and which
//! sessions have ended (proofs §2.4, `IDN-054`, `IDN-051`). The program calls
//! [`publish_list`] more often than every 5 s; each list is signed and kept with its number and
//! time in one transaction, and parts fetch the kept lists with [`lists_from`]. Publications of
//! all programs happen one after the other, numbers have no gap and no time goes back.

use std::sync::Arc;

use kit_db::{At, Cause, Context, DbError, Tx};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::SessionId;
use kit_request::{Home, ListItem, ListOwner, make_list};
use proofs::PersonKey;

use crate::Outside;
use crate::fault::Fault;
use crate::module::StaffModule;
use crate::queries::{AddSignedList, DropOldLists, ListTold, SignedLists};
use crate::queries::{AddTokenKey, EndTokenKey, KeysListed, ListEnds, LockListState};
use crate::queries::{RaiseListTime, ReadyKeys, SameTokenKey, TokenKeys};

const CAUSE: Cause = Cause::operation("staff.GetLists");
/// The most ended sessions of 10 minutes; with more no list is made, and every part refuses.
const MOST: usize = 1_000;

/// Signs bytes with the key of the lists of `staff`; nothing if it cannot.
pub type Sign<'a> = dyn Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync + 'a;

/// Why nothing was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListRefusal {
    /// What is no key, or a name that has another key.
    Key,
    /// The database or what it holds does not allow it.
    Unavailable,
}

impl From<DbError> for ListRefusal {
    fn from(_: DbError) -> Self {
        Self::Unavailable
    }
}

impl From<Fault> for ListRefusal {
    fn from(_: Fault) -> Self {
        Self::Unavailable
    }
}

/// Enters a key that signs the tokens of staff.
///
/// # Errors
/// [`ListRefusal`].
pub async fn add_token_key(
    ctx: &mut Context,
    boundaries: &Boundaries,
    name: &str,
    public: &[u8],
) -> Result<(), ListRefusal> {
    PersonKey::new(public).map_err(|_| ListRefusal::Key)?;
    boundaries.step_boundary(Boundary::new("staff.Lists", "add 1", Moment::BeforeChange));
    let done = ctx.transaction_boxed(CAUSE, |tx| {
        Box::pin(async move {
            tx.run::<AddTokenKey>((name, public)).await?;
            match tx.optional::<SameTokenKey>((name, public)).await? {
                Some((true,)) => Ok(()),
                _ => Err(ListRefusal::Key),
            }
        })
    });
    done.await
}

/// Ends a key that signs the tokens of staff. After a break-in (`broken`) no session from
/// before gets another token.
///
/// # Errors
/// [`ListRefusal`].
pub async fn end_token_key(
    ctx: &mut Context,
    boundaries: &Boundaries,
    name: &str,
    broken: bool,
) -> Result<(), ListRefusal> {
    boundaries.step_boundary(Boundary::new("staff.Lists", "end 1", Moment::BeforeChange));
    let done = ctx.transaction_boxed(CAUSE, |tx| {
        Box::pin(async move {
            tx.run::<EndTokenKey>((name, broken)).await?;
            Ok::<_, ListRefusal>(())
        })
    });
    done.await
}

async fn told(
    tx: &mut Tx<'_>,
    boundaries: &Boundaries,
    home: Home,
    sign: &Sign<'_>,
) -> Result<Option<i64>, ListRefusal> {
    // The lock of this row puts all publications in one row; the next statement reads.
    tx.run::<RaiseListTime>(()).await?;
    let state = tx.optional::<LockListState>(()).await?;
    let (sound, At(at), last) = state.ok_or(ListRefusal::Unavailable)?;
    let keys = tx.all::<TokenKeys>(()).await?;
    let ends = tx.all::<ListEnds>(()).await?;
    if !sound || ends.len() >= MOST {
        return Ok(None);
    }
    let mut items = Vec::new();
    let mut names = Vec::new();
    for (name, public, ended) in keys {
        items.push(if ended {
            ListItem::TokenEnd(name)
        } else {
            names.push(name.clone());
            ListItem::Token(name, public)
        });
    }
    for (id,) in ends {
        let session = SessionId::from_bytes(*id.as_bytes());
        items.push(ListItem::Session(
            session.map_err(|_| ListRefusal::Unavailable)?,
        ));
    }
    let n = last.checked_add(1).ok_or(ListRefusal::Unavailable)?;
    let signed = make_list(ListOwner::Staff, home, n, at, &items, sign);
    let signed = signed.map_err(|_| ListRefusal::Unavailable)?;
    boundaries.step_boundary(Boundary::new(
        "staff.Lists",
        "publish 2",
        Moment::BeforeChange,
    ));
    tx.run::<KeysListed>((&names.join(","),)).await?;
    tx.run::<ListTold>((n,)).await?;
    tx.run::<AddSignedList>((n, &signed)).await?;
    tx.run::<DropOldLists>(()).await?;
    boundaries.step_boundary(Boundary::new(
        "staff.Lists",
        "publish 3",
        Moment::BeforeChange,
    ));
    Ok(Some(n))
}

/// Makes, signs and keeps the next list and returns its number. No list, and nothing, while
/// the clock of the database stands behind a time that was already taken, or with more ends
/// than one list holds.
///
/// # Errors
/// [`ListRefusal`].
pub async fn publish_list(
    ctx: &mut Context,
    boundaries: &Boundaries,
    home: Home,
    sign: &Sign<'_>,
) -> Result<Option<i64>, ListRefusal> {
    boundaries.step_boundary(Boundary::new(
        "staff.Lists",
        "publish 1",
        Moment::BeforeChange,
    ));
    let done = ctx.transaction_boxed(CAUSE, |tx| Box::pin(told(tx, boundaries, home, sign)));
    done.await
}

/// The kept lists from this number on, in their order, at most as many as one answer holds.
///
/// # Errors
/// [`ListRefusal`].
pub async fn lists_from(ctx: &mut Context, from: i64) -> Result<Vec<Vec<u8>>, ListRefusal> {
    let rows = ctx
        .read_boxed(move |rx| {
            Box::pin(async move { Ok::<_, ListRefusal>(rx.all::<SignedLists>((from,)).await?) })
        })
        .await?;
    Ok(rows.into_iter().map(|(list,)| list).collect())
}

impl<O: Outside> StaffModule<O> {
    /// How many keys can sign a token of staff now, counted up to two: one for the work and one
    /// in reserve (`IDN-051`). Nothing if that cannot be read.
    pub async fn ready_keys(&self, ctx: &mut Context) -> Option<i64> {
        let core = Arc::clone(&self.0);
        let boundary = Boundary::new("staff.Lists", "ready 1", Moment::BeforeChange);
        core.boundaries.step_boundary(boundary);
        let found = ctx.transaction_boxed(Cause::operation("staff.Lists"), move |tx| {
            let core = Arc::clone(&core);
            Box::pin(async move {
                let rules = core.rules(tx).await?;
                let overlap = i32::try_from(rules.set.key_overlap).map_err(|_| Fault::Damaged)?;
                Ok::<_, Fault>(tx.optional::<ReadyKeys>((overlap,)).await?)
            })
        });
        found.await.ok()?.map(|(ready,)| ready)
    }
}

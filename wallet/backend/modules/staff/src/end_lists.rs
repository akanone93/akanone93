// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists from which every part knows the keys of the tokens of staff and which
//! sessions have ended (proofs §2.4, `IDN-054`, `IDN-051`). The program calls
//! [`publish_list`] more often than every 5 s. Publications of all programs happen one after
//! the other, and the time of a list never goes back.

use kit_db::{At, Cause, Context, DbError, Tx};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Instant, SessionId};
use kit_request::ListItem;
use proofs::PersonKey;

use crate::fault::Fault;
use crate::queries::{AddTokenKey, EndTokenKey, KeysListed, ListEnds, LockListState};
use crate::queries::{RaiseListTime, SameTokenKey, TokenKeys};

const CAUSE: Cause = Cause::operation("staff.GetLists");
/// The most ended sessions of 10 minutes; with more no list is made, and every part refuses.
const MOST: usize = 10_000;

/// Signs and delivers one list, complete up to this time. Whether it was delivered.
pub type Publish<'a> = dyn Fn(Instant, &[ListItem]) -> bool + Send + Sync + 'a;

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
    publish: &Publish<'_>,
) -> Result<bool, ListRefusal> {
    let state = tx.optional::<LockListState>(()).await?;
    let (sound, At(at)) = state.ok_or(ListRefusal::Unavailable)?;
    let keys = tx.all::<TokenKeys>(()).await?;
    let ends = tx.all::<ListEnds>(()).await?;
    if !sound || ends.len() >= MOST {
        return Ok(false);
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
    boundaries.step_boundary(Boundary::new(
        "staff.Lists",
        "publish 2",
        Moment::BeforeSending,
    ));
    if !publish(at, &items) {
        return Ok(false);
    }
    tx.run::<KeysListed>((&names.join(","),)).await?;
    boundaries.step_boundary(Boundary::new(
        "staff.Lists",
        "publish 3",
        Moment::BeforeChange,
    ));
    Ok(true)
}

/// Makes the next list and hands it to `publish`. No list, and `false`, while the clock of
/// the database stands behind a time that was already taken.
///
/// # Errors
/// [`ListRefusal`].
pub async fn publish_list(
    ctx: &mut Context,
    boundaries: &Boundaries,
    publish: &Publish<'_>,
) -> Result<bool, ListRefusal> {
    boundaries.step_boundary(Boundary::new(
        "staff.Lists",
        "publish 1",
        Moment::BeforeChange,
    ));
    let raised = ctx.transaction_boxed(CAUSE, |tx| {
        Box::pin(async move {
            tx.run::<RaiseListTime>(()).await?;
            Ok::<_, ListRefusal>(())
        })
    });
    raised.await?;
    boundaries.step_boundary(Boundary::new(
        "staff.Lists",
        "publish 4",
        Moment::BeforeChange,
    ));
    let done = ctx.transaction_boxed(CAUSE, |tx| Box::pin(told(tx, boundaries, publish)));
    done.await
}

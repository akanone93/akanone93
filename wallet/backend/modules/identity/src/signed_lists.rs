// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists from which every part knows the keys of tokens and what has ended
//! (proofs §2.4, `IDN-054`, `IDN-051`). The program calls [`publish_list`] more often than
//! every 5 s; each list is signed and kept with its number and time in one transaction, and
//! parts fetch the kept lists with [`lists_from`]. Publications of all programs happen one
//! after the other, numbers have no gap and the time of a list never goes back.

use kit_contract::Refusal;
use kit_db::{At, Cause, Context, Tx};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Instant, PartyId, SessionId};
use kit_request::{Home, ListItem, ListOwner, make_list};
use proofs::{PersonKey, Word as _};

use crate::IdentityError;
use crate::module::{Fault, Outside, SignIn};
use crate::queries::{AddSignedList, DropOldLists, SignedLists};
use crate::queries::{AddTokenKey, EndTokenKey, KeysListed, ListEnds, ListTold, LockListState};
use crate::queries::{PersonsBack, RaiseListTime, ReadyKeys, SameTokenKey, TokenKeys};

const CAUSE: Cause = Cause::operation("identity.WatchEnded");
/// The most ends that one list reads; the rest follows with the next.
const MOST: usize = 1_000;
/// How long an end can matter: longer than any token lives.
const KEPT_MILLIS: i64 = 600_000;

/// Signs bytes with the key of the lists of `identity`; nothing if it cannot.
pub type Sign<'a> = dyn Fn(&[u8]) -> Option<Vec<u8>> + Send + Sync + 'a;

/// Enters a key that signs session tokens. It signs only once a list has held it for
/// `identity.keyOverlap`.
///
/// # Errors
/// `WLT-0001` for what is no key or for a name that has another key.
pub async fn add_token_key(
    ctx: &mut Context,
    boundaries: &Boundaries,
    name: &str,
    public: &[u8],
) -> Result<(), Refusal<IdentityError>> {
    if PersonKey::new(public).is_err() {
        return Err(Fault::invalid("public_key").refusal());
    }
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "add 1",
        Moment::BeforeChange,
    ));
    let done = ctx.transaction_boxed(CAUSE, |tx| {
        Box::pin(async move {
            tx.run::<AddTokenKey>((name, public)).await?;
            match tx.optional::<SameTokenKey>((name, public)).await? {
                Some((true,)) => Ok(()),
                _ => Err(Fault::invalid("name")),
            }
        })
    });
    done.await.map_err(Fault::refusal)
}

/// Ends a key that signs session tokens; every part refuses its tokens with the next list.
/// After a break-in (`broken`) no session from before gets another token.
///
/// # Errors
/// What the database says.
pub async fn end_token_key(
    ctx: &mut Context,
    boundaries: &Boundaries,
    name: &str,
    broken: bool,
) -> Result<(), Refusal<IdentityError>> {
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "end 1",
        Moment::BeforeChange,
    ));
    let done = ctx.transaction_boxed(CAUSE, |tx| {
        Box::pin(async move {
            tx.run::<EndTokenKey>((name, broken)).await?;
            Ok::<_, Fault>(())
        })
    });
    done.await.map_err(Fault::refusal)
}

fn end_item(kind: &str, id: Option<[u8; 16]>, key: Option<&str>) -> Option<ListItem> {
    Some(match kind {
        "session" => ListItem::Session(SessionId::from_bytes(id?).ok()?),
        "person" => ListItem::Person(PartyId::from_bytes(id?).ok()?),
        "key" => ListItem::Thumbprint(proofs::Hash::read(key?).ok()?),
        _ => return None,
    })
}

/// What the next list says: its time, the position after it, the names of the keys it tells.
struct Content {
    complete: Instant,
    next: String,
    items: Vec<ListItem>,
    names: Vec<String>,
}

async fn content(
    tx: &mut Tx<'_>,
    at: Instant,
    before: Option<At>,
    from: &str,
    position: String,
) -> Result<Content, Fault> {
    let keys = tx.all::<TokenKeys>(()).await?;
    let ends = tx.all::<ListEnds>((from,)).await?;
    let back = tx.all::<PersonsBack>(()).await?;
    // A full list has not told everything: its time stays where the last one stood.
    let full = ends.last().filter(|_| ends.len() >= MOST);
    let (complete, next) = match full {
        Some((.., xid)) => {
            let earlier = Instant::from_unix_millis(at.unix_millis().saturating_sub(KEPT_MILLIS));
            let earlier = earlier.map_err(|_| Fault::damaged())?;
            (before.map_or(earlier, |At(at)| at), xid.clone())
        }
        None => (at, position),
    };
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
    // Ends that cannot be read stop the lists, and every part refuses: none is left out.
    for (kind, id, key, _) in &ends {
        let id = id.map(|id| *id.as_bytes());
        items.push(end_item(kind, id, key.as_deref()).ok_or_else(Fault::damaged)?);
    }
    for (party,) in back {
        let party = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())?;
        items.push(ListItem::PersonBack(party));
    }
    Ok(Content {
        complete,
        next,
        items,
        names,
    })
}

async fn told(
    tx: &mut Tx<'_>,
    boundaries: &Boundaries,
    home: Home,
    sign: &Sign<'_>,
) -> Result<Option<i64>, Fault> {
    // The lock of this row puts all publications in one row; the next statement reads.
    tx.run::<RaiseListTime>(()).await?;
    let state = tx.optional::<LockListState>(()).await?;
    let (sound, At(at), before, from, position, last) = state.ok_or_else(Fault::damaged)?;
    if !sound {
        return Ok(None);
    }
    let content = content(tx, at, before, &from, position).await?;
    let n = last.checked_add(1).ok_or_else(Fault::damaged)?;
    let complete = content.complete;
    let signed = make_list(ListOwner::Identity, home, n, complete, &content.items, sign);
    let signed = signed.map_err(|_| Fault::damaged())?;
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "publish 2",
        Moment::BeforeChange,
    ));
    tx.run::<KeysListed>((&content.names.join(","),)).await?;
    tx.run::<ListTold>((At(complete), &content.next, n)).await?;
    tx.run::<AddSignedList>((n, &signed)).await?;
    tx.run::<DropOldLists>(()).await?;
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "publish 3",
        Moment::BeforeChange,
    ));
    Ok(Some(n))
}

/// Makes, signs and keeps the next list and returns its number. No list, and nothing, while
/// the clock of the database stands behind a time that was already taken.
///
/// # Errors
/// What the database says; an end that cannot be read; a list that cannot be signed.
pub async fn publish_list(
    ctx: &mut Context,
    boundaries: &Boundaries,
    home: Home,
    sign: &Sign<'_>,
) -> Result<Option<i64>, Refusal<IdentityError>> {
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "publish 1",
        Moment::BeforeChange,
    ));
    let done = ctx.transaction_boxed(CAUSE, |tx| Box::pin(told(tx, boundaries, home, sign)));
    done.await.map_err(Fault::refusal)
}

async fn kept(ctx: &mut Context, from: i64) -> Result<Vec<Vec<u8>>, Fault> {
    let rows = ctx
        .read_boxed(move |rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<SignedLists>((from,)).await?) })
        })
        .await?;
    Ok(rows.into_iter().map(|(list,)| list).collect())
}

/// The kept lists from this number on, in their order, at most as many as one answer holds.
///
/// # Errors
/// What the database says.
pub async fn lists_from(
    ctx: &mut Context,
    from: i64,
) -> Result<Vec<Vec<u8>>, Refusal<IdentityError>> {
    kept(ctx, from).await.map_err(Fault::refusal)
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.keyOverlap` in seconds, never outside its bounds.
    pub(crate) fn overlap(&self) -> Result<i32, Fault> {
        let seconds = self.settings.key_overlap_seconds.clamp(86_400, 30 * 86_400);
        i32::try_from(seconds).map_err(|_| Fault::damaged())
    }

    /// How many keys can sign a token now, counted up to two: one for the work and one in
    /// reserve (`IDN-051`). Nothing if that cannot be read.
    pub async fn ready_keys(&self, ctx: &mut Context) -> Option<i64> {
        let overlap = self.overlap().ok()?;
        let found = ctx.read_boxed(move |rx| {
            Box::pin(async move {
                let found = rx.optional::<ReadyKeys>((overlap,)).await?;
                Ok::<_, Fault>(found)
            })
        });
        found.await.ok()?.map(|(ready,)| ready)
    }
}

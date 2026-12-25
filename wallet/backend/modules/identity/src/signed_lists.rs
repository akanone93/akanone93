// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists from which every part knows the keys of tokens and what has ended
//! (proofs §2.4, `IDN-054`, `IDN-051`). The program calls [`publish_list`] more often than
//! every 5 s and hands each list to its publisher. Publications of all programs happen one
//! after the other, and the time of a list never goes back.

use kit_contract::Refusal;
use kit_db::{At, Cause, Context, Tx};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Instant, PartyId, SessionId};
use kit_request::ListItem;
use proofs::{PersonKey, Word as _};

use crate::IdentityError;
use crate::module::Fault;
use crate::queries::{AddTokenKey, EndTokenKey, KeysListed, ListEnds, ListTold, LockListState};
use crate::queries::{PersonsBack, RaiseListTime, SameTokenKey, TokenKeys};

const CAUSE: Cause = Cause::operation("identity.WatchEnded");
/// The most ends that one list reads; the rest follows with the next.
const MOST: usize = 10_000;
/// How long an end can matter: longer than any token lives.
const KEPT_MILLIS: i64 = 600_000;

/// Signs and delivers one list, complete up to this time. Whether it was delivered.
pub type Publish<'a> = dyn Fn(Instant, &[ListItem]) -> bool + Send + Sync + 'a;

/// Enters a key that signs session tokens. It signs only once a list has told it, and
/// `identity.keyOverlap` later where another key can still sign.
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

async fn told(
    tx: &mut Tx<'_>,
    boundaries: &Boundaries,
    publish: &Publish<'_>,
) -> Result<bool, Fault> {
    let state = tx.optional::<LockListState>(()).await?;
    let (sound, At(at), before, from, position) = state.ok_or_else(Fault::damaged)?;
    if !sound {
        return Ok(false);
    }
    let keys = tx.all::<TokenKeys>(()).await?;
    let ends = tx.all::<ListEnds>((&from,)).await?;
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
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "publish 2",
        Moment::BeforeSending,
    ));
    if !publish(complete, &items) {
        return Ok(false);
    }
    tx.run::<KeysListed>((&names.join(","),)).await?;
    tx.run::<ListTold>((At(complete), &next)).await?;
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "publish 3",
        Moment::BeforeChange,
    ));
    Ok(true)
}

/// Makes the next list and hands it to `publish`. No list, and `false`, while the clock of
/// the database stands behind a time that was already taken.
///
/// # Errors
/// What the database says; an end that cannot be read.
pub async fn publish_list(
    ctx: &mut Context,
    boundaries: &Boundaries,
    publish: &Publish<'_>,
) -> Result<bool, Refusal<IdentityError>> {
    // The time is stored before a list carries it, so that no later list carries an earlier one.
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "publish 1",
        Moment::BeforeChange,
    ));
    let raised = ctx.transaction_boxed(CAUSE, |tx| {
        Box::pin(async move {
            tx.run::<RaiseListTime>(()).await?;
            Ok::<_, Fault>(())
        })
    });
    raised.await.map_err(Fault::refusal)?;
    boundaries.step_boundary(Boundary::new(
        "identity.Lists",
        "publish 4",
        Moment::BeforeChange,
    ));
    let done = ctx.transaction_boxed(CAUSE, |tx| Box::pin(told(tx, boundaries, publish)));
    done.await.map_err(Fault::refusal)
}

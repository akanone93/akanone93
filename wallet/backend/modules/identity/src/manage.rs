// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sessions of a person as a list, their end by the person, staff or `trust`, and the list
//! of what has ended for every part that serves persons (`IDN-054`).

use kit_contract::{Admitted, Caller, Halt, Module, Principal, Token};
use kit_db::{At, Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{PartyId, SessionId};

use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{EndPosition, EndSessions, EndedRecent, EndedRow, EndedSince, ListedSessions};
use crate::queries::{LiveSessions, LockAccess, LockSession, SessionOwner};
use crate::session::{Asking, Need, own, view};
use crate::tell::tell;
use crate::{EndSessionRequest, EndSessionResponse, IdentityEnded, IdentityEndedKind};
use crate::{
    IdentityError, IdentitySessionChoice, IdentitySessionState, ListSessionsRequest,
    ListSessionsResponse,
};
use crate::{WatchEndedRequest, WatchEndedResponse, op};
use kit_contract::Base64;
use kit_request::list_text;

/// The longest answer of the list of ends; the next call goes on from there.
const ENDS: usize = 1000;

/// Who ends or reads sessions: the person itself, or somebody else with the reason to note.
pub(crate) enum By {
    Person(Asking),
    Other(&'static str),
}

impl By {
    /// Sessions of companies are not built, so `business` has nothing to ask for.
    pub(crate) fn of(principal: &Principal) -> Result<Self, Fault> {
        match principal.caller() {
            Caller::Customer => Ok(Self::Person(Asking::of(principal)?)),
            Caller::Staff => Ok(Self::Other("staff")),
            _ if principal.calling_module() == Some(Module::Trust) => Ok(Self::Other("risk")),
            _ => Err(Fault::invalid("acting_for")),
        }
    }
}

/// Which sessions an end names.
#[derive(Clone, Copy)]
enum Which {
    One(RowId),
    /// All but this one.
    Others(Option<RowId>),
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.EndSession`: one session, or all others. A person reaches only the own ones.
    ///
    /// # Errors
    /// `WLT-0001` for sessions of a company and for another person than the own one, and those
    /// of the own session of a person.
    pub async fn end_session(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndSession>,
        request: EndSessionRequest,
    ) -> Result<EndSessionResponse, Halt<IdentityError>> {
        let by = By::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = match &by {
            By::Person(asking) => self.end_own(ctx, asking, &request.choice).await,
            By::Other(reason) => end_of(&self.boundaries, ctx, reason, &request.choice).await,
        };
        let ended = done.map_err(|fault| match &by {
            By::Person(asking) => fault.halt(asking.session),
            By::Other(_) => Halt::from(fault.refusal()),
        })?;
        Ok(EndSessionResponse { ended })
    }

    async fn end_own(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        choice: &IdentitySessionChoice,
    ) -> Result<u32, Fault> {
        let own_id = row(asking.session.to_bytes());
        let which = match choice {
            IdentitySessionChoice::SessionId(id) => Which::One(row(id.to_bytes())),
            IdentitySessionChoice::Others(others) => {
                if others.party_id.is_some_and(|party| party != asking.party) {
                    return Err(Fault::invalid("party_id"));
                }
                let kept = others.kept_session_id;
                if kept.is_some_and(|kept| kept != asking.session) {
                    return Err(Fault::invalid("kept_session_id"));
                }
                Which::Others(Some(own_id))
            }
            IdentitySessionChoice::Company(_) => return Err(Fault::invalid("acting_for")),
        };
        let idle = self.idle();
        let person = row(asking.party.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.manage",
            "end_own 1",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("identity.EndSession"), |tx| {
                Box::pin(async move {
                    // The list is read first, so that all rows are locked in one order.
                    let live = tx.all::<LiveSessions>((person,)).await?;
                    let targets = chosen(&live, which);
                    let verdict = own(tx, asking, (Need::Use, idle, &targets)).await?;
                    if let Err(error) = verdict {
                        return Ok::<_, Fault>(Err(error));
                    }
                    // Naming a session of somebody else is not an end of nothing (`WLT-0004`).
                    if let Which::One(one) = which
                        && targets.is_empty()
                    {
                        let owner = tx.optional::<SessionOwner>((one,)).await?;
                        if owner.and_then(|(party,)| party) != Some(person) {
                            return Err(Fault::General(GeneralError::NotFound));
                        }
                    }
                    let ended = tx.run::<EndSessions>((&targets, "signed_out")).await?;
                    tell(tx).await?;
                    Ok(Ok(ended))
                })
            })
            .await??;
        u32::try_from(done).map_err(|_| Fault::damaged())
    }

    /// `identity.ListSessions`, newest first.
    ///
    /// # Errors
    /// `WLT-0001` for a page or person that cannot be asked for, and those of the own session of
    /// a person.
    pub async fn list_sessions(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSessions>,
        request: ListSessionsRequest,
    ) -> Result<ListSessionsResponse, Halt<IdentityError>> {
        let by = By::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.listed(ctx, &by, &request).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn listed(
        &self,
        ctx: &mut Context,
        by: &By,
        request: &ListSessionsRequest,
    ) -> Result<ListSessionsResponse, Fault> {
        let size = request.page_size.unwrap_or(20);
        if !(1..=100).contains(&size) {
            return Err(Fault::invalid("page_size"));
        }
        if request.acting_for.is_some() {
            return Err(Fault::invalid("acting_for"));
        }
        let after = request
            .page_token
            .as_ref()
            .map(|token| SessionId::parse(token.as_str()).map_err(|_| Fault::invalid("page_token")))
            .transpose()?
            .map(|id| row(id.to_bytes()));
        let (party, current) = match by {
            By::Person(asking) => {
                if request.party_id.is_some_and(|party| party != asking.party) {
                    return Err(Fault::invalid("party_id"));
                }
                let need = (Need::Use, "identity.ListSessions");
                self.standing(ctx, asking, need).await?;
                (asking.party, Some(asking.session))
            }
            By::Other(_) => {
                let party = request.party_id.ok_or(Fault::invalid("party_id"))?;
                (party, None)
            }
        };
        let state = request.state.map(IdentitySessionState::code);
        self.page(ctx, (party, current), (state, after, size)).await
    }

    async fn page(
        &self,
        ctx: &mut Context,
        (party, current): (PartyId, Option<SessionId>),
        (state, after, size): (Option<&'static str>, Option<RowId>, u32),
    ) -> Result<ListSessionsResponse, Fault> {
        let person = row(party.to_bytes());
        // One more than asked for tells whether there is a next page.
        let limit = i64::from(size).saturating_add(1);
        let mut rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let values = (person, state, after, limit);
                    rx.all::<ListedSessions>(values).await.map_err(Fault::from)
                })
            })
            .await?;
        let size = usize::try_from(size).map_err(|_| Fault::damaged())?;
        let more = rows.len() > size;
        rows.truncate(size);
        let sessions = rows
            .into_iter()
            .map(|found| view(found, party, current))
            .collect::<Result<Vec<_>, _>>()?;
        let next = sessions.last().filter(|_| more);
        let next_page_token = next
            .map(|last| Token::parse(&last.id.to_string()).map_err(|_| Fault::damaged()))
            .transpose()?;
        Ok(ListSessionsResponse {
            sessions,
            next_page_token,
            as_of: self.clock.now(),
        })
    }

    /// `identity.WatchEnded`: what ended since a position, or in the last 10 min. An entry may
    /// come again; none is left out.
    ///
    /// # Errors
    /// `WLT-0001` for a position that this list never gave.
    pub async fn watch_ended(
        &self,
        ctx: &mut Context,
        _admitted: &Admitted<op::WatchEnded>,
        request: WatchEndedRequest,
    ) -> Result<WatchEndedResponse, Halt<IdentityError>> {
        if let Some(from) = request.lists_from {
            return kept(ctx, from, request.after).await;
        }
        let done = since(ctx, request.after.as_ref()).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }
}

/// The signed lists alone, as the job of a part fetches them.
async fn kept(
    ctx: &mut Context,
    from: u64,
    after: Option<Token>,
) -> Result<WatchEndedResponse, Halt<IdentityError>> {
    let damaged = || Fault::damaged().refusal();
    let from = i64::try_from(from).map_err(|_| Fault::invalid("lists_from").refusal())?;
    let found = crate::signed_lists::lists_from(ctx, from).await?;
    let lists = found.iter().map(|list| Base64::parse(&list_text(list)));
    let position = match after {
        Some(position) => position,
        None => Token::parse("0").map_err(|_| damaged())?,
    };
    Ok(WatchEndedResponse {
        ended: Vec::new(),
        position,
        lists: lists.collect::<Result<_, _>>().map_err(|_| damaged())?,
    })
}

/// The live sessions that an end names.
fn chosen(live: &[(RowId,)], which: Which) -> Vec<RowId> {
    let ids = live.iter().map(|(id,)| *id);
    match which {
        Which::One(one) => ids.filter(|id| *id == one).collect(),
        Which::Others(kept) => ids.filter(|id| Some(*id) != kept).collect(),
    }
}

/// An end by staff or `trust`.
async fn end_of(
    bounds: &Boundaries,
    ctx: &mut Context,
    reason: &'static str,
    choice: &IdentitySessionChoice,
) -> Result<u32, Fault> {
    let (party, which) = match choice {
        IdentitySessionChoice::SessionId(id) => (None, Which::One(row(id.to_bytes()))),
        IdentitySessionChoice::Others(others) => {
            let party = others.party_id.ok_or(Fault::invalid("party_id"))?;
            let kept = others.kept_session_id.map(|id| row(id.to_bytes()));
            (Some(row(party.to_bytes())), Which::Others(kept))
        }
        IdentitySessionChoice::Company(_) => return Err(Fault::invalid("acting_for")),
    };
    bounds.step_boundary(Boundary::new(
        "identity.manage",
        "end_of 1",
        Moment::BeforeChange,
    ));
    let done = ctx
        .transaction_boxed(Cause::operation("identity.EndSession"), |tx| {
            Box::pin(async move {
                let owner = match (party, which) {
                    (Some(party), _) => Some(party),
                    (None, Which::One(id)) => {
                        let found = tx.optional::<SessionOwner>((id,)).await?;
                        found.and_then(|(party,)| party)
                    }
                    (None, Which::Others(_)) => None,
                };
                let Some(owner) = owner else {
                    return Ok::<_, Fault>(0);
                };
                tx.lock::<LockAccess>(&[owner]).await?;
                let live = tx.all::<LiveSessions>((owner,)).await?;
                let targets = chosen(&live, which);
                tx.lock::<LockSession>(&targets).await?;
                let ended = tx.run::<EndSessions>((&targets, reason)).await?;
                tell(tx).await?;
                Ok(ended)
            })
        })
        .await?;
    u32::try_from(done).map_err(|_| Fault::damaged())
}

async fn since(ctx: &mut Context, after: Option<&Token>) -> Result<WatchEndedResponse, Fault> {
    let after = after.map(Token::as_str);
    if after.is_some_and(|text| text.parse::<u64>().is_err()) {
        return Err(Fault::invalid("after"));
    }
    let (position, rows) = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                // Taken before the rows are read: nothing committed later lies below it.
                let position = rx.optional::<EndPosition>(()).await?;
                let rows: Vec<EndedRow> = match after {
                    Some(after) => rx.all::<EndedSince>((after,)).await?,
                    None => rx.all::<EndedRecent>(()).await?,
                };
                Ok::<_, Fault>((position, rows))
            })
        })
        .await?;
    let full = rows.last().filter(|_| rows.len() >= ENDS);
    let position = match full {
        Some((.., xid)) => xid.clone(),
        None => position.ok_or_else(Fault::damaged)?.0,
    };
    let ended: Result<Vec<_>, Fault> = rows.into_iter().map(entry).collect();
    Ok(WatchEndedResponse {
        ended: ended?,
        position: Token::parse(&position).map_err(|_| Fault::damaged())?,
        lists: Vec::new(),
    })
}

fn entry((kind, subject, key, At(ended_at), _): EndedRow) -> Result<IdentityEnded, Fault> {
    let damaged = || Fault::General(GeneralError::StoppedForSafety);
    let kind = IdentityEndedKind::of(&kind).ok_or_else(damaged)?;
    let bytes = subject.map(|id| *id.as_bytes());
    let session_id = bytes
        .filter(|_| kind == IdentityEndedKind::Session)
        .map(|bytes| SessionId::from_bytes(bytes).map_err(|_| damaged()))
        .transpose()?;
    let party_id = bytes
        .filter(|_| kind == IdentityEndedKind::Person)
        .map(|bytes| PartyId::from_bytes(bytes).map_err(|_| damaged()))
        .transpose()?;
    let key = key
        .map(|key| Token::parse(&key).map_err(|_| damaged()))
        .transpose()?;
    Ok(IdentityEnded {
        kind,
        session_id,
        party_id,
        key,
        ended_at,
    })
}

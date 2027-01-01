// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading movements (MOV-090, MOV-092) for a customer who is party to them. The payer sees
//! the movement; the receiver sees it once the money has arrived, without what is the payer's.

use core::cmp::Reverse;

use kit_contract::{Admitted, Caller, Code, Declared, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, PartyId, WalletId};
use kit_money::Money;

use crate::engine::{Fault, row};
use crate::queries::{ByReference, Changes, ListOwn};
use crate::stored::{Stored, load, load_many};
use crate::{
    Engine, ListRequest, ListResponse, Movement, MovementDetails, MovementPayer, MovementState,
    MovementTransition,
};

const PAGE: u32 = 20;
const LARGEST_PAGE: u32 = 100;

/// Only a customer for themself. Staff need the proofs of MOV-095 and other roles their own
/// rules, which are not built.
fn reader<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let principal = admitted.principal();
    if principal.caller() != Caller::Customer || principal.acting_for().is_some() {
        return Err(Fault::General(GeneralError::FeatureDisabled));
    }
    let session = admitted.evidence().session();
    let session = session.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
    Ok(session.party())
}

/// Whose movement a person may look at alone: the own one, or that of the adult for whom they act
/// with the right to see (PTY-121).
fn looking<O: Declared>(admitted: &Admitted<O>) -> Result<PartyId, Fault> {
    let Some(acting) = admitted.principal().acting_for() else {
        return reader(admitted);
    };
    let owner = PartyId::parse(acting.whom().as_str()).ok();
    let helps = acting.holds("help.view") && admitted.principal().caller() == Caller::Customer;
    let none = || Fault::General(GeneralError::FeatureDisabled);
    owner.filter(|_| helps).ok_or_else(none)
}

/// The movement as `me` may see it; nothing for who is no party to it (MOV-090).
fn seen_by(stored: Stored, me: PartyId) -> Option<Movement> {
    if stored.party == me {
        return Some(stored.movement);
    }
    let mut movement = stored.movement;
    // An unfinished or refused movement would tell the receiver about the payer's money.
    if stored.destination_party != me || movement.state != MovementState::Completed {
        return None;
    }
    movement.total = None;
    movement
        .charges
        .retain(|charge| charge.payer == MovementPayer::Receiver);
    movement.quote_id = None;
    movement.approval_id = None;
    movement.hold_id = None;
    movement.note_ref = None;
    movement.initiator.device_id = None;
    Some(movement)
}

/// The history. All changes after the first happen in the transaction that ends the movement,
/// so their time is that of its end.
async fn history(tx: &mut Tx<'_>, movement: &Movement) -> Result<Vec<MovementTransition>, Fault> {
    let id = row(movement.movement_id.to_bytes());
    let changes = tx.all::<Changes>((id,)).await?;
    let state = |code: &str| MovementState::of(code).ok_or(Fault::Damaged("state"));
    changes
        .into_iter()
        .map(|(from, to)| {
            let at = match from {
                None => movement.created_at,
                Some(_) => movement.final_at.unwrap_or(movement.created_at),
            };
            Ok(MovementTransition {
                from: from.as_deref().map(state).transpose()?,
                to: state(&to)?,
                at,
                cause_id: None,
                actor: None,
            })
        })
        .collect()
}

async fn details(tx: &mut Tx<'_>, id: MovementId, me: PartyId) -> Result<MovementDetails, Fault> {
    let stored = load(tx, id).await?;
    let movement = stored.and_then(|stored| seen_by(stored, me));
    // Somebody else's movement and none at all are answered alike.
    let movement = movement.ok_or(Fault::General(GeneralError::NotFound))?;
    let history = history(tx, &movement).await?;
    Ok(MovementDetails {
        movement,
        history,
        links: Vec::new(),
        expected_at: None,
        records: Vec::new(),
        content: None,
    })
}

/// The place after which the next page starts.
#[derive(Clone, Copy)]
pub(crate) struct Cursor {
    pub(crate) created_ms: i64,
    pub(crate) id: [u8; 16],
}

impl Cursor {
    const FIRST: Self = Self {
        created_ms: i64::MAX,
        id: [0xff; 16],
    };

    /// These movements with the newest first, and the place where the next page starts.
    pub(crate) fn sorted(mut stored: Vec<Stored>, more: bool) -> (Vec<Stored>, Option<Self>) {
        stored.sort_by_key(|one| Reverse((one.created_ms, one.movement.movement_id.to_bytes())));
        let last = stored.last().filter(|_| more).map(|last| Self {
            created_ms: last.created_ms,
            id: last.movement.movement_id.to_bytes(),
        });
        (stored, last)
    }

    fn text(self) -> String {
        format!("{}.{:032x}", self.created_ms, u128::from_be_bytes(self.id))
    }

    fn read(token: &str) -> Option<Self> {
        let (created, id) = token.split_once('.')?;
        Some(Self {
            created_ms: created.parse().ok()?,
            id: u128::from_str_radix(id, 16).ok()?.to_be_bytes(),
        })
    }
}

/// The filters of a customer, as the database takes them.
pub(crate) struct Filters {
    pub(crate) size: u32,
    pub(crate) after: Cursor,
    to_decide: bool,
    movement_type: Option<String>,
    state: Option<&'static str>,
    currency: Option<String>,
    amounts: (Option<i64>, Option<i64>),
    times: (Option<i64>, Option<i64>),
    quote: Option<RowId>,
    wallet: Option<WalletId>,
    structured_reference: Option<String>,
    network_ref: Option<String>,
}

impl Filters {
    /// Whether no other filter than that of the page is set.
    fn nothing_else(&self) -> bool {
        self.movement_type.is_none()
            && self.state.is_none()
            && self.currency.is_none()
            && self.amounts == (None, None)
            && self.times == (None, None)
            && self.quote.is_none()
            && self.wallet.is_none()
            && self.structured_reference.is_none()
            && self.network_ref.is_none()
    }
}

fn filters(request: &ListRequest) -> Result<Filters, Fault> {
    // A filter for staff, whose reads are not built.
    if request.party_id.is_some() {
        return Err(Fault::invalid("party_id"));
    }
    let size = request.page_size.unwrap_or(PAGE);
    if !(1..=LARGEST_PAGE).contains(&size) {
        return Err(Fault::invalid("page_size"));
    }
    let after = match &request.page_token {
        None => Cursor::FIRST,
        Some(token) => Cursor::read(token.as_str()).ok_or(Fault::invalid("page_token"))?,
    };
    let (from, to) = (request.from_amount, request.to_amount);
    let currency = from.or(to).map(Money::currency);
    if to.is_some_and(|to| Some(to.currency()) != currency) {
        return Err(Fault::invalid("to_amount"));
    }
    let wallet = request.endpoint.as_ref().map(|endpoint| {
        WalletId::parse(&endpoint.to_string()).map_err(|_| Fault::invalid("endpoint"))
    });
    let filters = Filters {
        size,
        after,
        to_decide: request.to_decide,
        movement_type: request.movement_type.as_ref().map(Code::to_string),
        state: request.state.map(MovementState::code),
        currency: currency.map(|currency| currency.code().to_owned()),
        amounts: (from.map(Money::minor_units), to.map(Money::minor_units)),
        times: (
            request.from.map(Instant::unix_millis),
            request.to.map(Instant::unix_millis),
        ),
        quote: request.quote_id.map(|quote| row(quote.to_bytes())),
        wallet: wallet.transpose()?,
        structured_reference: request.structured_reference.as_ref().map(Code::to_string),
        network_ref: request.network_ref.as_ref().map(ToString::to_string),
    };
    if filters.to_decide && !filters.nothing_else() {
        return Err(Fault::invalid("to_decide"));
    }
    Ok(filters)
}

/// The IDs of this page, of which one more was read, and whether another page follows.
pub(crate) fn page_of(found: Vec<(RowId,)>, size: u32) -> Result<(Vec<RowId>, bool), Fault> {
    let size = usize::try_from(size).map_err(|_| Fault::invalid("page_size"))?;
    let more = found.len() > size;
    Ok((found.into_iter().take(size).map(|(id,)| id).collect(), more))
}

/// The token of the page after this place.
fn token(next: Option<Cursor>) -> Result<Option<Token>, Fault> {
    let next = next.map(|last| Token::parse(&last.text()));
    next.transpose().map_err(|_| Fault::Damaged("page token"))
}

impl Engine {
    async fn page(
        &self,
        tx: &mut Tx<'_>,
        me: PartyId,
        filters: &Filters,
    ) -> Result<(Vec<Movement>, Option<Cursor>), Fault> {
        if filters.to_decide {
            return self.asked_page(tx, me, filters).await;
        }
        if let Some(wallet) = filters.wallet {
            match self.parts.wallets.balance_for(tx, me, wallet).await {
                Err(wallets::Fault::General(_)) => {
                    return Err(Fault::General(GeneralError::NotFound));
                }
                other => other?,
            };
        }
        let party = me.to_string();
        // One more than the page tells whether another follows.
        let found = tx
            .all::<ListOwn>((
                &party,
                filters.after.created_ms,
                RowId::new(filters.after.id),
                i64::from(filters.size.saturating_add(1)),
                filters.movement_type.as_deref(),
                filters.state,
                filters.currency.as_deref(),
                filters.amounts.0,
                filters.amounts.1,
                filters.times.0,
                filters.times.1,
                filters.quote,
                filters.wallet.map(|wallet| row(wallet.to_bytes())),
                filters.structured_reference.as_deref(),
                filters.network_ref.as_deref(),
            ))
            .await?;
        let (ids, more) = page_of(found, filters.size)?;
        let (stored, next) = Cursor::sorted(load_many(tx, &ids).await?, more);
        let movements = stored.into_iter().filter_map(|one| seen_by(one, me));
        Ok((movements.collect(), next))
    }

    /// A movement of the caller with its history.
    pub(crate) async fn details_of<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        id: MovementId,
    ) -> Result<MovementDetails, Fault> {
        let me = looking(admitted)?;
        let boundary = Boundary::new("movement.DetailsOf", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let own = ctx
            .transaction_boxed(Cause::operation("movement.Get"), |tx| {
                Box::pin(details(tx, id, me))
            })
            .await;
        match own {
            // It may wait for their decision.
            Err(Fault::General(GeneralError::NotFound))
                if admitted.principal().acting_for().is_none() =>
            {
                self.asked_details(ctx, id, me).await
            }
            other => other,
        }
    }

    /// A movement of the caller by its reference.
    pub(crate) async fn details_by_reference<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        reference: &str,
    ) -> Result<MovementDetails, Fault> {
        let me = reader(admitted)?;
        let boundary = Boundary::new("movement.DetailsByReference", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("movement.GetByReference"), |tx| {
            Box::pin(async move {
                let found = tx.optional::<ByReference>((reference,)).await?;
                let (id,) = found.ok_or(Fault::General(GeneralError::NotFound))?;
                let id = MovementId::from_bytes(*id.as_bytes())
                    .map_err(|_| Fault::Damaged("movement"))?;
                details(tx, id, me).await
            })
        })
        .await
    }

    /// The movements of the caller, the newest first.
    pub(crate) async fn list_of<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: &ListRequest,
    ) -> Result<ListResponse, Fault> {
        let me = reader(admitted)?;
        let filters = filters(request)?;
        let filters = &filters;
        let boundary = Boundary::new("movement.ListOf", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let (movements, next) = ctx
            .transaction_boxed(Cause::operation("movement.List"), |tx| {
                Box::pin(self.page(tx, me, filters))
            })
            .await?;
        Ok(ListResponse {
            movements,
            next_page_token: token(next)?,
            as_of: self.parts.clock.now(),
        })
    }
}

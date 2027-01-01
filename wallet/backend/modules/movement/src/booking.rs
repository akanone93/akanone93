// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The booking of a movement through the provider of balances (wallets.md §4.1). The checks and
//! the counters of the limits are the first part of the booking, the state and the event its
//! last part, so that all of it becomes final together (MOV-015). The locks are taken in the
//! order movement, pricing, wallet, ledger (ARC-023).

use core::fmt::Write as _;
use std::sync::{Mutex, PoisonError};

use kit_contract::{
    Approved, CommitWith, DbStore, EntityRef, KeptApproval, Refused, Store, UuidText,
};
use kit_db::{Cause, Context, DbError, Digest, ProofClass};
use kit_errors::{Failure, GeneralError};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId};
use wallets::WalletHoldReason;
use wallets::provider::{
    CaptureHoldRequest, FirstPart, FirstStop, FirstThenBook, PlaceHoldRequest, PlaceHoldResponse,
    PostRequest, ProviderHoldFor, ProviderPosting, ProviderRelease, ReleaseHoldRequest,
    ReleaseHoldResponse,
};

use crate::engine::{Fault, held_first};
use crate::journal::{approvers, definition_of, lines};
use crate::reason::{reason, registered};
use crate::stored::Stored;
use crate::{Engine, MovementError, MovementState};

/// How long the call of the provider may still be worked on.
pub(crate) const CALL_MS: i64 = 60_000;
/// The codes from this number on belong to a module and end a movement; the general ones
/// below say that something did not work.
const FIRST_OF_A_MODULE: u16 = 1000;

/// What a movement is carried out on.
pub(crate) struct Authority<'a> {
    pub(crate) cause: Cause,
    /// The proof that the cause of the authorisation names (MOV-110).
    pub(crate) class: ProofClass,
    pub(crate) hash: [u8; 32],
    /// The approval of the call, if it carries one.
    pub(crate) approved: Option<&'a Approved>,
}

/// Why the first or the last part has stopped the booking.
pub(crate) enum Stopped {
    /// The movement is no longer open.
    Closed,
    /// Refused with this reason.
    Refused(String),
    /// A part did not work.
    Failed(Box<Fault>),
}

/// What the first part of a change does to the movement.
pub(crate) enum Act {
    /// Every check, the limits and `authorised`, before a posting or a hold.
    Authorise,
    /// Money received is booked.
    Arrived(crate::receiving::Decision),
    /// Staff undo a completed movement.
    Reversed(Box<crate::reversal::Reversal>),
    /// What is owed is booked on a rule or a statement.
    Owed(Box<crate::owed_booking::Owed>),
    /// The external system has confirmed: `completed`, before the capture.
    Finish,
    /// The external system has refused: `failed` with this reason, before the release.
    Fail(String),
    /// It was never sent and does not leave any more: `failed` with this reason, before the
    /// release.
    Unsent(String),
    /// This person withdraws what has not left: `cancelled`, before the release.
    Cancel(EntityRef),
    /// The claimant takes the money: `completed`.
    Claim(crate::claims::Taking),
    /// Nobody has taken it: `expired`, or `cancelled` by this person.
    Unclaimed(Option<EntityRef>),
    /// A report of the service is booked, and the movement takes its end if the report is the
    /// last one.
    Served {
        seq: i32,
        end: Option<MovementState>,
    },
}

/// The first and the last part of one change of the movement through the provider.
pub(crate) struct Booking<'e> {
    engine: &'e Engine,
    id: MovementId,
    act: Act,
    proof: (ProofClass, Digest),
    pub(crate) stopped: Mutex<Option<Stopped>>,
}

impl Booking<'_> {
    fn keep(&self, stopped: Stopped) {
        let mut slot = self.stopped.lock().unwrap_or_else(PoisonError::into_inner);
        *slot = Some(stopped);
    }

    /// Keeps the fault; the error stands for it towards the provider, which takes all back.
    fn failed(&self, fault: Fault) -> DbError {
        self.keep(Stopped::Failed(Box::new(fault)));
        DbError::Spoiled
    }
}

impl<R: Sync> FirstPart<DbStore, R> for Booking<'_> {
    fn proof(&self) -> Option<(ProofClass, Digest)> {
        Some(self.proof)
    }

    async fn run(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &R,
    ) -> Result<(), FirstStop> {
        let done = match &self.act {
            Act::Cancel(_) => self.engine.withdrawn(tx, self.id).await,
            Act::Authorise => self.engine.authorise(tx, self.id).await,
            Act::Arrived(decision) => self.engine.arrived(tx, self.id, *decision).await,
            Act::Reversed(one) => self.engine.reversed(tx, self.id, one).await,
            Act::Owed(one) => self.engine.owed(tx, self.id, one).await,
            Act::Finish => self.engine.settle(tx, self.id, None).await,
            Act::Fail(reason) => self.engine.settle(tx, self.id, Some(reason)).await,
            Act::Unsent(reason) => self.engine.unsent(tx, self.id, reason).await,
            Act::Served { seq, end } => self.engine.served(tx, self.id, *seq, *end).await,
            Act::Claim(taking) => self.engine.claimed(tx, self.id, taking).await,
            Act::Unclaimed(by) => self.engine.unclaimed(tx, self.id, by.is_some()).await,
        };
        match done {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.keep(Stopped::Closed);
                Err(FirstStop::Refused(Vec::new()))
            }
            // Only what speaks against an authorisation is kept under its key for ever: a
            // later step must be free to try again.
            Err(fault) => Err(match reason(&fault) {
                Some(reason) if matches!(self.act, Act::Authorise) => {
                    FirstStop::Refused(reason.into_bytes())
                }
                _ => FirstStop::Database(self.failed(fault)),
            }),
        }
    }

    /// The provider asks this also for what it has stored before, so the movement takes its
    /// reason from here. The provider itself only says that it did not book.
    fn refusal(&self, kept: &[u8]) -> Refused {
        let reason = core::str::from_utf8(kept).unwrap_or_default();
        self.keep(if reason.is_empty() {
            Stopped::Closed
        } else {
            Stopped::Refused(reason.to_owned())
        });
        GeneralError::NotAllowed.into()
    }
}

impl CommitWith<DbStore, ProviderPosting> for Booking<'_> {
    async fn commit(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &ProviderPosting,
    ) -> Result<(), Failure> {
        let done = match &self.act {
            Act::Authorise => self.engine.complete(tx, self.id).await,
            Act::Unclaimed(by) => self.engine.gave_up(tx, self.id, by.clone()).await,
            Act::Owed(_) => self.engine.owed_booked(tx, self.id).await,
            // A part that is not the last changes no state.
            // Money received announces itself, and what is held has no event.
            Act::Served { end: None, .. } | Act::Arrived(_) => Ok(()),
            _ => self.engine.announce(tx, self.id).await,
        };
        done.map_err(|fault| Failure::internal(self.failed(fault)))
    }
}

impl CommitWith<DbStore, PlaceHoldResponse> for Booking<'_> {
    async fn commit(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        placed: &PlaceHoldResponse,
    ) -> Result<(), Failure> {
        let done = self.engine.reserved(tx, self.id, placed.hold_id).await;
        done.map_err(|fault| Failure::internal(self.failed(fault)))
    }
}

impl CommitWith<DbStore, ReleaseHoldResponse> for Booking<'_> {
    async fn commit(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        _: &ReleaseHoldResponse,
    ) -> Result<(), Failure> {
        let done = match &self.act {
            Act::Cancel(by) => self.engine.cancelled(tx, self.id, by.clone()).await,
            Act::Served {
                end: Some(MovementState::Cancelled),
                ..
            } => self.engine.released(tx, self.id).await,
            _ => self.engine.announce(tx, self.id).await,
        };
        done.map_err(|fault| Failure::internal(self.failed(fault)))
    }
}

/// The reason with which a refused booking ends the movement; nothing to record if it is not
/// open any more.
fn outcome(
    stopped: Option<Stopped>,
    halted: kit_contract::Halted,
) -> Result<Option<String>, Fault> {
    match (stopped, halted) {
        (Some(Stopped::Closed), _) => Ok(None),
        (Some(Stopped::Refused(reason)), _) => Ok(Some(reason)),
        (Some(Stopped::Failed(fault)), _) => Err(*fault),
        (None, kit_contract::Halted::Refused(refused)) => {
            let found = refused.failure.code();
            if found == Failure::from(GeneralError::NotFound).code() {
                Ok(Some(registered(&MovementError::DestinationNotUsable)))
            } else if found.number() >= FIRST_OF_A_MODULE {
                Ok(Some(found.to_string()))
            } else {
                Err(Fault::Booking(Box::new(refused)))
            }
        }
        (None, kit_contract::Halted::Unknown(_)) => Err(Fault::Unresolved),
    }
}

/// The steps of a movement that have a key of their own towards the provider.
pub(crate) const POST: u8 = 0x70;
pub(crate) const HOLD: u8 = 0x80;
pub(crate) const CAPTURE: u8 = 0x50;
pub(crate) const RELEASE: u8 = 0x60;
pub(crate) const REQUEST: u8 = 0x40;
const CANCEL: u8 = 0x10;
const UNSENT: u8 = 0x30;
pub(crate) const PROLONG: u8 = 0x20;
/// The second journal of a claim, the claim or its mirror: one key, so that the ledger can
/// book only one of them.
pub(crate) const CLAIMED: u8 = 0x30;

/// The key of one step of a movement: its ID with the step in the place of the version of the
/// ID, so that a step happens at most once and no key is the ID of another movement.
pub(crate) fn key_bytes(id: MovementId, step: u8) -> [u8; 16] {
    let mut bytes = id.to_bytes();
    if let Some(version) = bytes.get_mut(6) {
        *version = step | (*version & 0x0f);
    }
    bytes
}

pub(crate) fn key_of_step(id: MovementId, step: u8) -> Result<UuidText, Fault> {
    key_text(key_bytes(id, step))
}

fn key_text(bytes: [u8; 16]) -> Result<UuidText, Fault> {
    let mut text = String::new();
    for (place, byte) in bytes.iter().enumerate() {
        if matches!(place, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        write!(text, "{byte:02x}").map_err(|_| Fault::Damaged("movement"))?;
    }
    UuidText::parse(&text).map_err(|_| Fault::Damaged("movement"))
}

/// The key of the capture of one part: that of a capture with the number of the part in it.
pub(crate) fn part_key(id: MovementId, part: u16) -> Result<UuidText, Fault> {
    let mut bytes = key_bytes(id, CAPTURE);
    if let Some(tail) = bytes.last_chunk_mut::<2>() {
        *tail = (u16::from_be_bytes(*tail) ^ part).to_be_bytes();
    }
    key_text(bytes)
}

impl Engine {
    /// Goes on with an open movement: to wait for a second person, or into its booking. Answers
    /// the reason if the booking was refused and that is still to be recorded.
    pub(crate) async fn advance(
        &self,
        ctx: &mut Context,
        id: MovementId,
        authority: &Authority<'_>,
    ) -> Result<Option<String>, Fault> {
        let proof = (authority.class, Digest::new(authority.hash));
        let cause = authority.cause.with_proof(proof.0, proof.1);
        let boundary = Boundary::new("movement.Advance", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let routed = ctx.transaction_boxed(cause, |tx| Box::pin(self.route(tx, id)));
        let Some((stored, kept)) = routed.await? else {
            return Ok(None);
        };
        let drawn = self.unsettled_drawn(ctx, &stored).await?;
        let charges = self.refund_charges(ctx, &stored).await?;
        let booking = self.booking(id, Act::Authorise, proof);
        let provider = &self.parts.provider;
        let done = if held_first(&stored) {
            let request = self.hold_request(&stored, &kept)?;
            let admitted = self.call_of(&stored, authority.approved, kept, HOLD)?;
            let placed = provider.place_hold_after(ctx, &admitted, request, &booking, &booking);
            placed.await.map(|_| ())
        } else {
            let mut request = self.post_request(&stored, &kept)?;
            crate::shop::give_charges_back(&stored, &charges, &mut request.lines)?;
            crate::shop::split_refund(&stored, drawn, &mut request.lines)?;
            let admitted = self.call_of(&stored, authority.approved, kept, POST)?;
            let posted = provider.post_after(ctx, &admitted, request, &booking, &booking);
            posted.await.map(|_| ())
        };
        let Err(halt) = done else {
            return Ok(None);
        };
        let stopped = booking.stopped.into_inner();
        outcome(stopped.unwrap_or_else(PoisonError::into_inner), halt.pass())
    }

    pub(crate) fn booking(
        &self,
        id: MovementId,
        act: Act,
        proof: (ProofClass, Digest),
    ) -> Booking<'_> {
        Booking {
            engine: self,
            id,
            act,
            proof,
            stopped: Mutex::new(None),
        }
    }

    /// The reservation of the total, until the deadline of the movement at the earliest. It
    /// ends by a capture or a release only, never by time (`MOV-029`).
    fn hold_request(
        &self,
        stored: &Stored,
        kept: &[KeptApproval],
    ) -> Result<PlaceHoldRequest, Fault> {
        let movement = &stored.movement;
        Ok(PlaceHoldRequest {
            wallet_id: stored.source,
            amount: movement.total.ok_or(Fault::Damaged("total"))?,
            reason_code: WalletHoldReason::Payment,
            expires_at: Instant::from_unix_millis(self.deadline(stored)?)
                .map_err(|_| Fault::Damaged("instant"))?,
            held_for: ProviderHoldFor::Movement(movement.movement_id),
            approved_by: approvers(stored, kept)?,
            hold_id: None,
        })
    }

    pub(crate) fn deadline(&self, stored: &Stored) -> Result<i64, Fault> {
        let movement = &stored.movement;
        if let Some(served) = &stored.service {
            return Ok(stored.created_ms.saturating_add(served.lifetime_ms));
        }
        let rules = self
            .parts
            .configuration
            .sending(movement.movement_type.as_str(), movement.amount.currency())
            .ok_or(MovementError::NetworkUnavailable)?;
        Ok(stored.created_ms.saturating_add(rules.deadline_ms))
    }

    /// Until when a movement that is authorised now may leave (`MOV-114`); nothing for one
    /// that a module serves.
    pub(crate) fn send_until(&self, stored: &Stored) -> Result<Option<i64>, Fault> {
        if stored.service.is_some() {
            return Ok(None);
        }
        let rules = self
            .send_rules(stored)
            .ok_or(MovementError::NetworkUnavailable)?;
        // The bounds of `movement.sendWindow`: 30 s to 24 h.
        let window = rules.send_window_ms.clamp(30_000, 86_400_000);
        Ok(Some(self.now().saturating_add(window)))
    }

    /// Books the verdict of the external system: the capture and `completed`, or the release
    /// and `failed`, each in one transaction (`MOV-021`, `MOV-022`). A refusal here changes
    /// nothing and is tried again: what has left is never decided by this side.
    pub(crate) async fn book(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        failed: Option<String>,
    ) -> Result<(), Fault> {
        let id = stored.movement.movement_id;
        let hold_id = stored.movement.hold_id.ok_or(Fault::Damaged("hold"))?;
        let proof = (ProofClass::Person, Digest::new(stored.approval_hash));
        let finish = failed.is_none();
        let act = failed.map_or(Act::Finish, Act::Fail);
        let booking = self.booking(id, act, proof);
        let provider = &self.parts.provider;
        let discount = self.discount_of(ctx, stored).await?;
        let done = if finish {
            let request = CaptureHoldRequest {
                hold_id,
                movement_id: id,
                r#type: stored.movement.movement_type.clone(),
                lines: lines(definition_of(stored)?, stored, discount)?,
                release_rest: true,
            };
            let admitted = self.call_of(stored, None, Vec::new(), CAPTURE)?;
            let captured = provider.capture_hold_after(ctx, &admitted, request, &booking, &booking);
            captured.await.map(|_| ())
        } else {
            let request = ReleaseHoldRequest {
                hold_id,
                part: ProviderRelease::All(true),
            };
            let admitted = self.call_of(stored, None, Vec::new(), RELEASE)?;
            let released = provider.release_hold_after(ctx, &admitted, request, &booking, &booking);
            released.await.map(|_| ())
        };
        let Err(halt) = done else {
            return Ok(());
        };
        let stopped = booking.stopped.into_inner();
        match (stopped.unwrap_or_else(PoisonError::into_inner), halt.pass()) {
            (Some(Stopped::Closed), _) => Ok(()),
            (Some(Stopped::Failed(fault)), _) => Err(*fault),
            (_, kit_contract::Halted::Refused(refused)) => Err(Fault::Booking(Box::new(refused))),
            (_, kit_contract::Halted::Unknown(_)) => Err(Fault::Unresolved),
        }
    }

    /// Releases the hold of a movement that has not left and ends it, or changes nothing:
    /// the row of the movement decides between this and the sending (`MOV-041`).
    pub(crate) async fn give_back(&self, ctx: &mut Context, stored: &Stored) -> Result<(), Fault> {
        let by =
            EntityRef::parse(&stored.party.to_string()).map_err(|_| Fault::Damaged("party"))?;
        self.let_go(ctx, stored, Act::Cancel(by), CANCEL).await
    }

    /// Ends with this reason what was never sent and does not leave any more, and frees its
    /// money, or changes nothing (`MOV-112`, `MOV-113`).
    pub(crate) async fn give_up(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        reason: String,
    ) -> Result<(), Fault> {
        self.let_go(ctx, stored, Act::Unsent(reason), UNSENT).await
    }

    /// Each act has its own key: that one of them came too late stands for ever.
    async fn let_go(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        act: Act,
        key: u8,
    ) -> Result<(), Fault> {
        let id = stored.movement.movement_id;
        let request = ReleaseHoldRequest {
            hold_id: stored.movement.hold_id.ok_or(Fault::Damaged("hold"))?,
            part: ProviderRelease::All(true),
        };
        let proof = (ProofClass::Person, Digest::new(stored.approval_hash));
        let booking = self.booking(id, act, proof);
        let admitted = self.call_of(stored, None, Vec::new(), key)?;
        let provider = &self.parts.provider;
        let done = provider
            .release_hold_after(ctx, &admitted, request, &booking, &booking)
            .await;
        let Err(halt) = done else {
            return Ok(());
        };
        let stopped = booking.stopped.into_inner();
        match (stopped.unwrap_or_else(PoisonError::into_inner), halt.pass()) {
            (Some(Stopped::Closed), _) => Ok(()),
            (Some(Stopped::Failed(fault)), _) => Err(*fault),
            (_, kit_contract::Halted::Refused(refused)) => Err(Fault::Booking(Box::new(refused))),
            (_, kit_contract::Halted::Unknown(_)) => Err(Fault::Unresolved),
        }
    }
}

impl Engine {
    /// Posts money that came in, and ends its movement in the same transaction.
    pub(crate) async fn post_arrival(
        &self,
        ctx: &mut Context,
        id: MovementId,
        proof: (ProofClass, Digest),
        stored: &Stored,
        decision: crate::receiving::Decision,
        request: PostRequest,
    ) -> Result<(), Fault> {
        let admitted = self.call_of(stored, None, Vec::new(), decision.key())?;
        let booking = self.booking(id, Act::Arrived(decision), proof);
        let provider = &self.parts.provider;
        let posted = provider.post_after(ctx, &admitted, request, &booking, &booking);
        let Err(halt) = posted.await else {
            return Ok(());
        };
        let stopped = booking.stopped.into_inner();
        match outcome(stopped.unwrap_or_else(PoisonError::into_inner), halt.pass())? {
            Some(_) => Err(MovementError::DestinationNotUsable.into()),
            None => Ok(()),
        }
    }
}

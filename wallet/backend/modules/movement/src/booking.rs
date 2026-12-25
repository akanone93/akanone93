// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The booking of a movement through the provider of balances (wallets.md §4.1). The checks and
//! the counters of the limits are the first part of the booking, the state and the event its
//! last part, so that all of it becomes final together (MOV-015). The locks are taken in the
//! order movement, pricing, wallet, ledger (ARC-023).

use core::fmt::Write as _;
use std::sync::{Mutex, PoisonError};

use kit_contract::{
    Admitted, Approved, Call, CommitWith, DbStore, Declared, EntityRef, KeptApproval, Module,
    Principal, Refused, Store, UuidText,
};
use kit_db::{Cause, Context, DbError, Digest, ProofClass};
use kit_errors::{Failure, GeneralError};
use kit_ids::{Instant, MovementId};
use kit_money::Money;
use wallets::WalletHoldReason;
use wallets::provider::{
    CaptureHoldRequest, FirstPart, FirstStop, FirstThenBook, PlaceHoldRequest, PlaceHoldResponse,
    PostRequest, ProviderAccount, ProviderApprover, ProviderHoldFor, ProviderLine, ProviderPlace,
    ProviderPosting, ProviderRelease, ReleaseHoldRequest, ReleaseHoldResponse,
};

use crate::definitions::{Amount, Definition, Party, definition};
use crate::engine::{Fault, outbound, row};
use crate::process::{reason, registered};
use crate::queries::LockMovement;
use crate::quote::code;
use crate::sending::JOB;
use crate::stored::{Stored, hash_of, wallet as wallet_id};
use crate::submit::bytes;
use crate::{Engine, MovementError, MovementState};

/// How long the call of the provider may still be worked on.
const CALL_MS: i64 = 60_000;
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
enum Stopped {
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
    /// The external system has confirmed: `completed`, before the capture.
    Finish,
    /// The external system has refused: `failed` with this reason, before the release.
    Fail(String),
    /// This person withdraws what has not left: `cancelled`, before the release.
    Cancel(EntityRef),
}

/// The first and the last part of one change of the movement through the provider.
struct Booking<'e> {
    engine: &'e Engine,
    id: MovementId,
    act: Act,
    proof: (ProofClass, Digest),
    stopped: Mutex<Option<Stopped>>,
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
            Act::Finish => self.engine.settle(tx, self.id, None).await,
            Act::Fail(reason) => self.engine.settle(tx, self.id, Some(reason)).await,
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
        let done = match self.act {
            Act::Authorise => self.engine.complete(tx, self.id).await,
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

/// The lines of the journal of a definition with the amounts of this movement.
fn lines(
    definition: &Definition,
    stored: &Stored,
    discount: Option<Money>,
) -> Result<Vec<ProviderLine>, Fault> {
    let movement = &stored.movement;
    let total = movement.total.ok_or(Fault::Damaged("total"))?;
    let mut lines = Vec::new();
    for posting in definition.postings {
        let amount = match posting.amount {
            Amount::Amount => movement.amount,
            Amount::Received => movement.received,
            Amount::Total => total,
            Amount::Fee => stored.fee,
            Amount::Tax => stored.tax,
            Amount::Discount => discount.ok_or_else(invalid)?,
            Amount::AmountLessDiscount => {
                movement.amount.checked_sub(discount.ok_or_else(invalid)?)?
            }
            Amount::Margin | Amount::AmountLessMargin => return Err(invalid()),
        };
        if amount.minor_units() == 0 {
            continue;
        }
        let place = match (posting.party, posting.account) {
            (Party::Source, _) => ProviderPlace::Wallet(stored.source),
            (Party::Destination, _) => ProviderPlace::Wallet(wallet_id(stored.destination)?),
            (Party::Institution, account @ ("4000" | "2500" | "2400" | "2410" | "2420")) => {
                ProviderPlace::Account(ProviderAccount {
                    account_code: code(account)?,
                    owner_ref: None,
                })
            }
            (Party::Institution, _) => return Err(invalid()),
        };
        lines.push(ProviderLine {
            place,
            side: posting.side,
            amount,
        });
    }
    Ok(lines)
}

fn definition_of(stored: &Stored) -> Result<&'static Definition, Fault> {
    definition(stored.movement.movement_type.as_str())
        .filter(|known| known.version == stored.movement.definition_version)
        .ok_or_else(|| MovementError::TypeNotAvailable.into())
}

/// The payer, or everybody whose confirmation the movement keeps (wallets.md §4.1).
fn approvers(stored: &Stored, kept: &[KeptApproval]) -> Result<Vec<ProviderApprover>, Fault> {
    let payer = [(stored.party, stored.approval_hash)];
    let all: Vec<_> = if kept.is_empty() {
        payer.to_vec()
    } else {
        kept.iter().map(|one| (one.party, one.content)).collect()
    };
    all.into_iter()
        .map(|(party_id, hash)| {
            Ok(ProviderApprover {
                party_id,
                evidence_hash: hash_of(hash)?,
            })
        })
        .collect()
}

fn invalid() -> Fault {
    MovementError::DefinitionInvalid {
        amounts: Vec::new(),
    }
    .into()
}

/// The steps of a movement that have a key of their own towards the provider.
pub(crate) const POST: u8 = 0x70;
const HOLD: u8 = 0x80;
const CAPTURE: u8 = 0x50;
const RELEASE: u8 = 0x60;
pub(crate) const REQUEST: u8 = 0x40;
const CANCEL: u8 = 0x10;
const PROLONG: u8 = 0x20;

/// The key of one step of a movement: its ID with the step in the place of the version of the
/// ID, so that a step happens at most once and no key is the ID of another movement.
pub(crate) fn key_bytes(id: MovementId, step: u8) -> [u8; 16] {
    let mut bytes = id.to_bytes();
    if let Some(version) = bytes.get_mut(6) {
        *version = step | (*version & 0x0f);
    }
    bytes
}

fn key_of_step(id: MovementId, step: u8) -> Result<UuidText, Fault> {
    let mut text = String::new();
    for (place, byte) in key_bytes(id, step).iter().enumerate() {
        if matches!(place, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        write!(text, "{byte:02x}").map_err(|_| Fault::Damaged("movement"))?;
    }
    UuidText::parse(&text).map_err(|_| Fault::Damaged("movement"))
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
        let routed = ctx.transaction_boxed(cause, |tx| Box::pin(self.route(tx, id)));
        let Some((stored, kept)) = routed.await? else {
            return Ok(None);
        };
        let booking = self.booking(id, Act::Authorise, proof);
        let provider = &self.parts.provider;
        let done = if outbound(stored.movement.movement_type.as_str()) {
            let request = self.hold_request(&stored, &kept)?;
            let admitted = self.call_of(&stored, authority.approved, kept, HOLD)?;
            let placed = provider.place_hold_after(ctx, &admitted, request, &booking, &booking);
            placed.await.map(|_| ())
        } else {
            let request = self.post_request(&stored, &kept)?;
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

    fn booking(&self, id: MovementId, act: Act, proof: (ProofClass, Digest)) -> Booking<'_> {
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
        let rules = self
            .parts
            .configuration
            .sending(movement.movement_type.as_str(), movement.amount.currency())
            .ok_or(MovementError::NetworkUnavailable)?;
        Ok(stored.created_ms.saturating_add(rules.deadline_ms))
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
        let id = stored.movement.movement_id;
        let by =
            EntityRef::parse(&stored.party.to_string()).map_err(|_| Fault::Damaged("party"))?;
        let request = ReleaseHoldRequest {
            hold_id: stored.movement.hold_id.ok_or(Fault::Damaged("hold"))?,
            part: ProviderRelease::All(true),
        };
        let proof = (ProofClass::Person, Digest::new(stored.approval_hash));
        let booking = self.booking(id, Act::Cancel(by), proof);
        let admitted = self.call_of(stored, None, Vec::new(), CANCEL)?;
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

    /// Moves the end of the hold of an open movement past now, in steps of `step` from its
    /// deadline, so that the same moment is asked once (`MOV-029`).
    pub(crate) async fn prolong(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        deadline_ms: i64,
        step: Option<i64>,
    ) -> Result<(), Fault> {
        let (Some(step), Some(hold)) = (step.filter(|step| *step > 0), stored.movement.hold_id)
        else {
            return Ok(());
        };
        let passed = self.now().saturating_sub(deadline_ms).max(0);
        let steps = passed.checked_div(step).unwrap_or(0).saturating_add(1);
        let until = deadline_ms.saturating_add(steps.saturating_mul(step));
        let until = Instant::from_unix_millis(until).map_err(|_| Fault::Damaged("instant"))?;
        let admitted = self.call_of(stored, None, Vec::new(), PROLONG)?;
        let id = stored.movement.movement_id;
        let (admitted, provider) = (&admitted, &self.parts.provider);
        ctx.transaction_boxed(Cause::job(JOB), |tx| {
            Box::pin(async move {
                let states = tx.lock::<LockMovement>(&[row(id.to_bytes())]).await?;
                let open = states.iter().any(|(state,)| {
                    let state = state.as_deref().and_then(MovementState::of);
                    matches!(
                        state,
                        Some(
                            MovementState::Authorised
                                | MovementState::Dispatched
                                | MovementState::Pending
                        )
                    )
                });
                if open {
                    provider.prolong_hold(tx, admitted, hold, until).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The same content at every call for a movement, as its key asks for.
    fn post_request(&self, stored: &Stored, kept: &[KeptApproval]) -> Result<PostRequest, Fault> {
        let movement = &stored.movement;
        let definition = definition_of(stored)?;
        // The provider books under the first version of the rule of a type.
        if definition.version != 1 {
            return Err(invalid());
        }
        let created =
            Instant::from_unix_millis(stored.created_ms).map_err(|_| Fault::Damaged("instant"))?;
        let value_date = self
            .parts
            .zone
            .business_date(created, self.parts.closing)
            .map_err(|_| Fault::Damaged("instant"))?;
        Ok(PostRequest {
            movement_id: movement.movement_id,
            r#type: movement.movement_type.clone(),
            lines: lines(definition, stored, None)?,
            value_date,
            approved_by: approvers(stored, kept)?,
        })
    }

    /// The call of `wallet.Post` by this module. Where all holders had to confirm, it hands on
    /// the confirmations that the movement keeps, also when the job carries it out; else the
    /// payer's own approval, only if the call of the movement carries it for exactly the
    /// approved content.
    #[expect(
        clippy::disallowed_methods,
        reason = "the engine hands on the confirmations that it keeps with this movement"
    )]
    fn call_of<O: Declared>(
        &self,
        stored: &Stored,
        approved: Option<&Approved>,
        kept: Vec<KeptApproval>,
        step: u8,
    ) -> Result<Admitted<O>, Fault> {
        let principal = Principal::module(self.parts.cell, Module::Movement, "movement.Submit")
            .ok_or(Fault::Damaged("purpose"))?;
        let own =
            approved.filter(|seen| bytes(seen.content().as_str()) == Some(stored.approval_hash));
        let principal = match own {
            _ if !kept.is_empty() => principal
                .with_kept(kept)
                .ok_or(Fault::Damaged("approval"))?,
            Some(seen) => principal.handing_on(stored.party, seen.clone()),
            None => principal,
        };
        let deadline = Instant::from_unix_millis(self.now().saturating_add(CALL_MS))
            .map_err(|_| Fault::Damaged("instant"))?;
        let key = key_of_step(stored.movement.movement_id, step)?;
        Admitted::check(&Call::new(principal, deadline).with_key(key)).map_err(Fault::General)
    }
}

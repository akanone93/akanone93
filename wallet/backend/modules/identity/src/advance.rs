// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way of a recovery to `ready`: who it is, the waiting time, `risk` and the decision of
//! staff. The database checks every step against the proofs that it holds.

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, Call, Module, Principal};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_ids::{ApprovalId, Instant, PartyId, SessionId};
use pin::{OpenRecoveryRequest, PinApi};

use crate::complete::uuid;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::HoldRecovery;
use crate::queries::{BindRecovery, ExpireRecoveries, FindAccess, FindSession, GuardianOf};
use crate::queries::{LockAccessAlone, LockRecovery, MoveRecovery, OpenRecoveryOf, StartWaiting};
use crate::recovery::{NOT_POSSIBLE, Recovery};
use crate::risk::{About, Judged, RiskMoment, Verdict};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{IdentityError, IdentityEvent, IdentityProofKind, IdentityRecoveryCase as Case};
use crate::{IdentityRecoveryStarted, IdentityRecoveryState as State, IdentityRecoveryWaiting};
use kit_errors::GeneralError;

/// Names the person of an open recovery and tells them. The access, and then the recovery, stay
/// locked until the end of the transaction.
pub(crate) async fn bind(
    tx: &mut Tx<'_>,
    (id, case): (ApprovalId, Case),
    person: PartyId,
) -> Result<(), Fault> {
    let (key, party) = (row(id.to_bytes()), row(person.to_bytes()));
    hold(tx, party, key).await?;
    let access = tx.optional::<FindAccess>((party,)).await?;
    let access = access.ok_or(NOT_POSSIBLE)?.0;
    let fits = if case == Case::BlockedAccess {
        access == "blocked"
    } else {
        access == "open"
    };
    if !fits {
        return Err(if access == "open" {
            NOT_POSSIBLE
        } else {
            IdentityError::AccessBlocked.into()
        });
    }
    if tx.optional::<GuardianOf>((party,)).await?.is_some() {
        return Err(IdentityError::GuardianNeeded.into());
    }
    tx.run::<ExpireRecoveries>((party,)).await?;
    if let Some((other, state)) = tx.optional::<OpenRecoveryOf>((party,)).await?
        && other != key
    {
        return Err(already_open(other, &state)?);
    }
    if tx.run::<BindRecovery>((key, party)).await? == 0 {
        return Err(NOT_POSSIBLE);
    }
    let event = IdentityRecoveryStarted {
        approval_id: id,
        party_id: person,
        case,
    };
    let event = IdentityEvent::RecoveryStarted(event);
    kit_events::write(tx, id.to_string(), &event).await?;
    Ok(())
}

fn already_open(other: RowId, state: &str) -> Result<Fault, Fault> {
    let recovery_id = ApprovalId::from_bytes(*other.as_bytes()).map_err(|_| Fault::damaged())?;
    let state = kit_contract::Code::parse(state).map_err(|_| Fault::damaged())?;
    Ok(IdentityError::RecoveryOpen { recovery_id, state }.into())
}

/// Locks the access of a person and then the recovery.
pub(crate) async fn hold(tx: &mut Tx<'_>, person: RowId, key: RowId) -> Result<(), Fault> {
    let access = tx.lock::<LockAccessAlone>(&[person]).await?;
    if access.is_empty() {
        return Err(NOT_POSSIBLE);
    }
    tx.lock::<LockRecovery>(&[key]).await?;
    Ok(())
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// The number of the sign-in of a recovery, also after the sign-in itself is over.
    pub(crate) async fn recovery_number(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<Option<kit_contract::PersonalText>, Fault> {
        let id = row(session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<FindSession>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        let Some((_, _, _, _, Some(sealed), ..)) = found else {
            return Ok(None);
        };
        let text = self.secrets.open(session.to_bytes(), &sealed);
        let text = text.and_then(|bytes| String::from_utf8(bytes).ok());
        let text = text.ok_or_else(Fault::damaged)?;
        Ok(Some(kit_contract::PersonalText::new(text)))
    }
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// What a proof on a sign-in means for its recovery: a face check names the person, every
    /// proof may take it on.
    pub(crate) async fn proof_for_recovery(
        &self,
        ctx: &mut Context,
        (session, face): (SessionId, bool),
        deadline: Instant,
    ) -> Result<(), Fault> {
        let found = crate::recovery::of_session(ctx, session).await?;
        let Some(found) = found.filter(Recovery::open) else {
            return Ok(());
        };
        if face && found.party.is_none() {
            let number = self.recovery_number(ctx, session).await?;
            let number = number.ok_or_else(Fault::damaged)?;
            if let Some(person) = self.outside.person_of(&number).await {
                let of = (found.id, found.case);
                self.boundaries.step_boundary(Boundary::new(
                    "identity.advance",
                    "proof_for_recovery 1",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::operation("identity.AddProof"), |tx| {
                    Box::pin(async move {
                        bind(tx, of, person).await?;
                        tell(tx).await
                    })
                })
                .await?;
            }
        }
        self.advance(ctx, found.id, deadline).await
    }

    /// Takes the next step of a recovery whose person is known, if its proofs allow one. An
    /// answer that does not come keeps it where it is.
    pub(crate) async fn advance(
        &self,
        ctx: &mut Context,
        id: ApprovalId,
        deadline: Instant,
    ) -> Result<(), Fault> {
        let mut found = self.recovery(ctx, id).await?;
        let waits = matches!(found.state, State::Proving | State::Waiting);
        let Some(person) = found.party.filter(|_| waits && found.open()) else {
            return Ok(());
        };
        // While a stop or the level forbids a recovery, it stands still.
        match self
            .may_give(ctx, (Some(person), None), Gives::NewMeans)
            .await
        {
            Ok(()) => {}
            Err(Fault::General(GeneralError::ReducedService | GeneralError::StoppedForSafety)) => {
                return Ok(());
            }
            Err(fault) => return Err(fault),
        }
        // Asked at the start and before `ready` (identity.md §4.9).
        let judged = self.recovery_judged(ctx, &found, person).await?;
        match judged.verdict {
            Verdict::Allow => {}
            // The one proof beyond the set that can be had is the review.
            Verdict::Challenge | Verdict::Hold => {
                self.hold_recovery(ctx, &found, person).await?;
                found.needs_review = true;
            }
            Verdict::Refuse => {
                self.refuse(ctx, &found, "risk").await?;
                return Err(IdentityError::RefusedByCheck.into());
            }
        }
        let sets = self.sets(ctx, id).await?;
        if let Some(set) = sets.iter().find(|set| set.missing.is_empty()) {
            if set.kinds.contains(&IdentityProofKind::Number) {
                self.sim_of(ctx, &found).await?;
            }
            let next = if found.needs_review {
                "review"
            } else {
                "ready"
            };
            return self.moved(ctx, &found, (next, None)).await;
        }
        let only_wait = [IdentityProofKind::Wait];
        if found.state == State::Proving && sets.iter().any(|set| set.missing == only_wait) {
            self.begin_wait(ctx, &found, person, deadline).await?;
        }
        Ok(())
    }

    /// `recovery` (§4.9).
    pub(crate) async fn recovery_judged(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        person: PartyId,
    ) -> Result<Judged, Fault> {
        let about = About {
            subject: asked_as(found)?.to_string(),
            device: None,
            channel: crate::IdentityChannel::App,
            methods: Vec::new(),
        };
        let moment = RiskMoment::Recovery;
        self.ask_risk(ctx, moment, person, about).await
    }

    async fn hold_recovery(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        person: PartyId,
    ) -> Result<(), Fault> {
        let (key, person) = (found.row(), row(person.to_bytes()));
        self.boundaries.step_boundary(Boundary::new(
            "identity.advance",
            "hold_recovery 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.StartRecovery"), |tx| {
            Box::pin(async move {
                hold(tx, person, key).await?;
                tx.run::<HoldRecovery>((key,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// `number` counts only while the SIM has not changed (`IDN-023`).
    pub(crate) async fn sim_of(&self, ctx: &mut Context, found: &Recovery) -> Result<(), Fault> {
        let session = found.session.ok_or_else(Fault::damaged)?;
        let number = self.recovery_number(ctx, session).await?;
        // The number of an ended sign-in is gone, and what cannot be checked does not count.
        let of = (found.party, session);
        self.sim_noted(ctx, &number.ok_or(NOT_POSSIBLE)?, of).await
    }

    pub(crate) async fn refuse(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        why: &'static str,
    ) -> Result<(), Fault> {
        self.moved(ctx, found, ("refused", Some(why))).await
    }

    async fn moved(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        (state, why): (&'static str, Option<&'static str>),
    ) -> Result<(), Fault> {
        let key = found.row();
        let person = found.party.map(|party| row(party.to_bytes()));
        let person = person.ok_or_else(Fault::damaged)?;
        self.boundaries.step_boundary(Boundary::new(
            "identity.advance",
            "moved 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.StartRecovery"), |tx| {
            Box::pin(async move {
                hold(tx, person, key).await?;
                tx.run::<MoveRecovery>((key, state, why)).await?;
                tell(tx).await
            })
        })
        .await
    }

    /// Starts the waiting time: that of the settings, or the longer one of the PIN service.
    /// Without a readable setting nothing starts, and so nothing completes.
    async fn begin_wait(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        person: PartyId,
        deadline: Instant,
    ) -> Result<(), Fault> {
        let wait = self.settings.recovery_wait().ok_or_else(unanswered)?;
        let pin_until = self.pin_opens(found.id, person, deadline).await?;
        let (id, case, key) = (found.id, found.case, found.row());
        let party = row(person.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.advance",
            "begin_wait 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.StartRecovery"), |tx| {
            Box::pin(async move {
                hold(tx, party, key).await?;
                let started = tx
                    .optional::<StartWaiting>((key, wait, At(pin_until)))
                    .await?;
                let Some((At(until),)) = started else {
                    return Ok::<_, Fault>(());
                };
                let event = IdentityRecoveryWaiting {
                    approval_id: id,
                    party_id: person,
                    case,
                    wait_until: until,
                };
                let event = IdentityEvent::RecoveryWaiting(event);
                kit_events::write(tx, id.to_string(), &event).await?;
                crate::recovery_jobs::wait_later(tx, id, (wait, until)).await?;
                tell(tx).await
            })
        })
        .await
    }

    async fn pin_opens(
        &self,
        id: ApprovalId,
        person: PartyId,
        deadline: Instant,
    ) -> Result<Instant, Fault> {
        let of = Keyed(id.to_bytes());
        let call = self.to_pin("identity.StartRecovery", "pin-open", of, deadline)?;
        let admitted = Admitted::<pin::op::OpenRecovery>::check(&call)?;
        let request = OpenRecoveryRequest {
            approval_id: id,
            party_id: person,
        };
        let answer = self.pin.open_recovery(&mut (), &admitted, request).await;
        Ok(answer.map_err(|_| unanswered())?.wait_until)
    }

    /// Tells the PIN service that the proofs of a stopped recovery set nothing. The recovery is
    /// stopped here already and nothing asks the service for it again, so no answer is needed.
    pub(crate) async fn pin_stops(&self, id: ApprovalId, deadline: Instant) {
        let of = Keyed(id.to_bytes());
        let call = self.to_pin("identity.StopRecovery", "pin-stop", of, deadline);
        let Ok(call) = call else { return };
        let Ok(admitted) = Admitted::<pin::op::StopRecovery>::check(&call) else {
            return;
        };
        let request = pin::StopRecoveryRequest { approval_id: id };
        let told = self.pin.stop_recovery(&mut (), &admitted, request).await;
        if told.is_err() {
            eprintln!("the PIN service did not confirm the end of a recovery");
        }
    }
}

/// What the key of a call repeats with: the recovery or the person.
#[derive(Clone, Copy)]
pub(crate) struct Keyed(pub(crate) [u8; 16]);

impl<P, O> SignIn<P, O> {
    /// A call of this module to the PIN service, with a key that repeats with the recovery.
    pub(crate) fn to_pin(
        &self,
        purpose: &'static str,
        label: &str,
        Keyed(of): Keyed,
        deadline: Instant,
    ) -> Result<Call, Fault> {
        let caller = Principal::module(self.trust.cell, Module::Identity, purpose)
            .ok_or_else(Fault::damaged)?;
        let key = uuid(&self.secrets.hash(label, &[&of])).ok_or_else(Fault::damaged)?;
        let now = At(self.clock.now());
        let deadline = deadline.max(now.later(Duration::from_secs(1)).0);
        Ok(Call::new(caller, deadline).with_key(key))
    }
}

/// The ID under which `risk` sees a recovery: its sign-in, or for a start by staff its own.
fn asked_as(found: &Recovery) -> Result<SessionId, Fault> {
    match found.session {
        Some(session) => Ok(session),
        None => SessionId::from_bytes(found.id.to_bytes()).map_err(|_| Fault::damaged()),
    }
}

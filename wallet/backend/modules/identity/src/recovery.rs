// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A recovery of access (identity.md §3.7): its start, its end by an objection and its state. A
//! start tells nothing about any person: who it is stands only after a good proof.

use kit_contract::{Admitted, Base64, Code, Halt};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, Instant, PartyId, SessionId};
use pin::PinApi;

use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::RecoverySets;
use crate::queries::{AddRecovery, FindRecovery, LockAccessAlone, LockRecovery, MoveRecovery};
use crate::queries::{OpenRecoveryOf, RecoveryGiven, RecoveryOfSession, RecoveryRow};
use crate::sign_in::is_number;
use crate::tell::tell;
use crate::{GetRecoveryRequest, GetRecoveryResponse, IdentityError, IdentityProofKind};
use crate::{IdentityProofResult, IdentityProofSet, IdentityProofState, IdentityRecovery};
use crate::{IdentityRecoveryCase as Case, IdentityRecoveryState as State, StartRecoveryRequest};
use crate::{StartRecoveryResponse, StopRecoveryRequest, StopRecoveryResponse, codes, op};

pub(crate) const UNKNOWN: Fault = Fault::General(GeneralError::NotFound);
pub(crate) const NOT_POSSIBLE: Fault = Fault::Refused(IdentityError::RecoveryNotPossible);

/// A recovery as it is stored.
pub(crate) struct Recovery {
    pub(crate) id: ApprovalId,
    pub(crate) case: Case,
    pub(crate) state: State,
    pub(crate) end_reason: Option<String>,
    pub(crate) party: Option<PartyId>,
    pub(crate) session: Option<SessionId>,
    pub(crate) needs_review: bool,
    pub(crate) expires_at: Instant,
    pub(crate) wait_until: Option<Instant>,
    pub(crate) completing: bool,
    pub(crate) started_by: Option<RowId>,
    pub(crate) expired: bool,
}

impl Recovery {
    /// Whether it still runs; one that is completing does not expire.
    pub(crate) fn open(&self) -> bool {
        let waits = matches!(
            self.state,
            State::Proving | State::Waiting | State::Review | State::Ready
        );
        waits && (self.completing || !self.expired)
    }

    pub(crate) fn row(&self) -> RowId {
        row(self.id.to_bytes())
    }
}

fn party(id: RowId) -> Result<PartyId, Fault> {
    PartyId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())
}

/// Reads one recovery inside a transaction.
pub(crate) async fn read(tx: &mut Tx<'_>, id: ApprovalId) -> Result<Option<Recovery>, Fault> {
    let found = tx.optional::<FindRecovery>((row(id.to_bytes()),)).await?;
    found.map(|found| stored(id, found)).transpose()
}

fn stored(id: ApprovalId, found: RecoveryRow) -> Result<Recovery, Fault> {
    let (
        case,
        state,
        end_reason,
        person,
        session,
        needs_review,
        At(expires_at),
        waits,
        completing,
        started_by,
        expired,
        _,
        _,
    ) = found;
    let session = session
        .map(|id| SessionId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged()))
        .transpose()?;
    Ok(Recovery {
        id,
        case: Case::of(&case).ok_or_else(Fault::damaged)?,
        state: State::of(&state).ok_or_else(Fault::damaged)?,
        end_reason,
        party: person.map(party).transpose()?,
        session,
        needs_review,
        expires_at,
        wait_until: waits.map(|At(at)| at),
        completing,
        started_by,
        expired,
    })
}

/// The recovery of a sign-in, if one was started with it.
pub(crate) async fn of_session(
    ctx: &mut Context,
    session: SessionId,
) -> Result<Option<Recovery>, Fault> {
    let session = row(session.to_bytes());
    ctx.read_boxed(|rx| {
        Box::pin(async move {
            let Some((id,)) = rx.optional::<RecoveryOfSession>((session,)).await? else {
                return Ok::<_, Fault>(None);
            };
            let key = id;
            let id = ApprovalId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?;
            let found = rx.optional::<FindRecovery>((key,)).await?;
            found.map(|found| stored(id, found)).transpose()
        })
    })
    .await
}

/// What a set of the database holds and misses.
pub(crate) struct Set {
    pub(crate) kinds: Vec<IdentityProofKind>,
    pub(crate) missing: Vec<IdentityProofKind>,
}

fn kinds(codes: &[String]) -> Result<Vec<IdentityProofKind>, Fault> {
    let known = |code: &String| IdentityProofKind::of(code).ok_or_else(Fault::damaged);
    codes.iter().map(known).collect()
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    pub(crate) async fn recovery(
        &self,
        ctx: &mut Context,
        id: ApprovalId,
    ) -> Result<Recovery, Fault> {
        let key = row(id.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<FindRecovery>((key,)).await?;
                    found.map(|found| stored(id, found)).transpose()
                })
            })
            .await?;
        found.ok_or(UNKNOWN)
    }

    /// The open recovery of a person.
    pub(crate) async fn open_of(
        &self,
        ctx: &mut Context,
        person: PartyId,
    ) -> Result<Option<ApprovalId>, Fault> {
        let person = row(person.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<OpenRecoveryOf>((person,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let id = found.map(|(id, _)| ApprovalId::from_bytes(*id.as_bytes()));
        id.transpose().map_err(|_| Fault::damaged())
    }

    /// The sets that this program offers; those of an agent only where the setting allows it.
    pub(crate) async fn sets(&self, ctx: &mut Context, id: ApprovalId) -> Result<Vec<Set>, Fault> {
        let key = row(id.to_bytes());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<RecoverySets>((key,)).await.map_err(Fault::from) })
            })
            .await?;
        let mut sets = Vec::new();
        for (_, all, missing) in rows {
            let set = Set {
                kinds: kinds(&all)?,
                missing: kinds(&missing)?,
            };
            if self.settings.agents_confirm || !set.kinds.contains(&IdentityProofKind::Agent) {
                sets.push(set);
            }
        }
        Ok(sets)
    }

    /// The recovery as it is told: its state, proofs and the ways that are left.
    pub(crate) async fn shown_recovery(
        &self,
        ctx: &mut Context,
        id: ApprovalId,
    ) -> Result<IdentityRecovery, Fault> {
        let found = self.recovery(ctx, id).await?;
        let key = found.row();
        let given = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<RecoveryGiven>((key,)).await.map_err(Fault::from) })
            })
            .await?;
        let proofs = given.into_iter().filter_map(|(kind, At(at))| {
            Some(IdentityProofResult {
                kind: IdentityProofKind::of(&kind)?,
                state: IdentityProofState::Given,
                given_at: Some(at),
            })
        });
        let proofs = proofs.collect();
        let sets = self.ways(ctx, &found).await?;
        let content = self.recovery_content(ctx, &found).await?;
        let expired = !found.open() && found.expired && found.end_reason.is_none();
        let (state, reason) = match found.state {
            State::Completed => (State::Completed, None),
            _ if expired => (State::Expired, Some("expired".to_owned())),
            state => (state, found.end_reason),
        };
        Ok(IdentityRecovery {
            approval_id: id,
            case: found.case,
            state,
            end_reason: reason.and_then(|reason| Code::parse(&reason).ok()),
            content,
            proofs,
            sets,
            wait_until: found.wait_until,
            expires_at: found.expires_at,
            started_by_staff: found.started_by.is_some(),
        })
    }

    async fn ways(
        &self,
        ctx: &mut Context,
        found: &Recovery,
    ) -> Result<Vec<IdentityProofSet>, Fault> {
        if !found.open() || !matches!(found.state, State::Proving | State::Waiting) {
            return Ok(Vec::new());
        }
        let sets = self.sets(ctx, found.id).await?;
        if sets.iter().any(|set| set.missing.is_empty()) {
            return Ok(Vec::new());
        }
        let wait = self.settings.recovery_wait().unwrap_or(0);
        let from_now = i64::from(wait).saturating_mul(1000);
        let from_now = self.clock.now().unix_millis().saturating_add(from_now);
        let possible = found
            .wait_until
            .or_else(|| Instant::from_unix_millis(from_now).ok());
        let way = |set: Set| IdentityProofSet {
            possible_at: possible.filter(|_| set.missing.contains(&IdentityProofKind::Wait)),
            missing: set.missing,
        };
        Ok(sets.into_iter().map(way).collect())
    }

    /// `identity.GetRecovery`. Without a sign-in only the recovery whose ID the caller has; staff
    /// also the open one of a person. No answer holds a code, a token or a PIN.
    ///
    /// # Errors
    /// `WLT-0004` for a recovery that there is not.
    pub async fn get_recovery(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRecovery>,
        request: GetRecoveryRequest,
    ) -> Result<GetRecoveryResponse, Halt<IdentityError>> {
        let staff = admitted.principal().staff_id().is_some();
        let done = async {
            let id = match (request.approval_id, request.party_id) {
                (Some(id), None) => id,
                (None, Some(party)) if staff => self.open_of(ctx, party).await?.ok_or(UNKNOWN)?,
                _ => return Err(Fault::invalid("approval_id")),
            };
            let recovery = self.shown_recovery(ctx, id).await?;
            Ok::<_, Fault>(GetRecoveryResponse { recovery })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    /// `identity.StopRecovery`: by the person, who holds the ID, or by staff. A recovery that has
    /// begun to wait blocks the access with it (`IDN-101`), which the database does. A repeat
    /// changes nothing.
    ///
    /// # Errors
    /// `WLT-0004` for a recovery that there is not, `WLT-1421` for one that has ended otherwise.
    pub async fn stop_recovery(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StopRecovery>,
        request: StopRecoveryRequest,
    ) -> Result<StopRecoveryResponse, Halt<IdentityError>>
    where
        P: PinApi<Store = kit_contract::NoStore>,
    {
        let by = match admitted.principal().staff_id() {
            Some(_) => "staff",
            None => "person",
        };
        let id = request.approval_id;
        let done = async {
            self.stop(ctx, id, by).await?;
            self.pin_stops(id, admitted.deadline()).await;
            let recovery = self.shown_recovery(ctx, id).await?;
            Ok::<_, Fault>(StopRecoveryResponse { recovery })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    /// Ends an open recovery under the lock of the access, so that it and a completion never
    /// both happen.
    async fn stop(&self, ctx: &mut Context, id: ApprovalId, by: &'static str) -> Result<(), Fault> {
        let found = self.recovery(ctx, id).await?;
        let person = found.party.map(|party| row(party.to_bytes()));
        let key = found.row();
        ctx.transaction_boxed(Cause::operation("identity.StopRecovery"), |tx| {
            Box::pin(async move {
                if let Some(person) = person {
                    tx.lock::<LockAccessAlone>(&[person]).await?;
                }
                let state = tx.lock::<LockRecovery>(&[key]).await?;
                match state.first().map(|(state,)| state.as_str()) {
                    Some("stopped") => return Ok(()),
                    Some("proving" | "waiting" | "review" | "ready") => {}
                    _ => return Err(NOT_POSSIBLE),
                }
                tx.run::<MoveRecovery>((key, "stopped", Some(by))).await?;
                tell(tx).await
            })
        })
        .await
    }

    /// `identity.StartRecovery`. Without a sign-in it belongs to the sign-in that was begun with
    /// it and names no person, so that every number gets the same answer. A start by staff names
    /// the person and counts as no proof.
    ///
    /// # Errors
    /// `WLT-1350` for a sign-in that does not run, `WLT-1420` while one is open, `WLT-1421`
    /// where no way is possible.
    pub async fn start_recovery(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartRecovery>,
        request: StartRecoveryRequest,
    ) -> Result<StartRecoveryResponse, Halt<IdentityError>>
    where
        P: PinApi<Store = kit_contract::NoStore>,
    {
        let staff = admitted.principal().staff_id();
        let done = async {
            let id = match staff {
                Some(staff) => {
                    let id = self
                        .start_by_staff(ctx, row(staff.to_bytes()), &request)
                        .await?;
                    self.advance(ctx, id, admitted.deadline()).await?;
                    id
                }
                None => self.start_by_person(ctx, &request).await?,
            };
            let recovery = self.shown_recovery(ctx, id).await?;
            Ok::<_, Fault>(StartRecoveryResponse { recovery })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn start_by_person(
        &self,
        ctx: &mut Context,
        request: &StartRecoveryRequest,
    ) -> Result<ApprovalId, Fault> {
        if request.party_id.is_some() {
            return Err(Fault::invalid("party_id"));
        }
        let session = request.session_id.ok_or(Fault::invalid("session_id"))?;
        let found = self.find(ctx, session).await?;
        if let Some(open) = of_session(ctx, session).await? {
            return if open.case == request.case && open.open() {
                Ok(open.id)
            } else {
                Err(IdentityError::RecoveryOpen {
                    recovery_id: open.id,
                    state: Code::parse(open.state.code()).map_err(|_| Fault::damaged())?,
                }
                .into())
            };
        }
        // A forgotten PIN needs the registered phone: the other way goes over the operator's
        // line, which is not built. A lost phone is recovered on the new one.
        let fits = match request.case {
            Case::ForgottenPin => found.path == "known_device",
            Case::LostPhone | Case::LostPhoneAndNumber => found.path == "new_device",
            Case::BlockedAccess => matches!(found.path.as_str(), "known_device" | "new_device"),
        };
        if !fits {
            return Err(NOT_POSSIBLE);
        }
        let id = ApprovalId::new(&*self.clock, &*self.random);
        let number = self.new_number(id, request)?;
        let session = Some(row(session.to_bytes()));
        self.add(ctx, id, request.case, (session, number, None))
            .await?;
        Ok(id)
    }

    /// The new number, sealed for this recovery; only where the old one is lost too.
    fn new_number(
        &self,
        id: ApprovalId,
        request: &StartRecoveryRequest,
    ) -> Result<Option<Vec<u8>>, Fault> {
        let wanted = request.case == Case::LostPhoneAndNumber;
        match &request.new_phone {
            None if !wanted => Ok(None),
            Some(phone) if wanted && is_number(phone) => {
                let sealed = self
                    .secrets
                    .seal(id.to_bytes(), codes::digits(phone).as_bytes());
                Ok(Some(sealed.ok_or_else(Fault::damaged)?))
            }
            _ => Err(Fault::invalid("new_phone")),
        }
    }

    async fn add(
        &self,
        ctx: &mut Context,
        id: ApprovalId,
        case: Case,
        (session, number, staff): (Option<RowId>, Option<Vec<u8>>, Option<RowId>),
    ) -> Result<(), Fault> {
        let key = row(id.to_bytes());
        let lifetime = i32::try_from(self.settings.recovery_seconds).map_err(|_| NOT_POSSIBLE)?;
        ctx.transaction_boxed(Cause::operation("identity.StartRecovery"), |tx| {
            let number = number.clone();
            Box::pin(async move {
                let values = (
                    key,
                    case.code(),
                    session,
                    number.as_deref(),
                    staff,
                    lifetime,
                );
                tx.optional::<AddRecovery>(values)
                    .await?
                    .ok_or_else(Fault::damaged)?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Staff may only start what ends on a phone that is registered already: the word of staff
    /// is no proof, and a new phone has to start by itself.
    async fn start_by_staff(
        &self,
        ctx: &mut Context,
        staff: RowId,
        request: &StartRecoveryRequest,
    ) -> Result<ApprovalId, Fault> {
        if request.session_id.is_some() || request.new_phone.is_some() {
            return Err(Fault::invalid("session_id"));
        }
        let person = request.party_id.ok_or(Fault::invalid("party_id"))?;
        if !matches!(request.case, Case::ForgottenPin | Case::BlockedAccess) {
            return Err(NOT_POSSIBLE);
        }
        let id = ApprovalId::new(&*self.clock, &*self.random);
        let (key, case) = (row(id.to_bytes()), request.case);
        let lifetime = i32::try_from(self.settings.recovery_seconds).map_err(|_| NOT_POSSIBLE)?;
        ctx.transaction_boxed(Cause::operation("identity.StartRecovery"), |tx| {
            Box::pin(async move {
                let values = (key, case.code(), None, None, Some(staff), lifetime);
                tx.optional::<AddRecovery>(values)
                    .await?
                    .ok_or_else(Fault::damaged)?;
                crate::advance::bind(tx, (id, case), person).await?;
                tell(tx).await
            })
        })
        .await?;
        Ok(id)
    }

    /// The content that names the keys of the waiting phone. Where none waits there is nothing
    /// to sign: the field then names the recovery, which no signature check accepts.
    async fn recovery_content(&self, ctx: &mut Context, found: &Recovery) -> Result<Base64, Fault> {
        let waiting = match found.session.filter(|_| found.open()) {
            Some(session) => self.pending_of(ctx, session).await?,
            None => None,
        };
        let text = match waiting {
            Some(pending) => pending.content_for(&found.id, found.expires_at)?,
            None => found.id.to_string(),
        };
        crate::secrets::to_base64(text.as_bytes()).ok_or_else(Fault::damaged)
    }
}

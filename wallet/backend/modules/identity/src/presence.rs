// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The presence of a person (`IDN-106`): the code that the person shows, and the confirmation of
//! staff or a registered agent. A confirmation names no person; it counts for the recovery that
//! already has one.

use kit_contract::{Admitted, Code, Evidence, Halt, PersonalText, Principal, Token};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, OutletId, PartyId, SessionId};
use pin::PinApi;

use crate::advance::{bind, hold};
use crate::decide::two;
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddConfirmation, AddPersonCode, AddSignal, ConfirmationOf};
use crate::queries::{ConfirmationsToday, ConfirmedBefore, FindSession, LockConfirmer};
use crate::queries::{CountedPhones, PersonCodeOf, UsePersonCode};
use crate::recovery::{Recovery, UNKNOWN, of_session};
use crate::secrets::{hex, new_code};
use crate::session::{Asking, Need};
use crate::sign_in::is_number;
use crate::tell::tell;
use crate::{ConfirmPersonRequest, ConfirmPersonResponse, IdentityError, IdentityPerson};
use crate::{IdentityPersonCode, IdentityProofKind, IdentityRecoveryState as State, op};

pub(crate) const WRONG_CODE: Fault = Fault::Refused(IdentityError::PersonCodeInvalid);
const NOT_ALLOWED: Fault = Fault::General(GeneralError::NotAllowed);
pub(crate) const LABEL: &str = "person-code";

/// Who confirms.
enum By {
    Staff(RowId, RowId, Vec<u8>),
    Agent {
        party: PartyId,
        outlet: RowId,
        evidence: Vec<u8>,
    },
}

impl By {
    fn confirmer(&self) -> RowId {
        match self {
            Self::Staff(first, ..) => *first,
            Self::Agent { party, .. } => row(party.to_bytes()),
        }
    }

    const fn kind(&self) -> IdentityProofKind {
        match self {
            Self::Staff(..) => IdentityProofKind::Branch,
            Self::Agent { .. } => IdentityProofKind::Agent,
        }
    }
}

/// The recovery of the person who stands there.
struct Presented {
    found: Recovery,
    person: Option<PartyId>,
    by_code: bool,
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// The code for the sign-in of an open recovery: once for the eye of a scanner, once to
    /// type. A new one replaces the one before.
    pub(crate) async fn person_code(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<IdentityPersonCode, Fault> {
        self.find(ctx, session).await?;
        let found = of_session(ctx, session).await?.filter(Recovery::open);
        let found = found.ok_or(Fault::Refused(IdentityError::ProofInvalid))?;
        let mut random = [0_u8; 16];
        self.random.fill(&mut random);
        let scan = hex(&random);
        let first = new_code(&*self.random);
        let digits = first + &new_code(&*self.random);
        let digits = digits.get(..10).ok_or_else(Fault::damaged)?.to_owned();
        let hashed = |code: &str| self.secrets.hash(LABEL, &[code.as_bytes()]);
        let (scanned, typed) = (hashed(&scan), hashed(&digits));
        let key = found.row();
        let seconds = i32::try_from(self.settings.confirmation_seconds).unwrap_or(i32::MAX);
        self.boundaries.step_boundary(Boundary::new(
            "identity.presence",
            "person_code 1",
            Moment::BeforeChange,
        ));
        let until = ctx
            .transaction_boxed(Cause::operation("identity.AddProof"), |tx| {
                Box::pin(async move {
                    let values = (key, &scanned[..], &typed[..], seconds);
                    let stored = tx.optional::<AddPersonCode>(values).await?;
                    Ok::<_, Fault>(stored.ok_or_else(Fault::damaged)?.0.0)
                })
            })
            .await?;
        let token = |text: &str| Token::parse(text).map_err(|_| Fault::damaged());
        Ok(IdentityPersonCode {
            scan: token(&scan)?,
            digits: token(&digits)?,
            expires_at: until,
        })
    }

    /// `identity.ConfirmPerson`. It counts once and for a short time; a repeat by the same
    /// person gets the same answer.
    ///
    /// # Errors
    /// `WLT-1424` for a wrong, late or used code, `WLT-1423` where the confirmer may not
    /// confirm this person, `WLT-1419` while no face check has named the person.
    pub async fn confirm_person(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ConfirmPerson>,
        request: ConfirmPersonRequest,
    ) -> Result<ConfirmPersonResponse, Halt<IdentityError>> {
        let done = async {
            let by = self.confirmer_of(ctx, admitted.principal()).await?;
            let presented = self.standing_there(ctx, &request.person).await?;
            let id = presented.found.id;
            let (kind, expires_at) = self
                .noted(ctx, &presented, &by, &request.document_kind)
                .await?;
            // The confirmation stands. A step that fails now is taken at the completion.
            if let Err(fault) = self.advance(ctx, id, admitted.deadline()).await {
                drop(fault);
                eprintln!("a confirmed recovery could not go on");
            }
            Ok::<_, Fault>(ConfirmPersonResponse {
                approval_id: id,
                proof: kind,
                expires_at,
            })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn confirmer_of(&self, ctx: &mut Context, who: &Principal) -> Result<By, Fault> {
        if who.staff_id().is_some() {
            let (first, second) = two(who.evidence().signed())?;
            let proof = crate::decide::proof_of_two(who)?;
            return Ok(By::Staff(first, second, proof));
        }
        if !self.settings.agents_confirm {
            return Err(NOT_ALLOWED);
        }
        let asking = Asking::of(who)?;
        self.standing(ctx, &asking, (Need::Use, "identity.ConfirmPerson"))
            .await?;
        let outlet = who.acting_for().ok_or(NOT_ALLOWED)?.whom().to_string();
        let outlet = OutletId::parse(&outlet).map_err(|_| NOT_ALLOWED)?;
        let Evidence::Approval(_, approved) = who.evidence() else {
            return Err(Fault::General(GeneralError::ApprovalRequired));
        };
        let evidence = self.outside.approval_evidence(approved.id()).await;
        Ok(By::Agent {
            party: asking.party,
            outlet: row(outlet.to_bytes()),
            evidence: evidence.ok_or(Fault::Refused(IdentityError::ProofInvalid))?,
        })
    }

    async fn standing_there(
        &self,
        ctx: &mut Context,
        person: &IdentityPerson,
    ) -> Result<Presented, Fault> {
        match person {
            IdentityPerson::Code(code) => self.shown_code(ctx, code.as_str()).await,
            IdentityPerson::Phone(number) => self.own_number(ctx, number).await,
        }
    }

    async fn shown_code(&self, ctx: &mut Context, code: &str) -> Result<Presented, Fault> {
        let hash = self.secrets.hash(LABEL, &[code.as_bytes()]);
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<PersonCodeOf>((&hash[..], &hash[..])).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (id, _) = found.ok_or(WRONG_CODE)?;
        let id = ApprovalId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?;
        let found = self.recovery(ctx, id).await?;
        let person = match found.party {
            Some(person) => Some(person),
            None => self.owner_of_phone(ctx, &found).await?,
        };
        Ok(Presented {
            found,
            person,
            by_code: true,
        })
    }

    /// The owner of the registered phone on which the recovery was begun. The completion needs
    /// the key of that phone, so naming its owner gives nothing away.
    pub(crate) async fn owner_of_phone(
        &self,
        ctx: &mut Context,
        found: &Recovery,
    ) -> Result<Option<PartyId>, Fault> {
        let Some(session) = found.session else {
            return Ok(None);
        };
        let id = row(session.to_bytes());
        let stored = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<FindSession>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        match stored {
            Some((_, Some(party), _, path, ..)) if path == "known_device" => {
                let party = PartyId::from_bytes(*party.as_bytes());
                Ok(Some(party.map_err(|_| Fault::damaged())?))
            }
            _ => Ok(None),
        }
    }

    /// The number of a person without the app (`IDN-106`): a person with a registered phone
    /// shows the code. Only for a recovery that has its person and brings no new phone.
    async fn own_number(
        &self,
        ctx: &mut Context,
        number: &PersonalText,
    ) -> Result<Presented, Fault> {
        if !is_number(number) {
            return Err(Fault::invalid("person"));
        }
        let person = self.outside.person_of(number).await.ok_or(UNKNOWN)?;
        let id = self.open_of(ctx, person).await?.ok_or(UNKNOWN)?;
        if self.has_app(ctx, person).await? {
            return Err(WRONG_CODE);
        }
        let found = self.recovery(ctx, id).await?;
        if let Some(session) = found.session
            && self.pending_of(ctx, session).await?.is_some()
        {
            return Err(WRONG_CODE);
        }
        Ok(Presented {
            found,
            person: Some(person),
            by_code: false,
        })
    }

    async fn has_app(&self, ctx: &mut Context, person: PartyId) -> Result<bool, Fault> {
        let person = row(person.to_bytes());
        let phones = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let phones = rx.all::<CountedPhones>((person,)).await;
                    phones.map_err(Fault::from)
                })
            })
            .await?;
        Ok(!phones.is_empty())
    }

    async fn noted(
        &self,
        ctx: &mut Context,
        presented: &Presented,
        by: &By,
        document: &Code,
    ) -> Result<(IdentityProofKind, Instant), Fault> {
        let forbidden = self.settings.factors_forbidden;
        if !crate::factors::kind_permitted(forbidden, by.kind()) {
            return Err(NOT_ALLOWED);
        }
        let found = &presented.found;
        let (key, confirmer) = (found.row(), by.confirmer());
        let earlier = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<ConfirmationOf>((key, confirmer)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        if let Some((kind, At(until))) = earlier {
            let kind = IdentityProofKind::of(&kind).ok_or_else(Fault::damaged)?;
            return Ok((kind, until));
        }
        // A recovery that no face check has named belongs to nobody who could be confirmed.
        let Some(person) = presented.person else {
            let face = Code::parse(IdentityProofKind::Face.code());
            let kinds = vec![face.map_err(|_| Fault::damaged())?];
            return Err(IdentityError::MoreProofNeeded { kinds }.into());
        };
        if !found.open() || found.state == State::Completed {
            return Err(WRONG_CODE);
        }
        if matches!(by, By::Agent { party, .. } if *party == person) {
            return Err(IdentityError::SamePerson.into());
        }
        let until = self
            .store_confirmation(ctx, presented, (by, person), document)
            .await?;
        Ok((by.kind(), until))
    }

    async fn store_confirmation(
        &self,
        ctx: &mut Context,
        presented: &Presented,
        (by, person): (&By, PartyId),
        document: &Code,
    ) -> Result<Instant, Fault> {
        let found = &presented.found;
        let (key, of) = (found.row(), (found.id, found.case));
        let (unbound, by_code) = (found.party.is_none(), presented.by_code);
        let session = found.session.map(|session| row(session.to_bytes()));
        let seconds = i32::try_from(self.settings.confirmation_seconds).unwrap_or(i32::MAX);
        let limit = i64::from(self.settings.agent_confirmations_a_day);
        self.boundaries.step_boundary(Boundary::new(
            "identity.presence",
            "store_confirmation 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.ConfirmPerson"), |tx| {
            Box::pin(async move {
                let party = row(person.to_bytes());
                if unbound {
                    bind(tx, of, person).await?;
                } else {
                    hold(tx, party, key).await?;
                }
                if let By::Agent { outlet, .. } = by {
                    may_confirm(tx, (by.confirmer(), *outlet, party), (key, limit)).await?;
                }
                if by_code && tx.optional::<UsePersonCode>((key,)).await?.is_none() {
                    return Err(WRONG_CODE);
                }
                let (second, outlet, evidence) = match by {
                    By::Staff(_, second, proof) => (Some(*second), None, Some(&proof[..])),
                    By::Agent {
                        outlet, evidence, ..
                    } => (None, Some(*outlet), Some(&evidence[..])),
                };
                let kind = by.kind().code();
                let confirmer = by.confirmer();
                let values = (
                    key,
                    kind,
                    confirmer,
                    second,
                    outlet,
                    document.as_str(),
                    evidence,
                    seconds,
                );
                let stored = tx.optional::<AddConfirmation>(values).await?;
                let (At(until),) = stored.ok_or_else(Fault::damaged)?;
                let signal = ("person_confirmed", party, session, None, None);
                tx.run::<AddSignal>(signal).await?;
                tell(tx).await?;
                Ok(until)
            })
        })
        .await
    }
}

/// An agent: entered for this outlet, new to this person and within the number of a day.
async fn may_confirm(
    tx: &mut Tx<'_>,
    (agent, outlet, person): (RowId, RowId, RowId),
    (recovery, limit): (RowId, i64),
) -> Result<(), Fault> {
    let entry = tx.lock::<LockConfirmer>(&[agent]).await?;
    if !matches!(entry.first(), Some((state, at)) if state == "active" && *at == outlet) {
        return Err(NOT_ALLOWED);
    }
    let before = tx.optional::<ConfirmedBefore>((agent, person)).await?;
    if before.is_some_and(|(other,)| other != recovery) {
        return Err(IdentityError::SamePerson.into());
    }
    let today = tx.optional::<ConfirmationsToday>((agent,)).await?;
    if today.is_none_or(|(today,)| today >= limit) {
        let after = core::time::Duration::from_secs(3600);
        return Err(Fault::General(GeneralError::TooManyRequests { after }));
    }
    Ok(())
}

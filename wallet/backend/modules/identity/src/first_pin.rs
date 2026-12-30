// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first PIN (identity.md §4.4, `IDN-014`, `IDN-115`, `IDN-130`): a sign-in by number with
//! its phone, the code and the face check hands both sealed entries to the PIN service. This
//! module never sees a PIN. It trusts no phone: the sign-in does that afterwards, with the PIN.

use kit_contract::{Admitted, Call, Code, Halt, Halted, Module, NoStore, PersonalText, Principal};
use kit_db::{At, Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId, SessionId};
use pin::{PinApi, PinEntries, PinEnvelope, PinMaker, PinPhone, SetPinRequest as Entries};
use proofs::{Binding, Channel, Entry};

use crate::complete::{Phone, uuid};
use crate::guardian::{Agreed, ChildPhone};
use crate::kept::{WRONG, entry};
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::newphone::{Pending, binding, enrolling, handed_on};
use crate::queries::{AddAccess, DropFirstPin, FindAccess, FindFirstPin, FinishFirstPin};
use crate::queries::{HadPhone, IsExpected, LockAccessAlone, LockSession, MarkFirstPin};
use crate::secrets::{base64, same};
use crate::sets::missing_kinds;
use crate::sign_in::given;
use crate::stops::Gives;
use crate::{IdentityChannel, IdentityError, IdentityEvent, IdentityPinChanged, IdentityPinState};
use crate::{IdentityPinWay, IdentityProofKind, IdentitySealedPin, SetPinRequest};
use crate::{SetPinResponse, op};

const OPERATION: &str = "identity.SetPin";

/// A first PIN that everything but the PIN service has allowed.
struct Ready {
    session: SessionId,
    party: PartyId,
    number: PersonalText,
    pending: Pending,
    given: Vec<IdentityProofKind>,
    phone: Phone,
    /// Keyed hash of both envelopes: what a repeat has to bring.
    entries: [u8; 32],
    /// The same entries were handed over before; the PIN may be set already.
    resumes: bool,
    guardian: Option<Agreed>,
}

impl<P: PinApi<Store = NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.SetPin`: the first PIN of a person who never had one. A repeat of the same
    /// entries finishes what was begun and changes nothing else.
    ///
    /// # Errors
    /// `WLT-1376` for a missing proof, `WLT-1365` for a person who has a PIN or had a phone and
    /// for an entry that the phone did not sign over its content, `WLT-1432` without the yes of
    /// the guardian, and those of the PIN service.
    pub async fn set_pin(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetPin>,
        request: SetPinRequest,
    ) -> Result<SetPinResponse, Halt<IdentityError>> {
        let session = request.session_id;
        let done = self.first_pin(ctx, admitted.deadline(), &request).await;
        done.map_err(|fault| fault.halt(session))
    }

    async fn first_pin(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        request: &SetPinRequest,
    ) -> Result<SetPinResponse, Fault> {
        let session = request.session_id;
        let found = self.find(ctx, session).await?;
        if found.path != "new_device" {
            return Err(WRONG);
        }
        let entries = self.entries_hash(request);
        let earlier = earlier(ctx, session).await?;
        let resumes = earlier.as_ref().is_some_and(|(of, _)| same(of, &entries));
        if let Some((_, Some(At(pin_set_at)))) = earlier {
            let answer = resumes.then_some(SetPinResponse { pin_set_at });
            return answer.ok_or(WRONG);
        }
        self.may_give(ctx, (None, None), Gives::NewMeans).await?;
        let until = found.expires_at;
        let ready = self
            .prepared(ctx, request, (until, entries, resumes))
            .await?;
        self.mark_first(ctx, &ready).await?;
        let pin_set_at = self.hand_entries(ctx, deadline, request, &ready).await?;
        self.note_first(ctx, &ready, pin_set_at).await?;
        Ok(SetPinResponse { pin_set_at })
    }

    fn entries_hash(&self, request: &SetPinRequest) -> [u8; 32] {
        let first = request.entries.first.envelope.as_str().as_bytes();
        let second = request.entries.second.envelope.as_str().as_bytes();
        let session = request.session_id.to_bytes();
        self.secrets.hash("first-pin", &[&session, first, second])
    }

    /// Everything that can be checked before the PIN service changes anything.
    async fn prepared(
        &self,
        ctx: &mut Context,
        request: &SetPinRequest,
        (until, entries, resumes): (Instant, [u8; 32], bool),
    ) -> Result<Ready, Fault> {
        let session = request.session_id;
        let given: Vec<_> = given(ctx, session).await?.iter().map(|g| g.0).collect();
        // The code and the face check, also where the PIN service asks for neither.
        let missing = missing_kinds(&given, self.settings.factors_forbidden);
        if missing != [IdentityProofKind::Pin] {
            let kinds = missing.into_iter();
            let kinds = kinds.filter_map(|kind| Code::parse(kind.code()).ok());
            let kinds = kinds.collect();
            return Err(IdentityError::MoreProofNeeded { kinds }.into());
        }
        let pending = self.pending(ctx, session).await?;
        let number = self.number_of(ctx, session).await?;
        let party = self.outside.person_of(&number).await.ok_or(WRONG)?;
        self.never_had(ctx, party, resumes).await?;
        let (phone, _) = enrolling(party, &pending)?;
        self.both_entries(request, &pending, &binding(session, until)?)?;
        let child = ChildPhone {
            model: &pending.labels[1],
            public: &pending.public,
            approval: pending.approval.as_deref(),
        };
        let guardian = self.guardian_yes(ctx, (party, child), OPERATION).await?;
        Ok(Ready {
            session,
            party,
            number,
            pending,
            given,
            phone,
            entries,
            resumes,
            guardian,
        })
    }

    /// A first PIN is for a person with open access or none, who never had a phone and, unless
    /// the same entries repeat, has no PIN.
    async fn never_had(
        &self,
        ctx: &mut Context,
        party: PartyId,
        resumes: bool,
    ) -> Result<(), Fault> {
        self.may_give(ctx, (Some(party), None), Gives::NewMeans)
            .await?;
        let person = row(party.to_bytes());
        let (access, had) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let access = rx.optional::<FindAccess>((person,)).await?;
                    Ok::<_, Fault>((access, rx.optional::<HadPhone>((person,)).await?))
                })
            })
            .await?;
        if access.is_some_and(|(state, ..)| state != "open") {
            return Err(IdentityError::AccessBlocked.into());
        }
        if had != Some((false,)) {
            return Err(WRONG);
        }
        if resumes {
            return Ok(());
        }
        match self.outside.pin_state(party).await {
            None => Err(unanswered()),
            Some(IdentityPinState::NotSet) => Ok(()),
            Some(_) => Err(WRONG),
        }
    }

    /// The phone key has signed both: the first entry over `pin_new` of this sign-in, the second
    /// over `pin_again`, which names the envelope of the first.
    fn both_entries(
        &self,
        request: &SetPinRequest,
        pending: &Pending,
        of: &Binding,
    ) -> Result<(), Fault> {
        let written = |facts: Entry| {
            let content = proofs::content(&facts, of, Channel::App);
            content
                .and_then(|content| content.write())
                .map_err(|_| WRONG)
        };
        let envelope = base64(request.entries.first.envelope.as_str()).ok_or(WRONG)?;
        let entries = [
            (&request.entries.first, written(Entry::PinNew)?),
            (
                &request.entries.second,
                written(Entry::PinAgain(proofs::Hash::of(&envelope)))?,
            ),
        ];
        for (sealed, content) in entries {
            if sealed.ussd_input.is_some() || sealed.to_name.is_some() {
                return Err(WRONG);
            }
            let typed = entry(sealed)?;
            if typed.content != content {
                return Err(WRONG);
            }
            self.signed_by(&typed, &pending.public)?;
        }
        Ok(())
    }

    /// The access of the person and the mark, before the PIN service is asked.
    async fn mark_first(&self, ctx: &mut Context, ready: &Ready) -> Result<(), Fault> {
        let id = row(ready.session.to_bytes());
        let person = row(ready.party.to_bytes());
        let entries = &ready.entries[..];
        self.boundaries.step_boundary(Boundary::new(
            "identity.first_pin",
            "mark_first 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(OPERATION), |tx| {
            Box::pin(async move {
                tx.run::<AddAccess>((person,)).await?;
                let access = tx.lock::<LockAccessAlone>(&[person]).await?;
                if !matches!(access.first(), Some((state,)) if state == "open") {
                    return Err(IdentityError::AccessBlocked.into());
                }
                tx.lock::<LockSession>(&[id]).await?;
                let values = (id, person, entries);
                tx.optional::<MarkFirstPin>(values).await?.ok_or(WRONG)?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Hands both entries to the PIN service. The same entries of the same sign-in get its
    /// stored answer.
    async fn hand_entries(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        request: &SetPinRequest,
        ready: &Ready,
    ) -> Result<Instant, Fault> {
        let caller = Principal::module(self.trust.cell, Module::Identity, OPERATION)
            .ok_or_else(Fault::damaged)?;
        let key = self.secrets.hash("first-pin-call", &[&ready.entries]);
        let key = uuid(&key).ok_or_else(Fault::damaged)?;
        let call = Call::new(caller, deadline).with_key(key);
        let admitted = Admitted::<pin::op::SetPin>::check(&call)?;
        let mut set = entries_for(request, ready)?;
        set.proofs = self.proofs_for(ctx, ready).await?;
        self.boundaries.step_boundary(Boundary::new(
            "identity.first_pin",
            "hand_entries 1",
            Moment::BeforeChange,
        ));
        match self.pin.set_pin(&mut (), &admitted, set).await {
            Ok(answer) if answer.pin_way == pin::PinWay::First => Ok(answer.pin_set_at),
            Ok(_) => Err(Fault::damaged()),
            Err(halt) => Err(self.not_set(ctx, request, ready, halt.pass()).await?),
        }
    }

    /// A person who is not expected needs no proof at the PIN service, and it takes none. For
    /// one who is expected it judges the set itself (`IDN-014`, `IDN-130`).
    async fn proofs_for(
        &self,
        ctx: &mut Context,
        ready: &Ready,
    ) -> Result<Vec<pin::PinProof>, Fault> {
        let person = row(ready.party.to_bytes());
        let expected = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<IsExpected>((person,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        if expected == Some((false,)) {
            return Ok(Vec::new());
        }
        let mut proofs = handed_on(&ready.given, &ready.pending)?;
        if let Some(guardian) = &ready.guardian {
            proofs.push(guardian.proof()?);
        }
        Ok(proofs)
    }

    /// After a clear refusal nothing was set and the mark goes. A refusal of a repeat says
    /// nothing about the first request, and what nobody knows keeps the mark.
    async fn not_set(
        &self,
        ctx: &mut Context,
        request: &SetPinRequest,
        ready: &Ready,
        halted: Halted,
    ) -> Result<Fault, Fault> {
        let envelope = request.entries.first.envelope.as_str();
        let of = (ready.party, Some(ready.phone.device));
        self.pin_refused(ctx, of, envelope, &halted).await?;
        if matches!(halted, Halted::Refused(_)) && !ready.resumes {
            let id = row(ready.session.to_bytes());
            self.boundaries.step_boundary(Boundary::new(
                "identity.first_pin",
                "not_set 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(OPERATION), |tx| {
                Box::pin(async move {
                    tx.run::<DropFirstPin>((id,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(Fault::Below(halted))
    }

    /// Ends the mark and says that the PIN is set, both once.
    async fn note_first(
        &self,
        ctx: &mut Context,
        ready: &Ready,
        set_at: Instant,
    ) -> Result<(), Fault> {
        let id = row(ready.session.to_bytes());
        let party = ready.party;
        self.boundaries.step_boundary(Boundary::new(
            "identity.first_pin",
            "note_first 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(OPERATION), |tx| {
            Box::pin(async move {
                let values = (id, At(set_at));
                if tx.optional::<FinishFirstPin>(values).await?.is_none() {
                    return Ok::<_, Fault>(());
                }
                let event = IdentityEvent::PinChanged(IdentityPinChanged {
                    party_id: party,
                    pin_way: IdentityPinWay::First,
                    channel: IdentityChannel::App,
                });
                kit_events::write(tx, party.to_string(), &event).await?;
                Ok(())
            })
        })
        .await
    }
}

fn entries_for(request: &SetPinRequest, ready: &Ready) -> Result<Entries, Fault> {
    let envelope = |sealed: &IdentitySealedPin| PinEnvelope {
        envelope: sealed.envelope.clone(),
        content: sealed.content.clone(),
        shown: sealed.shown.clone(),
    };
    let thumbprint = kit_contract::Token::parse(&ready.phone.thumbprint);
    let thumbprint = thumbprint.map_err(|_| Fault::damaged())?;
    let maker = || {
        PinMaker::Phone(PinPhone {
            device_id: ready.phone.device,
            phone_key: thumbprint.clone(),
        })
    };
    Ok(Entries {
        party_id: ready.party,
        entries: PinEntries {
            first: envelope(&request.entries.first),
            second: envelope(&request.entries.second),
            present: None,
            first_maker: maker(),
            second_maker: maker(),
            present_maker: None,
        },
        approval_id: None,
        proofs: Vec::new(),
        birth_date: None,
        phone: Some(ready.number.clone()),
    })
}

/// What the sign-in has begun before.
async fn earlier(
    ctx: &mut Context,
    session: SessionId,
) -> Result<Option<(Vec<u8>, Option<At>)>, Fault> {
    let id = row(session.to_bytes());
    ctx.read_boxed(|rx| {
        Box::pin(async move {
            rx.optional::<FindFirstPin>((id,))
                .await
                .map_err(Fault::from)
        })
    })
    .await
}

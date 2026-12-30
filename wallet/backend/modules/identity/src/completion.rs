// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The completion of a recovery (`IDN-103`): the new PIN at the PIN service, then in one change
//! the phone, the end of everything that came before and the cooling-off. The step between the
//! two is marked and repeated until both have happened.

use crate::kept::{Entry, Kept, WRONG, entry};
use crate::queries::AddNoted;
use crate::stops::Gives;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Admitted, Base64, Halt, Halted};
use kit_db::{At, Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, DeviceId, Instant, PartyId, SessionId};
use pin::PinApi;
use proofs::{Shown, SignedBytes, Word};

use crate::IdentityConfirmation;
use crate::advance::Keyed;
use crate::guardian::{Agreed, ChildPhone};
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::newphone::Pending;
use crate::op;
use crate::queries::{DeviceView, LockAccessAlone, LockRecovery, MarkCompleting};
use crate::queries::{UnmarkCompleting, UsableKeys};
use crate::recovery::{NOT_POSSIBLE, Recovery};
use crate::secrets::to_base64;
use crate::{CompleteRecoveryRequest, CompleteRecoveryResponse, IdentityError};
use crate::{IdentityPinEntries, IdentityProofKind, IdentityRecoveryState as State};

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.CompleteRecovery`. A repeat finishes what was begun and changes nothing else.
    ///
    /// # Errors
    /// `WLT-1419` while a proof is missing, `WLT-1422` while the waiting time runs or staff have
    /// not decided, `WLT-1421` for a recovery that has ended.
    pub async fn complete_recovery(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CompleteRecovery>,
        request: CompleteRecoveryRequest,
    ) -> Result<CompleteRecoveryResponse, Halt<IdentityError>> {
        let id = request.approval_id;
        let done = async {
            self.complete(ctx, &request, admitted.deadline()).await?;
            let recovery = self.shown_recovery(ctx, id).await?;
            Ok::<_, Fault>(CompleteRecoveryResponse { recovery })
        };
        done.await.map_err(|fault| match fault {
            Fault::Below(halted) => halted.into(),
            other => Halt::from(other.refusal()),
        })
    }

    async fn complete(
        &self,
        ctx: &mut Context,
        request: &CompleteRecoveryRequest,
        deadline: Instant,
    ) -> Result<(), Fault> {
        let id = request.approval_id;
        let mut found = self.recovery(ctx, id).await?;
        if found.state == State::Completed {
            return Ok(());
        }
        if !found.open() {
            return Err(NOT_POSSIBLE);
        }
        self.settings.recovery_wait().ok_or_else(unanswered)?;
        self.may_give(
            ctx,
            (found.party, None),
            completes(found.new_phone.is_some()),
        )
        .await?;
        if !found.completing {
            if matches!(found.state, State::Proving | State::Waiting) {
                self.advance(ctx, id, deadline).await?;
                found = self.recovery(ctx, id).await?;
            }
            self.must_be_ready(ctx, &found).await?;
            let entries = request.entries.as_ref();
            let entries = entries.ok_or(Fault::invalid("entries"))?;
            let confirmation = request.confirmation.as_ref();
            self.begin_completion(ctx, &found, (entries, confirmation))
                .await?;
        }
        // What was begun is finished as it was begun.
        self.finish_recovery(ctx, id, deadline).await?;
        match self.recovery(ctx, id).await?.state {
            State::Completed => Ok(()),
            _ => Err(NOT_POSSIBLE),
        }
    }

    async fn must_be_ready(&self, ctx: &mut Context, found: &Recovery) -> Result<(), Fault> {
        match found.state {
            State::Ready => Ok(()),
            State::Proving => {
                let sets = self.sets(ctx, found.id).await?;
                let missing = sets.into_iter().next().map(|set| set.missing);
                let missing = missing.ok_or(NOT_POSSIBLE)?;
                let code = |kind: IdentityProofKind| kit_contract::Code::parse(kind.code());
                let kinds = missing.into_iter().map(code).collect::<Result<_, _>>();
                let kinds = kinds.map_err(|_| Fault::damaged())?;
                Err(IdentityError::MoreProofNeeded { kinds }.into())
            }
            State::Waiting => {
                let now = self.clock.now().unix_millis();
                let after = found
                    .wait_until
                    .map(|until| until.unix_millis().saturating_sub(now));
                let after = after.and_then(|millis| u64::try_from(millis).ok());
                let after = after.map(core::time::Duration::from_millis);
                Err(IdentityError::RecoveryWaiting { after }.into())
            }
            State::Review => Err(IdentityError::RecoveryWaiting { after: None }.into()),
            _ => Err(NOT_POSSIBLE),
        }
    }

    /// Checks the entries against the phone that will hold the PIN and marks the step.
    async fn begin_completion(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        (entries, confirmation): (&IdentityPinEntries, Option<&IdentityConfirmation>),
    ) -> Result<(), Fault> {
        let party = found.party.ok_or(NOT_POSSIBLE)?;
        let (first, second) = (entry(&entries.first)?, entry(&entries.second)?);
        let (device, public, pending) = self.holding_phone(ctx, found, party, &first).await?;
        for entry in [&first, &second] {
            self.signed_by(entry, &public)?;
        }
        let confirmation = self.confirmed_keys(found, pending.as_ref(), &public, confirmation)?;
        // Asked only of somebody who holds the phone; without the yes nothing is marked.
        self.guardian_of_recovery(ctx, found, device).await?;
        let sets = self.sets(ctx, found.id).await?;
        let complete = sets.into_iter().find(|set| set.missing.is_empty());
        let mut kinds = complete.ok_or(NOT_POSSIBLE)?.kinds;
        if found.needs_review {
            kinds.push(IdentityProofKind::Review);
        }
        let text = |value: &Base64| value.as_str().to_owned();
        let kept = Kept {
            device,
            key: thumbprint(&public)?,
            kinds,
            entries: [
                text(&entries.first.envelope),
                text(&entries.first.content),
                text(&entries.first.shown),
                text(&entries.second.envelope),
                text(&entries.second.content),
                text(&entries.second.shown),
            ],
            confirmation,
        };
        self.mark(ctx, found, party, &kept).await
    }

    /// The yes of the guardian for the phone that will hold the PIN of a child (`IDN-130`).
    async fn guardian_of_recovery(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        device: DeviceId,
    ) -> Result<Option<Agreed>, Fault> {
        let party = found.party.ok_or(NOT_POSSIBLE)?;
        let waiting = match found.session {
            Some(session) => self.pending_of(ctx, session).await?,
            None => None,
        };
        let (model, public, approval) = match waiting.filter(|phone| phone.device == device) {
            Some(phone) => (phone.labels[1].clone(), phone.public, phone.approval),
            None => registered(ctx, device).await?,
        };
        let child = ChildPhone {
            model: &model,
            public: &public,
            approval: approval.as_deref(),
        };
        self.guardian_yes(ctx, (party, child), "identity.CompleteRecovery")
            .await
    }

    /// A new phone confirms its keys with the new PIN over the content of the recovery; a
    /// registered phone has nothing to confirm (`IDN-026`).
    fn confirmed_keys(
        &self,
        found: &Recovery,
        pending: Option<&Pending>,
        public: &[u8],
        confirmation: Option<&IdentityConfirmation>,
    ) -> Result<Option<[String; 4]>, Fault> {
        let wrong = || Fault::invalid("confirmation");
        let Some(pending) = pending else {
            return confirmation.map_or(Ok(None), |_| Err(wrong()));
        };
        let IdentityConfirmation::SealedPin(sealed) = confirmation.ok_or_else(wrong)? else {
            return Err(WRONG);
        };
        let shown = entry(sealed)?;
        if shown.content != pending.content_for(&found.id, found.expires_at)? {
            return Err(WRONG);
        }
        self.signed_by(&shown, public)?;
        let text = |value: &Base64| value.as_str().to_owned();
        Ok(Some([
            text(&sealed.envelope),
            text(&sealed.content),
            text(&sealed.shown),
            sealed.signature.as_ref().map(text).ok_or(WRONG)?,
        ]))
    }

    /// The waiting phone of a sign-in on a new one, or the registered phone that signed the
    /// first entry.
    async fn holding_phone(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        party: PartyId,
        first: &Entry,
    ) -> Result<(DeviceId, Vec<u8>, Option<Pending>), Fault> {
        let waiting = match found.session {
            Some(session) => self.pending_of(ctx, session).await?,
            None => None,
        };
        if let Some(pending) = waiting {
            return Ok((pending.device, pending.public.clone(), Some(pending)));
        }
        let cell = self.proof_cell()?;
        let signed = SignedBytes::new(&cell, first.content.as_bytes(), first.shown.as_bytes());
        let phone = self
            .signing_phone(ctx, party, signed.as_bytes(), &first.signature)
            .await
            .map_err(|_| WRONG)?;
        if let Some(session) = found.session
            && self.device_of(ctx, session).await? != Some(phone.device)
        {
            return Err(IdentityError::DeviceNotTrusted.into());
        }
        Ok((phone.device, phone.public, None))
    }

    pub(crate) fn proof_cell(&self) -> Result<proofs::CellId, Fault> {
        proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| Fault::damaged())
    }

    pub(crate) fn signed_by(&self, entry: &Entry, public: &[u8]) -> Result<(), Fault> {
        let shown = Shown::read(entry.shown.as_bytes()).map_err(|_| WRONG)?;
        let approved = self.trust.releases.iter().any(|release| {
            release.digest == shown.release && release.languages.contains(&shown.language)
        });
        let cell = self.proof_cell()?;
        let signed = SignedBytes::new(&cell, entry.content.as_bytes(), entry.shown.as_bytes());
        let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public);
        let holds = key.verify(signed.as_bytes(), &entry.signature).is_ok();
        if approved && holds {
            Ok(())
        } else {
            Err(WRONG)
        }
    }

    /// Marks the step under the lock of the access; the database checks once more that the
    /// recovery may be completed. A second caller finds the mark and finishes the same step.
    async fn mark(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        party: PartyId,
        kept: &Kept,
    ) -> Result<(), Fault> {
        let (id, key, person) = (found.id, found.row(), row(party.to_bytes()));
        let sealed = self.secrets.seal(id.to_bytes(), &kept.write());
        let sealed = sealed.ok_or_else(Fault::damaged)?;
        let mut random = [0_u8; 8];
        self.random.fill(&mut random);
        let job = crate::secrets::hex(&random);
        let now = At(self.clock.now());
        let due = now.later(core::time::Duration::from_secs(30)).0;
        self.boundaries.step_boundary(Boundary::new(
            "identity.completion",
            "mark 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteRecovery"), |tx| {
            let (sealed, job) = (sealed.clone(), job.clone());
            Box::pin(async move {
                tx.lock::<LockAccessAlone>(&[person]).await?;
                let state = tx.lock::<LockRecovery>(&[key]).await?;
                if !matches!(state.first(), Some((state,)) if state == "ready") {
                    return Err(NOT_POSSIBLE);
                }
                if tx.run::<MarkCompleting>((key, &sealed[..])).await? > 0 {
                    crate::recovery_jobs::finish_later(tx, (id, &job), due).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Sets the PIN and then switches the phone. Without a clear answer of the PIN service the
    /// mark stays and the step is repeated with the same key; a clear refusal takes it back.
    pub(crate) async fn finish_recovery(
        &self,
        ctx: &mut Context,
        id: ApprovalId,
        deadline: Instant,
    ) -> Result<(), Fault> {
        let found = self.recovery(ctx, id).await?;
        if found.state == State::Completed {
            return self.after_completion(ctx, &found).await;
        }
        let Some(sealed) = found.sealed_set.as_deref().filter(|_| found.completing) else {
            return Ok(());
        };
        // While a stop or the level forbids it, what was begun stands still.
        self.may_give(
            ctx,
            (found.party, None),
            completes(found.new_phone.is_some()),
        )
        .await?;
        let text = self.secrets.open(id.to_bytes(), sealed);
        let kept = Kept::read(&text.ok_or_else(Fault::damaged)?)?;
        // Checked again at each step: without a standing yes what was begun stands still.
        let guardian = self.guardian_of_recovery(ctx, &found, kept.device).await?;
        let mut request = self.set_request(ctx, &found, &kept).await?;
        if let Some(guardian) = &guardian {
            request.proofs.push(guardian.proof()?);
        }
        // The same entries repeat with the same key, other entries never.
        let entries = self.secrets.hash(
            "recovery-entries",
            &[&id.to_bytes(), kept.entries[0].as_bytes()],
        );
        let mut of = [0_u8; 16];
        for (to, from) in of.iter_mut().zip(entries) {
            *to = from;
        }
        let key = Keyed(of);
        let call = self.to_pin("identity.CompleteRecovery", "recovery-pin", key, deadline)?;
        let admitted = Admitted::<pin::op::SetPin>::check(&call)?;
        if let Err(halt) = self.pin.set_pin(&mut (), &admitted, request).await {
            return Err(self
                .not_done(ctx, &found, Fault::Below(halt.pass()))
                .await?);
        }
        let enrolment = match self.enrolment_of(ctx, &found, &kept, deadline).await {
            Ok(enrolment) => enrolment,
            Err(fault) => return Err(self.not_done(ctx, &found, fault).await?),
        };
        self.may_give(
            ctx,
            (found.party, None),
            completes(found.new_phone.is_some()),
        )
        .await?;
        self.switch_phone(ctx, &found, &kept, (enrolment.as_ref(), guardian.as_ref()))
            .await?;
        let found = self.recovery(ctx, id).await?;
        self.after_completion(ctx, &found).await
    }

    /// What ends for certain takes the mark back, and the person begins again with new
    /// entries. What nobody knows keeps it, and the step is repeated.
    async fn not_done(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        fault: Fault,
    ) -> Result<Fault, Fault> {
        let certain = matches!(fault, Fault::Below(Halted::Refused(_)) | Fault::Refused(_));
        // The PIN service has checked the proofs itself and they do not hold (`IDN-014`).
        let invented = matches!(&fault, Fault::Below(Halted::Refused(refused))
            if refused.failure.code().number() == 1365);
        if certain {
            let person = found.party.ok_or_else(Fault::damaged)?;
            let (person, key) = (row(person.to_bytes()), found.row());
            self.boundaries.step_boundary(Boundary::new(
                "identity.completion",
                "not_done 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("identity.CompleteRecovery"), |tx| {
                Box::pin(async move {
                    tx.lock::<LockAccessAlone>(&[person]).await?;
                    tx.lock::<LockRecovery>(&[key]).await?;
                    tx.run::<UnmarkCompleting>((key,)).await?;
                    if invented {
                        let kind = "recovery_proof_refused";
                        let values = (kind, person, None, None, None, Some(key), None);
                        tx.run::<AddNoted>(values).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(fault)
    }

    async fn set_request(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        kept: &Kept,
    ) -> Result<pin::SetPinRequest, Fault> {
        let party = found.party.ok_or_else(Fault::damaged)?;
        let parsed = |text: &str| Base64::parse(text).map_err(|_| Fault::damaged());
        let [e1, c1, s1, e2, c2, s2] = &kept.entries;
        let envelope = |envelope: &str, content: &str, shown: &str| {
            Ok::<_, Fault>(pin::PinEnvelope {
                envelope: parsed(envelope)?,
                content: parsed(content)?,
                shown: parsed(shown)?,
            })
        };
        let thumbprint = kit_contract::Token::parse(&kept.key).map_err(|_| Fault::damaged())?;
        let maker = || {
            pin::PinMaker::Phone(pin::PinPhone {
                device_id: kept.device,
                phone_key: thumbprint.clone(),
            })
        };
        Ok(pin::SetPinRequest {
            party_id: party,
            entries: pin::PinEntries {
                first: envelope(e1, c1, s1)?,
                second: envelope(e2, c2, s2)?,
                present: None,
                first_maker: maker(),
                second_maker: maker(),
                present_maker: None,
            },
            approval_id: Some(found.id),
            proofs: self.proofs_of(ctx, found, &kept.kinds).await?,
            birth_date: None,
            phone: None,
        })
    }

    async fn device_of(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<Option<DeviceId>, Fault> {
        let id = row(session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<crate::queries::FindSession>((id,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let device = found.and_then(|found| found.2);
        let device = device.map(|id| DeviceId::from_bytes(*id.as_bytes()));
        device.transpose().map_err(|_| Fault::damaged())
    }

    /// The evidence that was stored with the confirmation of this kind.
    async fn evidence_of(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        kind: &'static str,
    ) -> Result<Base64, Fault> {
        let key = found.row();
        let stored = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx
                        .optional::<crate::queries::ConfirmationEvidence>((key, kind))
                        .await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let evidence = stored.and_then(|(evidence,)| evidence);
        to_base64(&evidence.ok_or_else(Fault::damaged)?).ok_or_else(Fault::damaged)
    }

    /// The signatures of the two who allowed the recovery.
    async fn review_of(&self, ctx: &mut Context, found: &Recovery) -> Result<Base64, Fault> {
        let key = found.row();
        let stored = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<crate::queries::ReviewEvidence>((key,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (evidence,) = stored.ok_or_else(Fault::damaged)?;
        to_base64(&evidence).ok_or_else(Fault::damaged)
    }

    /// What the PIN service checks by itself; the rest it knows or takes from this module.
    pub(crate) async fn proofs_of(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        kinds: &[IdentityProofKind],
    ) -> Result<Vec<pin::PinProof>, Fault> {
        let mut proofs = Vec::new();
        for kind in kinds {
            let proof = match kind {
                IdentityProofKind::Face => {
                    let session = found.session.ok_or_else(Fault::damaged)?;
                    let pending = self.pending_of(ctx, session).await?;
                    let face = pending.and_then(|pending| pending.face);
                    let face = face.ok_or_else(Fault::damaged)?;
                    Some(to_base64(&face).ok_or_else(Fault::damaged)?)
                }
                IdentityProofKind::Agent => Some(self.evidence_of(ctx, found, "agent").await?),
                IdentityProofKind::Branch => Some(self.evidence_of(ctx, found, "branch").await?),
                IdentityProofKind::Review => Some(self.review_of(ctx, found).await?),
                _ => None,
            };
            let kind = pin::PinProofKind::of(kind.code()).ok_or_else(Fault::damaged)?;
            proofs.push(pin::PinProof { kind, proof });
        }
        Ok(proofs)
    }
}

/// The model and the keys of a registered phone.
async fn registered(
    ctx: &mut Context,
    device: DeviceId,
) -> Result<(String, Vec<u8>, Option<Vec<u8>>), Fault> {
    let id = row(device.to_bytes());
    let (view, keys) = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                let view = rx.optional::<DeviceView>((id,)).await?;
                Ok::<_, Fault>((view, rx.all::<UsableKeys>((id,)).await?))
            })
        })
        .await?;
    let model = view.and_then(|view| view.3);
    let model = model.filter(|model| !model.is_empty());
    let key = |wanted: &str| {
        let found = keys.iter().find(|(kind, ..)| kind == wanted);
        found.map(|(_, public, _)| public.clone())
    };
    let public = key("phone").ok_or(NOT_POSSIBLE)?;
    Ok((
        model.unwrap_or_else(|| "-".to_owned()),
        public,
        key("approval"),
    ))
}

pub(crate) fn thumbprint(public: &[u8]) -> Result<String, Fault> {
    let key = proofs::PersonKey::new(public).map_err(|_| WRONG)?;
    Ok(Word::write(&key.thumbprint()))
}

/// What a completion gives: with a new number it also changes the number (trust.md §4.1).
const fn completes(new_number: bool) -> Gives {
    if new_number {
        Gives::NamedNewMeans
    } else {
        Gives::NewMeans
    }
}

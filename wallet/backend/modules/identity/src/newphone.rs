// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A new phone (identity.md §4.5, §4.6). It waits with its sign-in and becomes a phone of a
//! person only with the code, the face check and the PIN over the content that names its keys.
//! Before that nobody is looked up, so that every number gets the same answers.

use kit_class::Purpose;
use kit_contract::{Admitted, Base64, Code, Halt, PersonalText};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, DeviceId, Instant, PartyId, SessionId};
use pin::{PinApi, PinProofKind, PinPurpose};
use proofs::{Binding, Channel, Enrolled, Line, PersonKey, PhoneAdd, Reference, Word};

use crate::complete::{Case, Confirmed, Phone, answer, become_active, failed};
use crate::guardian::{Agreed, ChildPhone};
use crate::held::{Held, Step};
use crate::module::{Fault, Outside, SignIn, TokenClaims, row};
use crate::pace::Pace;
use crate::queries::{AddDevice, AddKey, AddPending, AddProof, BindSession, CountedPhones};
use crate::queries::{BindPhone, TrustDevice};
use crate::queries::{DropPending, FindAccess, FindPending, HadPhone, LockAccessAlone};
use crate::queries::{LockDeviceAlone, LockSession, RemovePhone};
use crate::queries::{SetFaceProof, StartCoolingOff};
use crate::risk::{About, RiskMoment, Verdict};
use crate::secrets::{base64, to_base64};
use crate::sets::missing_kinds;
use crate::sign_in::{Found, given};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{CompleteSignInRequest, CompleteSignInResponse, IdentityConfirmation};
use crate::{IdentityError, IdentityPath, IdentityProofKind, IdentityWay};
use crate::{RegisterDeviceRequest, RegisterDeviceResponse, op};

const WRONG: Fault = Fault::Refused(IdentityError::ProofInvalid);

struct Listing;

impl Purpose for Listing {
    fn name(&self) -> &'static str {
        "identity.phone_list"
    }
}

/// A short text that the person sees again in the list of phones.
fn label<'a>(text: &'a PersonalText, field: &'static str) -> Result<&'a str, Fault> {
    let text = text.reveal_for(&Listing).as_str();
    if text.chars().count() <= 40 {
        Ok(text)
    } else {
        Err(Fault::invalid(field))
    }
}

/// The thumbprint of a phone key as the interface types it.
pub(crate) fn thumbprint_of(public: &[u8]) -> Result<kit_contract::Hash, Fault> {
    let thumbprint = key(public)?.thumbprint();
    let text = crate::secrets::hex(thumbprint.as_bytes());
    kit_contract::Hash::parse(&text).map_err(|_| Fault::damaged())
}

fn key(public: &[u8]) -> Result<PersonKey, Fault> {
    PersonKey::new(public).map_err(|_| WRONG)
}

pub(crate) fn binding(session: SessionId, until: Instant) -> Result<Binding, Fault> {
    Ok(Binding {
        reference: Reference::read(&session.to_string()).map_err(|_| Fault::damaged())?,
        until: u64::try_from(until.unix_millis())
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or_else(Fault::damaged)?,
    })
}

/// The content `phone_add` that names exactly these keys (`IDN-026`).
pub(crate) fn facts(
    model: &str,
    phone: &PersonKey,
    approval: Option<&PersonKey>,
) -> Result<PhoneAdd, Fault> {
    Ok(PhoneAdd {
        model: Line::read(model).map_err(|_| Fault::invalid("model"))?,
        phone_key: phone.thumbprint(),
        approval_key: approval.map(PersonKey::thumbprint),
        first_envelope: None,
    })
}

/// The waiting phone of a sign-in.
pub(crate) struct Pending {
    pub(crate) device: DeviceId,
    pub(crate) public: Vec<u8>,
    hardware: Vec<u8>,
    pub(crate) approval: Option<Vec<u8>>,
    pub(crate) labels: [String; 3],
    content: String,
    pub(crate) face: Option<Vec<u8>>,
}

impl Pending {
    /// The keys of the waiting phone as they are checked, and the content `phone_add` of a
    /// recovery, which names them and its end.
    pub(crate) fn enrolment(
        &self,
        party: PartyId,
        (reference, until): (&dyn core::fmt::Display, Instant),
    ) -> Result<(Phone, Binding, PhoneAdd), Fault> {
        let (phone, facts) = enrolling(party, self)?;
        let binding = Binding {
            reference: Reference::read(&reference.to_string()).map_err(|_| Fault::damaged())?,
            until: proof_instant(until)?,
        };
        Ok((phone, binding, facts))
    }

    /// The content `phone_add` of these keys for a recovery, without a person.
    pub(crate) fn content_for(
        &self,
        reference: &dyn core::fmt::Display,
        until: Instant,
    ) -> Result<String, Fault> {
        let phone_key = key(&self.public)?;
        let approval = self.approval.as_deref().map(key).transpose()?;
        let facts = facts(&self.labels[1], &phone_key, approval.as_ref())?;
        let binding = Binding {
            reference: Reference::read(&reference.to_string()).map_err(|_| Fault::damaged())?,
            until: proof_instant(until)?,
        };
        proofs::content(&facts, &binding, Channel::App)
            .and_then(|content| content.write())
            .map_err(|_| WRONG)
    }
}

fn proof_instant(at: Instant) -> Result<proofs::Instant, Fault> {
    u64::try_from(at.unix_millis())
        .ok()
        .and_then(|millis| proofs::Instant::from_millis(millis).ok())
        .ok_or_else(Fault::damaged)
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.RegisterDevice`: the two keys of a new phone for a sign-in by number. The
    /// answer does not depend on who the number belongs to.
    ///
    /// # Errors
    /// `WLT-1360` for a sign-in that does not run, `WLT-1365` for a hardware proof that does
    /// not hold, for another kind of sign-in and for a second phone of the same sign-in.
    pub async fn register_device(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RegisterDevice>,
        request: RegisterDeviceRequest,
    ) -> Result<RegisterDeviceResponse, Halt<IdentityError>> {
        let session = request.session_id;
        self.keep_phone(ctx, &request, admitted.network())
            .await
            .map_err(|fault| fault.halt(session))
    }

    async fn keep_phone(
        &self,
        ctx: &mut Context,
        request: &RegisterDeviceRequest,
        network: Option<&kit_contract::Hash>,
    ) -> Result<RegisterDeviceResponse, Fault> {
        let session = request.session_id;
        self.may_give(ctx, (None, None), Gives::NewMeans).await?;
        if request.first_entry_hash.is_some() {
            return Err(Fault::invalid("first_entry_hash"));
        }
        let found = self.find(ctx, session).await?;
        if found.path != "new_device" {
            return Err(WRONG);
        }
        let bytes = |text: &Base64, field| base64(text.as_str()).ok_or(Fault::invalid(field));
        let public = bytes(&request.phone_key, "phone_key")?;
        let approval = request.approval_key.as_ref();
        let approval = approval.map(|k| bytes(k, "approval_key")).transpose()?;
        let proof = bytes(&request.phone_key_proof, "phone_key_proof")?;
        // One phone that tries many numbers is one key.
        let pace = self.secrets.hash("phone-key", &[&public]);
        self.count(ctx, "phone", &pace, self.settings.phone_attempts)
            .await?;
        let number = self.number_of(ctx, session).await?;
        self.note_pair(ctx, session, &public, &number).await?;
        let address = self.address_key(network);
        self.count(ctx, "address", &address, self.settings.address_attempts)
            .await?;
        let labels = (
            label(&request.name, "name")?,
            label(&request.model, "model")?,
            label(&request.system, "system")?,
        );
        let phone_key = key(&public)?;
        let approval_key = approval.as_deref().map(key).transpose()?;
        let facts = facts(labels.1, &phone_key, approval_key.as_ref())?;
        if self.outside.attested(&public, &proof).await != Some(true) {
            return Err(WRONG);
        }
        let of = binding(session, found.expires_at)?;
        let content = proofs::content(&facts, &of, Channel::App)
            .and_then(|content| content.write())
            .map_err(|_| WRONG)?;
        let device = DeviceId::new(&*self.clock, &*self.random);
        let (id, phone) = (row(session.to_bytes()), row(device.to_bytes()));
        let text = content.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "identity.newphone",
            "keep_phone 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.RegisterDevice"), |tx| {
            let (public, proof, approval) = (&public[..], &proof[..], approval.as_deref());
            Box::pin(async move {
                let live = tx.lock::<LockSession>(&[id]).await?;
                if !matches!(live.first(), Some((state, true)) if state == "starting") {
                    return Err(WRONG);
                }
                let (name, model, system) = labels;
                let values = (
                    id, phone, public, proof, approval, name, model, system, text,
                );
                tx.optional::<AddPending>(values).await?.ok_or(WRONG)?;
                Ok(())
            })
        })
        .await?;
        Ok(RegisterDeviceResponse {
            device_id: device,
            content: to_base64(content.as_bytes()).ok_or_else(Fault::damaged)?,
        })
    }

    pub(crate) async fn pending(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<Pending, Fault> {
        self.pending_of(ctx, session).await?.ok_or(WRONG)
    }

    pub(crate) async fn pending_of(
        &self,
        ctx: &mut Context,
        session: SessionId,
    ) -> Result<Option<Pending>, Fault> {
        let id = row(session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<FindPending>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        let Some(found) = found else {
            return Ok(None);
        };
        let (device, public, hardware, approval, name, model, system, content, face) = found;
        Ok(Some(Pending {
            device: DeviceId::from_bytes(*device.as_bytes()).map_err(|_| Fault::damaged())?,
            public,
            hardware,
            approval,
            labels: [name, model, system],
            content,
            face,
        }))
    }

    /// The face check, which counts like a code: for a number without a person it fails in the
    /// same way as for a wrong face.
    pub(crate) async fn enter_face(
        &self,
        ctx: &mut Context,
        session: SessionId,
        check: &str,
    ) -> Result<(), Fault> {
        self.pending(ctx, session).await?;
        let phone = self.number_of(ctx, session).await?;
        let number = self
            .secrets
            .hash("face", &[crate::codes::digits(&phone).as_bytes()]);
        self.count(ctx, "number", &number, self.settings.number_attempts)
            .await?;
        let failed = Fault::Refused(IdentityError::FaceCheckFailed);
        let statement = self.outside.face(&phone, check).await.ok_or(failed)?;
        let id = row(session.to_bytes());
        let hash = self
            .secrets
            .hash("proof", &[b"face", id.as_bytes(), &statement]);
        self.boundaries.step_boundary(Boundary::new(
            "identity.newphone",
            "enter_face 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.AddProof"), |tx| {
            let (statement, hash) = (&statement[..], &hash[..]);
            Box::pin(async move {
                let live = tx.lock::<LockSession>(&[id]).await?;
                if !matches!(live.first(), Some((state, true)) if state == "starting") {
                    return Err(WRONG);
                }
                tx.run::<SetFaceProof>((id, statement)).await?;
                tx.optional::<AddProof>((hash, id, "face")).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// The end of a sign-in on a new phone. The PIN is compared only after every other proof.
    pub(crate) async fn finish_new(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        request: &CompleteSignInRequest,
        found: Found,
    ) -> Result<CompleteSignInResponse, Fault> {
        let session = request.session_id;
        let given: Vec<_> = given(ctx, session).await?.iter().map(|g| g.0).collect();
        let missing = missing_kinds(&given, self.settings.factors_forbidden);
        if missing != [IdentityProofKind::Pin] {
            let kinds = missing.into_iter();
            let kinds = kinds.filter_map(|kind| Code::parse(kind.code()).ok());
            let kinds = kinds.collect();
            return Err(IdentityError::MoreProofNeeded { kinds }.into());
        }
        let pending = self.pending(ctx, session).await?;
        let confirmation = request.confirmation.as_ref();
        let confirmation = confirmation.ok_or(Fault::invalid("confirmation"))?;
        // A signature alone is not enough: every set has the PIN.
        let IdentityConfirmation::SealedPin(sealed) = confirmation else {
            return Err(WRONG);
        };
        let number = self.number_of(ctx, session).await?;
        let party = self.outside.person_of(&number).await.ok_or(WRONG)?;
        open_access(ctx, party).await?;
        let (phone, facts) = enrolling(party, &pending)?;
        let of = binding(session, found.expires_at)?;
        let content = proofs::content(&facts, &of, Channel::App).map_err(|_| WRONG)?;
        if content.write().map_err(|_| WRONG)? != pending.content {
            return Err(WRONG);
        }
        // A child needs the yes of the guardian first, which the PIN service checks too.
        let child = ChildPhone {
            model: &pending.labels[1],
            public: &pending.public,
            approval: pending.approval.as_deref(),
        };
        let guardian = self
            .guardian_yes(ctx, (party, child), "identity.CompleteSignIn")
            .await?;
        let mut proofs = handed_on(&given, &pending)?;
        if let Some(guardian) = &guardian {
            proofs.push(guardian.proof()?);
        }
        let case = Case {
            content,
            purpose: PinPurpose::Approve,
            proofs,
            recovery: None,
        };
        let step = (session.to_bytes(), "identity.CompleteSignIn");
        let sent = self
            .with_pin(ctx, deadline, step, case, (&phone, sealed))
            .await;
        let sent = match sent {
            Ok(sent) => sent,
            Err(fault) => {
                failed(&self.boundaries, ctx, session, &phone, &fault).await?;
                return Err(fault);
            }
        };
        sent.check(facts, &of, (&phone.person, &self.trust, self.now()?))?;
        self.new_phone_allowed(
            ctx,
            (session, party),
            ((phone.device, &phone.thumbprint), &given),
        )
        .await?;
        let confirmed = Confirmed {
            party,
            device: phone.device,
            key: phone.thumbprint.clone(),
            way: IdentityWay::Pin,
            evidence: sent.write().ok_or_else(Fault::damaged)?,
            used: self.secrets.hash("confirmed", &[sent.content.as_bytes()]),
        };
        let claims = TokenClaims {
            session,
            party,
            device: Some(phone.device),
            key: confirmed.key.clone(),
            way: confirmed.way,
            channel: crate::IdentityChannel::App,
            until: None,
            at: self.clock.now(),
            role: crate::IdentityRole::Customer,
            acting_for: None,
        };
        let token = self.signed_token(ctx, &claims, Pace::SignIn).await?;
        self.may_hand_out(ctx, &claims, Gives::NewMeans).await?;
        let replaced = request.replaced_device_id;
        let times = self
            .trust_phone(
                ctx,
                session,
                (&confirmed, &pending, &given),
                (replaced, guardian),
            )
            .await?;
        self.hand_over(ctx, (party, phone.device), &confirmed.evidence)
            .await?;
        let path = IdentityPath::NewDevice;
        answer((session, path), &confirmed, token, (claims.at, times))
    }

    /// The effect of `new_device` (§4.9). No proof beyond the set is accepted on this way yet,
    /// so a challenge is not met and nothing is trusted.
    async fn new_phone_allowed(
        &self,
        ctx: &mut Context,
        (session, party): (SessionId, PartyId),
        (phone, given): ((DeviceId, &str), &[IdentityProofKind]),
    ) -> Result<(), Fault> {
        let about = About {
            subject: session.to_string(),
            device: Some(phone.0),
            channel: crate::IdentityChannel::App,
            methods: given
                .iter()
                .map(|kind| kind.code())
                .chain(["pin"])
                .collect(),
        };
        let moment = RiskMoment::NewDevice;
        match self.ask_risk(ctx, moment, party, about).await?.verdict {
            Verdict::Allow => Ok(()),
            Verdict::Challenge => {
                let kinds = ["old_phone", "branch", "agent"].into_iter();
                let kinds = kinds.filter_map(|kind| Code::parse(kind).ok()).collect();
                Err(IdentityError::MoreProofNeeded { kinds }.into())
            }
            Verdict::Hold => {
                let step = Step {
                    party,
                    kind: "phone",
                    parts: &[phone.1.as_bytes()],
                };
                let item = ApprovalId::new(&*self.clock, &*self.random);
                match self.held(ctx, step, item).await? {
                    Held::Released => Ok(()),
                    Held::Waiting => Err(IdentityError::UnderReview.into()),
                }
            }
            Verdict::Refuse => {
                self.end_refused(ctx, session, party).await?;
                Err(IdentityError::RefusedByCheck.into())
            }
        }
    }

    /// Phone, keys, limit, cooling-off and session in one change, with the access held alone.
    async fn trust_phone(
        &self,
        ctx: &mut Context,
        session: SessionId,
        (confirmed, pending, given): (&Confirmed, &Pending, &[IdentityProofKind]),
        (replaced, guardian): (Option<DeviceId>, Option<Agreed>),
    ) -> Result<(Instant, Instant, Instant), Fault> {
        let id = row(session.to_bytes());
        let replaced = replaced.map(|device| row(device.to_bytes()));
        let max = usize::from(self.settings.max_devices);
        let cooling = i32::try_from(self.settings.cooling_off_seconds).unwrap_or(i32::MAX);
        let seconds = self.session_seconds();
        let platform = self.outside.platform_device(&pending.public).await;
        let persons = i32::from(self.settings.max_persons_per_device);
        let basis: Vec<String> = given
            .iter()
            .map(|kind| kind.code().to_owned())
            .chain(["pin".to_owned()])
            .collect();
        self.boundaries.step_boundary(Boundary::new(
            "identity.newphone",
            "trust_phone 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.CompleteSignIn"), |tx| {
            let basis = basis.clone();
            let platform = platform.clone();
            let guardian = guardian.clone();
            Box::pin(async move {
                let person = row(confirmed.party.to_bytes());
                let access = tx.lock::<LockAccessAlone>(&[person]).await?;
                if !matches!(access.first(), Some((state,)) if state == "open") {
                    return Err(Fault::Refused(IdentityError::AccessBlocked));
                }
                let counted = tx.all::<CountedPhones>((person,)).await?;
                let full = counted.len() >= max;
                let named = replaced.filter(|old| counted.iter().any(|(id,)| id == old));
                if full && named.is_none() {
                    return Err(too_many(&counted));
                }
                if !full && replaced.is_some() {
                    return Err(Fault::invalid("replaced_device_id"));
                }
                if let Some(old) = named {
                    tx.lock::<LockDeviceAlone>(&[old]).await?;
                    tx.run::<RemovePhone>((old, "replaced")).await?;
                }
                tx.lock::<LockSession>(&[id]).await?;
                let had = tx.optional::<HadPhone>((person,)).await?;
                add_phone(tx, person, confirmed, pending).await?;
                let phone = row(confirmed.device.to_bytes());
                // Without the yes the database refuses the trust of a child's phone.
                if let Some(guardian) = &guardian {
                    guardian
                        .use_on(tx, "identity.CompleteSignIn", phone)
                        .await?;
                }
                tx.run::<TrustDevice>((phone, basis)).await?;
                if let Some(platform) = platform.as_deref() {
                    let bound = tx.optional::<BindPhone>((phone, platform, persons)).await?;
                    if bound != Some((true,)) {
                        return Err(Fault::Refused(IdentityError::TooManyPersons));
                    }
                }
                if had.is_none_or(|(had,)| had) {
                    tx.run::<StartCoolingOff>((person, cooling)).await?;
                }
                tx.run::<BindSession>((id, person, phone)).await?;
                let times = become_active(tx, id, confirmed, seconds).await?;
                tx.run::<DropPending>((id,)).await?;
                tell(tx).await?;
                Ok(times)
            })
        })
        .await
    }
}

/// The new phone with the keys against which its confirmation is checked.
pub(crate) fn enrolling(party: PartyId, pending: &Pending) -> Result<(Phone, PhoneAdd), Fault> {
    let phone_key = key(&pending.public)?;
    let approval_key = pending.approval.as_deref().map(key).transpose()?;
    let facts = facts(&pending.labels[1], &phone_key, approval_key.as_ref())?;
    let phone = Phone {
        party,
        device: pending.device,
        thumbprint: phone_key.thumbprint().write(),
        person: Enrolled {
            person: proofs::PartyId::read(&party.to_string()).map_err(|_| WRONG)?,
            phone_key: Some(phone_key),
            approval_key,
        },
        public: pending.public.clone(),
    };
    Ok((phone, facts))
}

/// The proofs that the PIN service checks by itself (`IDN-029`).
pub(crate) fn handed_on(
    given: &[IdentityProofKind],
    pending: &Pending,
) -> Result<Vec<pin::PinProof>, Fault> {
    given
        .iter()
        .map(|kind| {
            let proof = match kind {
                IdentityProofKind::Face => {
                    let face = pending.face.as_deref().ok_or(WRONG)?;
                    Some(to_base64(face).ok_or_else(Fault::damaged)?)
                }
                _ => None,
            };
            let kind = PinProofKind::of(kind.code()).ok_or(WRONG)?;
            Ok(pin::PinProof { kind, proof })
        })
        .collect()
}

/// Said only after good proofs: a new phone needs open access.
async fn open_access(ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
    let person = row(party.to_bytes());
    let found = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                rx.optional::<FindAccess>((person,))
                    .await
                    .map_err(Fault::from)
            })
        })
        .await?;
    match found {
        Some((state, ..)) if state == "open" => Ok(()),
        Some(_) => Err(IdentityError::AccessBlocked.into()),
        None => Err(IdentityError::DeviceNotTrusted.into()),
    }
}

fn too_many(counted: &[(kit_db::RowId,)]) -> Fault {
    let ids = counted
        .iter()
        .map(|(id,)| DeviceId::from_bytes(*id.as_bytes()));
    match ids.collect::<Result<Vec<_>, _>>() {
        Ok(device_ids) => IdentityError::DeviceLimit { device_ids }.into(),
        Err(_) => Fault::damaged(),
    }
}

pub(crate) async fn add_phone(
    tx: &mut kit_db::Tx<'_>,
    person: kit_db::RowId,
    confirmed: &Confirmed,
    pending: &Pending,
) -> Result<(), Fault> {
    let phone = row(pending.device.to_bytes());
    let [name, model, system] = &pending.labels;
    let values = (
        phone,
        person,
        name.as_str(),
        model.as_str(),
        system.as_str(),
    );
    tx.run::<AddDevice>(values).await?;
    let hardware = Some(pending.hardware.as_slice());
    let keys = [
        ("phone", Some(&pending.public), hardware),
        ("approval", pending.approval.as_ref(), None),
    ];
    for (kind, public, hardware) in keys {
        let Some(public) = public else { continue };
        let thumbprint = key(public)?.thumbprint().write();
        let values = (
            thumbprint.as_str(),
            public.as_slice(),
            kind,
            phone,
            person,
            hardware,
            confirmed.evidence.as_slice(),
        );
        tx.optional::<AddKey>(values).await?.ok_or(WRONG)?;
    }
    Ok(())
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A new approval key of a trusted phone, after its fingers or faces changed (identity.md §4.4).

use kit_class::Personal;
use kit_contract::{Admitted, Halt, PersonalText};
use kit_db::{At, Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{DeviceId, PartyId, SessionId};
use proofs::{Line, PersonKey, PhoneAdd, Reference, RowKey, RowValue, Word};

use crate::confirm::{Sent, content_of, enrolled};
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddApprovalKey, DeviceView, EndApprovalKey, FindSession, LockAccess};
use crate::queries::{LockDevice, SetGuardState, UsableKeys};
use crate::secrets::base64;
use crate::{IdentityAssurance, IdentityDevice, IdentityDeviceState, IdentityError};
use crate::{IdentityProofKind, ReplaceKeyRequest, ReplaceKeyResponse, op};

const CAUSE: Cause = Cause::operation("identity.ReplaceKey");

struct Caller {
    session: SessionId,
    party: PartyId,
    approval: kit_ids::ApprovalId,
    content: String,
}

/// What was checked and is now stored.
struct NewKey {
    device: DeviceId,
    public: Vec<u8>,
    thumbprint: String,
    enrolment: Vec<u8>,
}

const WRONG: Fault = Fault::Refused(IdentityError::ProofInvalid);

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.ReplaceKey`: the person has approved, with the PIN and the phone key, a content
    /// `phone_add` that names the phone key of this phone and the new approval key.
    ///
    /// # Errors
    /// `WLT-1365` for every other content or proof, `WLT-1370` for a phone that is not trusted.
    pub async fn replace_key(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReplaceKey>,
        request: ReplaceKeyRequest,
    ) -> Result<ReplaceKeyResponse, Halt<IdentityError>> {
        let evidence = admitted.principal().evidence();
        let (Some(session), Some(approved)) = (evidence.session(), evidence.approval()) else {
            return Err(Halt::from(
                Fault::General(GeneralError::ApprovalRequired).refusal(),
            ));
        };
        let caller = Caller {
            session: session.id(),
            party: session.party(),
            approval: approved.id(),
            content: approved.content().as_str().to_owned(),
        };
        self.new_key(ctx, &caller, &request)
            .await
            .map_err(|fault| fault.halt(caller.session))
    }

    async fn new_key(
        &self,
        ctx: &mut Context,
        caller: &Caller,
        request: &ReplaceKeyRequest,
    ) -> Result<ReplaceKeyResponse, Fault> {
        let public = base64(request.approval_key.as_str()).ok_or(Fault::invalid("approval_key"))?;
        let new = PersonKey::new(&public).map_err(|_| Fault::invalid("approval_key"))?;
        let enrolment = self
            .outside
            .approval_evidence(caller.approval)
            .await
            .ok_or(WRONG)?;
        let device = self.phone_of(ctx, caller).await?;
        self.check_enrolment(ctx, caller, device, (&new, &enrolment))
            .await?;
        let key = NewKey {
            device,
            public,
            thumbprint: proofs::Word::write(&new.thumbprint()),
            enrolment,
        };
        store(ctx, caller.party, &key).await?;
        self.hand_over(ctx, caller.party, &key).await?;
        view(ctx, device).await
    }

    async fn phone_of(&self, ctx: &mut Context, caller: &Caller) -> Result<DeviceId, Fault> {
        let id = row(caller.session.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<FindSession>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        match found {
            Some((state, Some(party), Some(device), ..))
                if state == "active" && party == row(caller.party.to_bytes()) =>
            {
                DeviceId::from_bytes(*device.as_bytes())
                    .map_err(|_| Fault::General(GeneralError::StoppedForSafety))
            }
            _ => Err(IdentityError::DeviceNotTrusted.into()),
        }
    }

    async fn check_enrolment(
        &self,
        ctx: &mut Context,
        caller: &Caller,
        device: DeviceId,
        (new, enrolment): (&PersonKey, &[u8]),
    ) -> Result<(), Fault> {
        let sent = Sent::read(enrolment)?;
        // What was approved is exactly what this evidence confirms.
        if hex(&proofs::Hash::of(sent.content.as_bytes())) != caller.content {
            return Err(WRONG);
        }
        let content = content_of(&sent)?;
        let id = row(device.to_bytes());
        let keys = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<UsableKeys>((id,)).await.map_err(Fault::from) })
            })
            .await?;
        let person = enrolled(&caller.party.to_string(), &keys)?;
        let phone_key = person.phone_key.as_ref().ok_or(WRONG)?.thumbprint();
        let model = match content.row(RowKey::Phone) {
            Some(RowValue::Text(model)) => Line::clone(model),
            _ => return Err(WRONG),
        };
        let facts = PhoneAdd {
            model,
            phone_key,
            approval_key: Some(new.thumbprint()),
            first_envelope: None,
        };
        let binding = content.binding();
        let approval = Reference::read(&caller.approval.to_string()).map_err(|_| WRONG)?;
        if binding.reference != approval || sent.device.as_str() != device.to_string() {
            return Err(WRONG);
        }
        let now = self.now()?;
        sent.check(facts, binding, (&person, &self.trust, now))
    }

    /// The guard enters the key or refuses it; without an answer it stays unusable.
    async fn hand_over(
        &self,
        ctx: &mut Context,
        party: PartyId,
        key: &NewKey,
    ) -> Result<(), Fault> {
        let answer = self
            .outside
            .register_key(party, key.device, &key.enrolment)
            .await;
        let Some(entered) = answer else {
            return Ok(());
        };
        let state = if entered { "entered" } else { "refused" };
        let thumbprint = key.thumbprint.as_str();
        ctx.transaction_boxed(CAUSE, |tx| {
            Box::pin(async move {
                tx.run::<SetGuardState>((thumbprint, state)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        if entered { Ok(()) } else { Err(WRONG) }
    }

    pub(crate) fn now(&self) -> Result<proofs::Instant, Fault> {
        u64::try_from(self.clock.now().unix_millis())
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or(Fault::General(GeneralError::StoppedForSafety))
    }
}

fn hex(hash: &proofs::Hash) -> String {
    hash.as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Ends the approval key before and adds the new one, or changes nothing.
async fn store(ctx: &mut Context, party: PartyId, key: &NewKey) -> Result<(), Fault> {
    let person = row(party.to_bytes());
    let phone = row(key.device.to_bytes());
    ctx.transaction_boxed(CAUSE, |tx| {
        Box::pin(async move {
            let access = tx.lock::<LockAccess>(&[person]).await?;
            if !matches!(access.first(), Some((state,)) if state == "open") {
                return Err(Fault::Refused(IdentityError::AccessBlocked));
            }
            let device = tx.lock::<LockDevice>(&[phone]).await?;
            if !matches!(device.first(), Some((owner, state))
                if *owner == person && state == "trusted")
            {
                return Err(Fault::Refused(IdentityError::DeviceNotTrusted));
            }
            tx.run::<EndApprovalKey>((phone,)).await?;
            let values = (
                key.thumbprint.as_str(),
                key.public.as_slice(),
                phone,
                person,
                key.enrolment.as_slice(),
            );
            tx.optional::<AddApprovalKey>(values).await?.ok_or(WRONG)?;
            Ok(())
        })
    })
    .await
}

async fn view(ctx: &mut Context, device: DeviceId) -> Result<ReplaceKeyResponse, Fault> {
    let id: RowId = row(device.to_bytes());
    let found = ctx
        .read_boxed(|rx| {
            Box::pin(async move { rx.optional::<DeviceView>((id,)).await.map_err(Fault::from) })
        })
        .await?;
    let damaged = || Fault::General(GeneralError::StoppedForSafety);
    let (
        party,
        name,
        model,
        system,
        state,
        assurance,
        basis,
        place,
        registered,
        trusted,
        used,
        key,
    ) = found.ok_or_else(damaged)?;
    let personal =
        |text: Option<String>| -> PersonalText { Personal::new(text.unwrap_or_default()) };
    let device = IdentityDevice {
        id: device,
        party_id: PartyId::from_bytes(*party.as_bytes()).map_err(|_| damaged())?,
        name: personal(name),
        model: personal(model),
        system: personal(system),
        state: IdentityDeviceState::of(&state).ok_or_else(damaged)?,
        removed_reason: None,
        assurance: assurance
            .and_then(|level| usize::try_from(level).ok())
            .and_then(|level| IdentityAssurance::ALL.get(level).copied())
            .unwrap_or(IdentityAssurance::Al0),
        trust_basis: basis
            .iter()
            .filter_map(|kind| IdentityProofKind::of(kind))
            .collect(),
        can_confirm: state == "trusted",
        has_approval_key: key,
        current: true,
        last_place: place.map(Personal::new),
        registered_at: registered.0,
        trusted_at: trusted.map(|At(at)| at),
        last_used_at: used.map(|At(at)| at),
        removed_at: None,
    };
    Ok(ReplaceKeyResponse { device })
}

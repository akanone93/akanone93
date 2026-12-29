// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A new approval key of a trusted phone, after its fingers or faces changed (identity.md §4.4).

use kit_contract::{Admitted, Halt};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{DeviceId, PartyId, SessionId};
use proofs::{Line, PersonKey, PhoneAdd, Reference, RowKey, RowValue, Word};

use crate::confirm::{Sent, content_of, enrolled};
use crate::devices::view;
use crate::enrolment::enrolment_of;
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddApprovalKey, EndApprovalKey, FindSession, LockAccess};
use crate::queries::{LockDevice, SetPhoneGuardState, UsableKeys};
use crate::secrets::{base64, hex};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{IdentityError, ReplaceKeyRequest, ReplaceKeyResponse, op};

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
        self.may_give(ctx, (Some(caller.party), None), Gives::Access)
            .await?;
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
        store(&self.boundaries, ctx, caller.party, &key).await?;
        let of = (caller.party, device);
        self.hand_over(ctx, of, &key.enrolment).await?;
        let device = view(ctx, device, Some(device)).await?;
        Ok(ReplaceKeyResponse { device })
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
        if hex(proofs::Hash::of(sent.content.as_bytes()).as_bytes()) != caller.content {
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

    /// The guard enters the keys or refuses them; without an answer they stay unusable.
    pub(crate) async fn hand_over(
        &self,
        ctx: &mut Context,
        (party, device): (PartyId, DeviceId),
        enrolment: &[u8],
    ) -> Result<(), Fault> {
        let Some(given) = enrolment_of(ctx, device, enrolment).await? else {
            return Ok(());
        };
        self.boundaries.step_boundary(Boundary::new(
            "identity.keys",
            "hand_over 2",
            Moment::BeforeSending,
        ));
        let answer = self.outside.register_key(party, device, &given).await;
        let Some(entered) = answer else {
            return Ok(());
        };
        let state = if entered { "entered" } else { "refused" };
        let id = row(device.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.keys",
            "hand_over 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(CAUSE, |tx| {
            Box::pin(async move {
                tx.run::<SetPhoneGuardState>((id, state)).await?;
                tell(tx).await?;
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

/// Ends the approval key before and adds the new one, or changes nothing.
async fn store(
    bounds: &Boundaries,
    ctx: &mut Context,
    party: PartyId,
    key: &NewKey,
) -> Result<(), Fault> {
    let person = row(party.to_bytes());
    let phone = row(key.device.to_bytes());
    bounds.step_boundary(Boundary::new(
        "identity.keys",
        "store 1",
        Moment::BeforeChange,
    ));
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
            tell(tx).await?;
            Ok(())
        })
    })
    .await
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The change of the PIN: the new one twice and the present one, each signed by the phone key.
//! Afterwards every other session of the person ends (`IDN-009`). This module sees no digit.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Admitted, Call, Halt, Module, PersonalText, Principal, Token, UuidText};
use kit_db::Cause;
use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;
use pin::{PinApi, PinEntries, PinEnvelope, PinMaker, PinPhone, SetPinRequest};
use proofs::{SignedBytes, Word};

use crate::complete::{Phone, uuid};
use crate::module::{Fault, Outside, SignIn, row};
use crate::once::Intention;
use crate::queries::NotePinChange;
use crate::queries::{AddSignal, EndSessions, FindSession, LiveSessions, LockAccessAlone};
use crate::secrets::base64;
use crate::session::{Asking, Need};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{ChangePinRequest, ChangePinResponse, IdentityError, IdentitySealedPin, op};

const WRONG: Fault = Fault::Refused(IdentityError::ProofInvalid);

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.ChangePin`. A repeat of the request gets the same answer of the PIN service
    /// and ends the other sessions again.
    ///
    /// # Errors
    /// `WLT-1365` for an envelope that the phone did not sign, those of the PIN service, and
    /// those of the own session.
    pub async fn change_pin(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ChangePin>,
        request: ChangePinRequest,
    ) -> Result<ChangePinResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let intention = self.intention(admitted, &request);
        let intention = intention.map_err(|fault| fault.halt(asking.session))?;
        let of = (&asking, admitted.deadline(), &intention);
        let done = self.new_pin(ctx, of, &request).await;
        done.map_err(|fault| fault.halt(asking.session))
    }

    async fn new_pin(
        &self,
        ctx: &mut Context,
        (asking, deadline, intention): (&Asking, Instant, &Intention),
        request: &ChangePinRequest,
    ) -> Result<ChangePinResponse, Fault> {
        let operation = "identity.ChangePin";
        let held = self.standing(ctx, asking, (Need::Use, operation)).await?;
        let who = (Some(asking.party), None);
        self.may_give(ctx, who, Gives::NamedNewMeans).await?;
        self.open_access(ctx, asking.party).await?;
        let person = row(asking.party.to_bytes());
        let phone = self.phone(ctx, (Some(person), Some(held.device))).await?;
        let entries = PinEntries {
            first: self.signed(&phone, &request.entries.first)?,
            second: self.signed(&phone, &request.entries.second)?,
            present: Some(self.signed(&phone, &request.present)?),
            first_maker: maker(&phone)?,
            second_maker: maker(&phone)?,
            present_maker: Some(maker(&phone)?),
        };
        let caller = Principal::module(self.trust.cell, Module::Identity, operation)
            .ok_or_else(Fault::damaged)?;
        let session = asking.session.to_bytes();
        let present = request.present.envelope.as_str().as_bytes();
        let key: UuidText = uuid(&self.secrets.hash("pin-change", &[&session, present]))
            .ok_or_else(Fault::damaged)?;
        let call = Call::new(caller, deadline).with_key(key);
        let admitted = Admitted::<pin::op::SetPin>::check(&call)?;
        let set = SetPinRequest {
            party_id: asking.party,
            entries,
            approval_id: None,
            proofs: Vec::new(),
            birth_date: None::<PersonalText>,
            phone: None,
        };
        match self.pin.set_pin(&mut (), &admitted, set).await {
            Ok(answer) => {
                let answer = ChangePinResponse {
                    pin_set_at: answer.pin_set_at,
                };
                let kept = self.kept(intention, &answer);
                let ends = Some((intention, kept.as_deref()));
                self.after_pin(ctx, asking, ends).await?;
                Ok(answer)
            }
            Err(halt) => {
                // Not known whether the PIN stands: ending sessions is the safe side.
                if matches!(halt, Halt::Unknown(_)) {
                    self.after_pin(ctx, asking, None).await?;
                }
                let halted = halt.pass();
                let envelope = request.present.envelope.as_str();
                let of = (asking.party, asking.device);
                self.pin_refused(ctx, of, envelope, &halted).await?;
                Err(Fault::Below(halted))
            }
        }
    }

    /// The envelope, after the signature of the phone key over it was checked.
    fn signed(&self, phone: &Phone, sealed: &IdentitySealedPin) -> Result<PinEnvelope, Fault> {
        let text = |value: &str| {
            let bytes = base64(value).ok_or(WRONG)?;
            String::from_utf8(bytes).map_err(|_| WRONG)
        };
        let content = text(sealed.content.as_str())?;
        let shown = text(sealed.shown.as_str())?;
        let signature = sealed.signature.as_ref().ok_or(WRONG)?;
        let signature = base64(signature.as_str()).ok_or(WRONG)?;
        let cell = proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| WRONG)?;
        let signed = SignedBytes::new(&cell, content.as_bytes(), shown.as_bytes());
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &phone.public)
            .verify(signed.as_bytes(), &signature)
            .map_err(|_| WRONG)?;
        Ok(PinEnvelope {
            envelope: sealed.envelope.clone(),
            content: sealed.content.clone(),
            shown: sealed.shown.clone(),
        })
    }

    async fn after_pin(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        ends: Option<(&Intention, Option<&[u8]>)>,
    ) -> Result<(), Fault> {
        let (person, own) = (row(asking.party.to_bytes()), row(asking.session.to_bytes()));
        self.boundaries.step_boundary(Boundary::new(
            "identity.pinchange",
            "after_pin 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.ChangePin"), |tx| {
            Box::pin(async move {
                tx.lock::<LockAccessAlone>(&[person]).await?;
                let mut others = tx.all::<LiveSessions>((person,)).await?;
                others.retain(|(id,)| *id != own);
                let others: Vec<_> = others.into_iter().map(|(id,)| id).collect();
                tx.run::<EndSessions>((&others, "pin_changed")).await?;
                tx.run::<NotePinChange>((person,)).await?;
                let device = tx.optional::<FindSession>((own,)).await?;
                let device = device.and_then(|found| found.2);
                tx.run::<AddSignal>(("pin_changed", person, Some(own), device, None))
                    .await?;
                tell(tx).await?;
                if let Some((intention, answer)) = ends {
                    intention.ends_with(tx, answer).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

fn maker(phone: &Phone) -> Result<PinMaker, Fault> {
    Ok(PinMaker::Phone(PinPhone {
        device_id: phone.device,
        phone_key: Token::parse(&phone.thumbprint).map_err(|_| Fault::damaged())?,
    }))
}

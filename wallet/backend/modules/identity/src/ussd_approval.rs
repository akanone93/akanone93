// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The PIN of an approval on USSD (`IDN-113`). The content is the one that the acting part has
//! made itself; the PIN counts only if the gateway showed exactly that, on the line that the
//! person has dialled, and the PIN service says so.

use kit_contract::{Admitted, Call, Module, Principal};
use kit_db::Context;
use kit_ids::Instant;
use pin::{PinApi, PinMaker, PinPurpose};
use proofs::{ActCode, PinChannel, SignedBytes, Word};

use crate::complete::uuid;
use crate::confirm::checked_pin;
use crate::module::{Fault, Outside, SignIn, row};
use crate::proof::{Proof, pin_purpose};
use crate::queries::UssdLine;
use crate::secrets::base64;
use crate::verify::{Claim, Stop};
use crate::{IdentityMethod, IdentitySealedPin};

/// The acts that proofs §2.1 does not allow on USSD.
const fn shown_on_ussd(act: ActCode) -> bool {
    !matches!(
        act,
        ActCode::PaymentFile
            | ActCode::Mandate
            | ActCode::Document
            | ActCode::CardOnline
            | ActCode::PayoutNow
            | ActCode::PhoneAdd
    )
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// Checks a PIN that was typed on USSD for the content of this claim.
    pub(crate) async fn typed(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        claim: &Claim,
        sealed: &IdentitySealedPin,
    ) -> Result<Proof, Stop> {
        // A phone on USSD has no key, and nobody answers a question there.
        let answering = claim.operation == "identity.AnswerApproval";
        if answering || sealed.signature.is_some() || sealed.to_name.is_some() {
            return Err(Stop::Wrong("method"));
        }
        let act = claim.content.act();
        let purpose = pin_purpose(act)?;
        if !shown_on_ussd(act) || purpose != PinPurpose::Approve {
            return Err(Stop::Wrong("content"));
        }
        if !crate::factors::permits(self.settings.factors_forbidden, "pin") {
            return Err(Stop::Wrong("method"));
        }
        let text = |value: &str| base64(value).and_then(|bytes| String::from_utf8(bytes).ok());
        let content = text(sealed.content.as_str()).filter(|content| *content == claim.text);
        let content = content.ok_or(Stop::Wrong("content"))?;
        let shown = text(sealed.shown.as_str()).ok_or(Stop::Wrong("evidence"))?;
        self.release(&shown)?;
        let line = self.dialled_line(ctx, claim).await?;
        self.typed_on(sealed, &line)?;
        let proof = self.ask_typed(ctx, deadline, claim, sealed, &line).await?;
        let cell =
            proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| Fault::damaged())?;
        let signed = SignedBytes::new(&cell, content.as_bytes(), shown.as_bytes());
        self.typed_said(&proof, claim, &line, (&cell, &signed))?;
        Ok(Proof {
            device: None,
            key: None,
            method: IdentityMethod::Pin,
            bytes: [content, shown, proof].join("\n").into_bytes(),
        })
    }

    /// The ID of the operator's session that the person has dialled and that runs now.
    async fn dialled_line(&self, ctx: &mut Context, claim: &Claim) -> Result<String, Stop> {
        let person = row(claim.party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<UssdLine>((person,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        found.and_then(|(key,)| key).ok_or(Stop::Wrong("session"))
    }

    /// The gateway has seen this envelope typed on that line.
    fn typed_on(&self, sealed: &IdentitySealedPin, line: &str) -> Result<(), Stop> {
        let wrong = || Stop::Wrong("evidence");
        let statement = sealed.ussd_input.as_ref().ok_or_else(wrong)?;
        let envelope = base64(sealed.envelope.as_str()).ok_or_else(wrong)?;
        let line = proofs::Text::read(line).map_err(|_| Fault::damaged())?;
        let said = self.seen(statement).map_err(|_| wrong())?;
        said.proves_secret(&line, &envelope).map_err(|_| wrong())
    }

    async fn ask_typed(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        claim: &Claim,
        sealed: &IdentitySealedPin,
        line: &str,
    ) -> Result<String, Stop> {
        let operation = "identity.VerifyApproval";
        let caller = Principal::module(self.trust.cell, Module::Identity, operation)
            .ok_or_else(Fault::damaged)?;
        // The same envelope for the same content gets the stored answer of the PIN service.
        let envelope = sealed.envelope.as_str().as_bytes();
        let parts: [&[u8]; 3] = [line.as_bytes(), &claim.hash, envelope];
        let key = uuid(&self.secrets.hash("pin", &parts)).ok_or_else(Fault::damaged)?;
        let call = Call::new(caller, deadline).with_key(key);
        let admitted = Admitted::<pin::op::CheckPin>::check(&call).map_err(Fault::from)?;
        let request = pin::CheckPinRequest {
            party_id: claim.party,
            purpose: PinPurpose::Approve,
            maker: PinMaker::UssdInput(sealed.ussd_input.clone().ok_or(Stop::Wrong("evidence"))?),
            envelope: pin::PinEnvelope {
                envelope: sealed.envelope.clone(),
                content: sealed.content.clone(),
                shown: sealed.shown.clone(),
            },
            approval_id: None,
            proofs: Vec::new(),
        };
        let answer = match self.pin.check_pin(&mut (), &admitted, request).await {
            Ok(answer) => answer,
            Err(halt) => {
                let halted = halt.pass();
                let envelope = sealed.envelope.as_str();
                let of = (claim.party, None);
                self.pin_refused(ctx, of, envelope, &halted).await?;
                return Err(Fault::Below(halted).into());
            }
        };
        let proof = base64(answer.pin_proof.as_str())
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or(Stop::Wrong("pin_proof"))?;
        Ok(proof)
    }

    /// The statement of the PIN service is for this person, an approval typed on that line and
    /// exactly these bytes.
    fn typed_said(
        &self,
        proof: &str,
        claim: &Claim,
        line: &str,
        (cell, signed): (&proofs::CellId, &SignedBytes),
    ) -> Result<(), Stop> {
        let wrong = || Stop::Wrong("pin_proof");
        let checked = checked_pin(proof, &self.trust, cell, self.proof_time()?);
        let checked = checked.map_err(|_| wrong())?;
        let said = checked.body();
        let fits = checked.common().cell == *cell
            && Word::write(&said.subject) == claim.party.to_string()
            && said.purpose == claim.content.act().purpose()
            && said.channel == PinChannel::Ussd
            && Word::write(&said.device) == line
            && said.signed_hash == signed.hash();
        if fits { Ok(()) } else { Err(wrong()) }
    }
}

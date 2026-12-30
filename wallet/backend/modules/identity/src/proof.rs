// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The checks of one proof of a person: signature, PIN proof, release and phone (`PRF-004`,
//! `PRF-015`, `PRF-020`).

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_db::{Context, RowId};
use kit_ids::{DeviceId, Instant, PartyId};
use pin::{PinApi, PinPurpose};
use proofs::{ActCode, PinChannel, Shown, SignedBytes, Word};

use crate::complete::{Case, Phone};
use crate::confirm::{Sent, checked_pin, enrolled};
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{ProofsOf, SignerPhone, TrustedPhones, UsableKeys};
use crate::secrets::base64;
use crate::verify::{Claim, Stop};
use crate::{IdentityConfirmation, IdentityMethod, IdentitySealedPin};
use kit_errors::GeneralError;

/// The purpose under which the PIN service is asked for this act.
pub(crate) fn pin_purpose(act: ActCode) -> Result<PinPurpose, Fault> {
    PinPurpose::of(&Word::write(&act.purpose())).ok_or_else(Fault::damaged)
}

/// One proof that has passed every check.
pub(crate) struct Proof {
    /// The phone; none for a PIN that was typed on USSD.
    pub(crate) device: Option<RowId>,
    /// The key that signed; none for a PIN, so that two PIN proofs are one proof.
    pub(crate) key: Option<String>,
    pub(crate) method: IdentityMethod,
    pub(crate) bytes: Vec<u8>,
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    pub(crate) fn proof_time(&self) -> Result<proofs::Instant, Fault> {
        u64::try_from(self.clock.now().unix_millis())
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or_else(Fault::damaged)
    }

    pub(crate) async fn proof(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        claim: &Claim,
        confirmation: &IdentityConfirmation,
    ) -> Result<Proof, Stop> {
        let sent = match confirmation {
            IdentityConfirmation::Evidence(evidence) => {
                let bytes = base64(evidence.as_str()).ok_or(Stop::Wrong("evidence"))?;
                Sent::read(&bytes).map_err(|_| Stop::Wrong("evidence"))?
            }
            IdentityConfirmation::SealedPin(sealed) if sealed.ussd_input.is_some() => {
                return self.typed(ctx, deadline, claim, sealed).await;
            }
            IdentityConfirmation::SealedPin(sealed) => {
                self.sealed(ctx, deadline, claim, sealed).await?
            }
        };
        self.checked(ctx, claim, &sent).await
    }

    /// The phone whose key has signed the envelope; then only the PIN service is asked.
    async fn sealed(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        claim: &Claim,
        sealed: &IdentitySealedPin,
    ) -> Result<Sent, Stop> {
        let text = |value: &str| base64(value).and_then(|bytes| String::from_utf8(bytes).ok());
        let content = text(sealed.content.as_str()).filter(|content| *content == claim.text);
        let content = content.ok_or(Stop::Wrong("content"))?;
        let shown = text(sealed.shown.as_str()).ok_or(Stop::Wrong("evidence"))?;
        self.release(&shown)?;
        let signature = sealed.signature.as_ref();
        let signature = signature
            .and_then(|signature| base64(signature.as_str()))
            .ok_or(Stop::Wrong("signature"))?;
        let cell =
            proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| Fault::damaged())?;
        let signed = SignedBytes::new(&cell, content.as_bytes(), shown.as_bytes());
        let phone = self
            .signing_phone(ctx, claim.party, signed.as_bytes(), &signature)
            .await?;
        let case = Case {
            content: claim.content.clone(),
            purpose: pin_purpose(claim.content.act())?,
            proofs: Vec::new(),
            recovery: None,
        };
        let mut id = [0_u8; 16];
        for (to, from) in id.iter_mut().zip(claim.hash) {
            *to = from;
        }
        let step = (id, "identity.VerifyApproval");
        Ok(self
            .with_pin(ctx, deadline, step, case, (&phone, sealed))
            .await?)
    }

    pub(crate) async fn signing_phone(
        &self,
        ctx: &mut Context,
        party: PartyId,
        signed: &[u8],
        signature: &[u8],
    ) -> Result<Phone, Stop> {
        let person = row(party.to_bytes());
        let phones = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let mut phones = Vec::new();
                    // A person has at most five phones: one reading each.
                    for (id,) in rx.all::<TrustedPhones>((person,)).await? {
                        phones.push((id, rx.all::<UsableKeys>((id,)).await?));
                    }
                    Ok::<_, Fault>(phones)
                })
            })
            .await?;
        for (id, keys) in phones {
            let Some((_, public, thumbprint)) = keys.into_iter().find(|(kind, ..)| kind == "phone")
            else {
                continue;
            };
            let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public);
            if key.verify(signed, signature).is_ok() {
                let person = enrolled(&party.to_string(), &[])?;
                return Ok(Phone {
                    person,
                    party,
                    device: DeviceId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?,
                    public,
                    thumbprint,
                });
            }
        }
        Err(Stop::Wrong("signature"))
    }

    pub(crate) fn release(&self, shown: &str) -> Result<(), Stop> {
        let shown = Shown::read(shown.as_bytes()).map_err(|_| Stop::Wrong("release"))?;
        let approved = self.trust.releases.iter().any(|release| {
            release.digest == shown.release && release.languages.contains(&shown.language)
        });
        if approved {
            Ok(())
        } else {
            Err(Stop::Wrong("release"))
        }
    }

    /// The checks of `proofs::Evidence::verify`, against the bytes of the acting part: that
    /// function takes the typed facts, which only the acting part has.
    async fn checked(&self, ctx: &mut Context, claim: &Claim, sent: &Sent) -> Result<Proof, Stop> {
        if sent.content != claim.text {
            return Err(Stop::Wrong("content"));
        }
        self.release(&sent.shown)?;
        let cell =
            proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| Fault::damaged())?;
        let signed = SignedBytes::new(&cell, sent.content.as_bytes(), sent.shown.as_bytes());
        if sent.challenge != Some(signed.challenge()) {
            return Err(Stop::Wrong("challenge"));
        }
        let (device, keys, shared) = self.signer_of(ctx, claim.party, sent).await?;
        let holder = enrolled(&claim.party.to_string(), &keys)?;
        let pin = sent.pin_proof.is_some();
        let enrolled_key = if pin {
            holder.phone_key.as_ref()
        } else {
            holder.approval_key.as_ref()
        };
        let public = keys
            .iter()
            .find(|(kind, ..)| kind == if pin { "phone" } else { "approval" });
        let (Some(enrolled_key), Some((_, public, _))) = (enrolled_key, public) else {
            return Err(Stop::Wrong("key"));
        };
        if enrolled_key.thumbprint() != sent.key {
            return Err(Stop::Wrong("key"));
        }
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public)
            .verify(signed.as_bytes(), sent.signature.as_bytes())
            .map_err(|_| Stop::Wrong("signature"))?;
        let purpose = claim.content.act().purpose();
        if sent.pin_proof.is_some() {
            self.pin_said(sent, &holder.person, purpose, (&cell, &signed))?;
        } else if purpose == proofs::PinPurpose::Change || shared {
            return Err(Stop::Wrong("method"));
        }
        let way = if pin { "pin" } else { "device" };
        if !crate::factors::permits(self.settings.factors_forbidden, way) {
            return Err(Stop::Wrong("method"));
        }
        Ok(Proof {
            device: Some(device),
            key: (!pin).then(|| Word::write(&sent.key)),
            method: if pin {
                IdentityMethod::Pin
            } else {
                IdentityMethod::ApprovalKey
            },
            bytes: sent.write().ok_or_else(Fault::damaged)?,
        })
    }

    /// The proofs that other phones have given, checked again as they stand now.
    pub(crate) async fn stored_proofs(
        &self,
        ctx: &mut Context,
        id: RowId,
        claim: &Claim,
    ) -> Result<Vec<Proof>, Stop> {
        let stored = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<ProofsOf>((id,)).await.map_err(Fault::from) })
            })
            .await?;
        let mut proofs = Vec::new();
        for (device, sealed) in stored {
            let bytes = self
                .open_for_person(claim.party, id, &sealed)
                .ok_or_else(Fault::damaged)?;
            let sent = Sent::read(&bytes)?;
            let mut proof = self.checked(ctx, claim, &sent).await?;
            if proof.device != Some(device) {
                return Err(Stop::Fault(Fault::damaged()));
            }
            if proof.key.is_some() {
                proof.method = IdentityMethod::OtherPhone;
            }
            proofs.push(proof);
        }
        Ok(proofs)
    }

    /// The phone whose key is named: trusted, entered at the guard and the one that is said.
    /// The last value says that the phone serves other persons too, so that a finger on it
    /// says nothing.
    async fn signer_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
        sent: &Sent,
    ) -> Result<(RowId, Vec<(String, Vec<u8>, String)>, bool), Stop> {
        let person = row(party.to_bytes());
        let thumbprint = Word::write(&sent.key);
        let found = ctx
            .read_boxed(|rx| {
                let thumbprint = thumbprint.as_str();
                Box::pin(async move {
                    let values = (thumbprint, person);
                    let Some((id, may, shared, limited)) =
                        rx.optional::<SignerPhone>(values).await?
                    else {
                        return Ok::<_, Fault>(None);
                    };
                    let keys = rx.all::<UsableKeys>((id,)).await?;
                    Ok(Some((id, may, shared, limited, keys)))
                })
            })
            .await?;
        let (device, may, shared, limited, keys) = found.ok_or(Stop::Wrong("key"))?;
        // The phone says why it confirms nothing, with the ways out (`IDN-043`).
        if limited {
            return Err(Fault::General(GeneralError::AssuranceTooLow).into());
        }
        let named = DeviceId::parse(sent.device.as_str()).map(|id| row(id.to_bytes()));
        if !may || named.ok() != Some(device) {
            return Err(Stop::Wrong("phone"));
        }
        Ok((device, keys, shared))
    }

    /// The statement of the PIN service is for this person, purpose, phone and these bytes.
    fn pin_said(
        &self,
        sent: &Sent,
        person: &proofs::PartyId,
        purpose: proofs::PinPurpose,
        (cell, signed): (&proofs::CellId, &SignedBytes),
    ) -> Result<(), Stop> {
        let wrong = || Stop::Wrong("pin_proof");
        let proof = sent.pin_proof.as_deref().ok_or_else(wrong)?;
        let proof = checked_pin(proof, &self.trust, cell, self.proof_time()?);
        let proof = proof.map_err(|_| wrong())?;
        let said = proof.body();
        let fits = proof.common().cell == *cell
            && said.subject == *person
            && said.purpose == purpose
            && said.channel == PinChannel::App
            && said.device == sent.device
            && said.signed_hash == signed.hash();
        if fits { Ok(()) } else { Err(wrong()) }
    }
}

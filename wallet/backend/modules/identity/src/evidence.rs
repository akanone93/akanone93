// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The two sealed copies of evidence (`IDN-077`), its reading by the engine (`IDN-078`) and the
//! check of a PIN for `movement`.

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Admitted, Base64, Halt};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{DeviceId, Instant, MovementId, PartyId};
use pin::PinApi;
use proofs::{Content, SignedBytes, Word};
use rustls::crypto::aws_lc_rs::hpke::DH_KEM_P256_HKDF_SHA256_AES_256;
use rustls::crypto::hpke::{Hpke as _, HpkePublicKey};

use crate::complete::{Case, Phone};
use crate::confirm::checked_pin;
use crate::confirm::enrolled;
use crate::module::{Fault, Outside, SignIn, row};
use crate::proof::pin_purpose;
use crate::queries::{AddReading, CloseEvidence, FindAccess, OpenEvidence, UsableKeys};
use crate::secrets::{base64, to_base64};
use crate::stops::Gives;
use crate::{GetEvidenceRequest, GetEvidenceResponse, IdentityError, IdentitySealedPin, op};

const WATCH_INFO: &[u8] = b"wallet evidence 1";

/// The only purpose under which evidence is read again (`IDN-078`).
const PERMIT: &str = "permit";

impl<P, O> SignIn<P, O> {
    fn person_key(&self, party: PartyId) -> Option<RandomizedNonceKey> {
        let key = self.secrets.hash("person_copy", &[&party.to_bytes()]);
        RandomizedNonceKey::new(&AES_256_GCM, &key).ok()
    }

    /// Encrypts for one person; the result opens only with the ID of this approval.
    pub(crate) fn seal_for_person(
        &self,
        party: PartyId,
        id: RowId,
        text: &[u8],
    ) -> Option<Vec<u8>> {
        let mut sealed = text.to_vec();
        let aad = Aad::from(*id.as_bytes());
        let key = self.person_key(party)?;
        let nonce = key.seal_in_place_append_tag(aad, &mut sealed).ok()?;
        let mut out = nonce.as_ref().to_vec();
        out.append(&mut sealed);
        Some(out)
    }

    pub(crate) fn open_for_person(
        &self,
        party: PartyId,
        id: RowId,
        sealed: &[u8],
    ) -> Option<Vec<u8>> {
        let (nonce, rest) = sealed.split_at_checked(12)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut text = rest.to_vec();
        let key = self.person_key(party)?;
        let aad = Aad::from(*id.as_bytes());
        let length = key.open_in_place(nonce, aad, &mut text).ok()?.len();
        text.truncate(length);
        Some(text)
    }

    /// HPKE to the proof key of the watch: the point of the exchange, then the sealed text.
    pub(crate) fn seal_for_watch(&self, id: RowId, text: &[u8]) -> Option<Vec<u8>> {
        let public = HpkePublicKey(self.trust.watch_key.clone());
        let (point, sealed) = DH_KEM_P256_HKDF_SHA256_AES_256
            .seal(WATCH_INFO, id.as_bytes(), text, &public)
            .ok()?;
        Some([point.0, sealed].concat())
    }

    /// `identity.GetEvidence`: only under the purpose `permit`, for the movement that used the
    /// approval and has not left. Each reading is recorded. No registered purpose of `movement`
    /// has this name yet, so every call is refused until the register knows it.
    ///
    /// # Errors
    /// `WLT-0005` for everything else.
    pub async fn get_evidence(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetEvidence>,
        request: GetEvidenceRequest,
    ) -> Result<GetEvidenceResponse, Halt<IdentityError>> {
        if admitted.principal().purpose() != Some(PERMIT) {
            return Err(Halt::from(
                Fault::General(GeneralError::NotAllowed).refusal(),
            ));
        }
        let read = self.read_evidence(ctx, &request).await;
        read.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn read_evidence(
        &self,
        ctx: &mut Context,
        request: &GetEvidenceRequest,
    ) -> Result<GetEvidenceResponse, Fault> {
        let id = row(request.approval_id.to_bytes());
        let movement = row(request.movement_id.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.evidence",
            "read_evidence 1",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation("identity.GetEvidence"), |tx| {
                Box::pin(async move {
                    let found = tx.optional::<OpenEvidence>((id, movement)).await?;
                    if found.is_some() {
                        tx.run::<AddReading>((id, movement)).await?;
                    }
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        let (party, sealed) = found.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let party = PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())?;
        let text = self.open_for_person(party, id, &sealed);
        let text = text.ok_or_else(Fault::damaged)?;
        let evidence: Option<Vec<Base64>> = text.split(|b| *b == b'\n').map(to_base64).collect();
        Ok(GetEvidenceResponse {
            evidence: evidence.ok_or_else(Fault::damaged)?,
        })
    }

    /// For the events of `movement`: it has left or ended, so its evidence is read no more.
    ///
    /// # Errors
    /// Every fault of the database.
    pub async fn movement_closed(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), Halt<IdentityError>> {
        let movement = row(movement.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.evidence",
            "movement_closed 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.GetEvidence"), |tx| {
            Box::pin(async move {
                tx.run::<CloseEvidence>((movement,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(|fault| Halt::from(fault.refusal()))
    }
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// The port `PinCheck` of `movement`: passes only if the PIN service has said that the PIN
    /// of this phone of this person is right for exactly this content. `phone_key` is the
    /// thumbprint of the key that signed the pass, in hexadecimal; `envelope` and `signature`
    /// are in Base64, `content` and `shown` are the texts themselves. `signature` is that of
    /// the enrolled phone key over the signed bytes of `proofs.md` §2.2 (`PRF-015`).
    ///
    /// # Errors
    /// `WLT-0012` for a phone, key, signature or content that does not fit, before any PIN is
    /// compared, and those of the PIN service.
    pub async fn check_sealed_pin(
        &self,
        deadline: Instant,
        ctx: &mut Context,
        (party, device, phone_key): (PartyId, DeviceId, &str),
        sent: [&str; 4],
    ) -> Result<(), Halt<IdentityError>> {
        let of = (party, device, phone_key);
        let done = self.pin_of(deadline, ctx, of, sent);
        done.await.map_err(|fault| match fault {
            Fault::Below(halted) => halted.into(),
            other => Halt::from(other.refusal()),
        })
    }

    async fn pin_of(
        &self,
        deadline: Instant,
        ctx: &mut Context,
        (party, device, phone_key): (PartyId, DeviceId, &str),
        [envelope, content, shown, signature]: [&str; 4],
    ) -> Result<(), Fault> {
        let refused = || Fault::General(GeneralError::ApprovalRequired);
        let (person, phone) = (row(party.to_bytes()), row(device.to_bytes()));
        let (access, trusted, keys) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let access = rx.optional::<FindAccess>((person,)).await?;
                    let phones = rx.all::<crate::queries::TrustedPhones>((person,)).await?;
                    let keys = rx.all::<UsableKeys>((phone,)).await?;
                    Ok::<_, Fault>((access, phones.contains(&(phone,)), keys))
                })
            })
            .await?;
        let open = access.is_some_and(|(state, ..)| state == "open");
        let key = keys.into_iter().find(|(kind, ..)| kind == "phone");
        let (_, public, thumbprint) = key.filter(|_| open && trusted).ok_or_else(refused)?;
        let read = proofs::Hash::read(&thumbprint).map_err(|_| Fault::damaged())?;
        if crate::secrets::hex(read.as_bytes()) != phone_key {
            return Err(refused());
        }
        self.may_give(ctx, (Some(party), Some(phone_key)), Gives::Access)
            .await?;
        let act = Content::read(content.as_bytes()).map_err(|_| refused())?;
        if !crate::verify::of_a_part(act.act()) {
            return Err(refused());
        }
        let cell =
            proofs::CellId::read(&self.trust.cell.to_string()).map_err(|_| Fault::damaged())?;
        let signed = SignedBytes::new(&cell, content.as_bytes(), shown.as_bytes());
        let signature = base64(signature).ok_or_else(refused)?;
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public)
            .verify(signed.as_bytes(), &signature)
            .map_err(|_| refused())?;
        let encoded = |text: &str| to_base64(text.as_bytes()).ok_or_else(refused);
        let sealed = IdentitySealedPin {
            envelope: base64(envelope)
                .and_then(|bytes| to_base64(&bytes))
                .ok_or_else(refused)?,
            content: encoded(content)?,
            shown: encoded(shown)?,
            signature: to_base64(&signature),
            ussd_input: None,
            to_name: None,
        };
        let case = Case {
            purpose: pin_purpose(act.act())?,
            content: act,
            proofs: Vec::new(),
            recovery: None,
        };
        let phone = Phone {
            person: enrolled(&party.to_string(), &[])?,
            party,
            device,
            public,
            thumbprint,
        };
        let mut id = [0_u8; 16];
        for (to, from) in id.iter_mut().zip(crate::verify::sha256(content.as_bytes())) {
            *to = from;
        }
        let step = (id, "identity.VerifyApproval");
        let proof = self
            .check_pin(ctx, deadline, step, case, (&phone, &sealed))
            .await?;
        let now = u64::try_from(self.clock.now().unix_millis())
            .ok()
            .and_then(|millis| proofs::Instant::from_millis(millis).ok())
            .ok_or_else(Fault::damaged)?;
        let proof = checked_pin(&proof, &self.trust, &cell, now).map_err(|_| refused())?;
        let said = proof.body();
        let fits = Word::write(&said.subject) == party.to_string()
            && said.device.as_str() == device.to_string()
            && said.signed_hash == signed.hash();
        if fits { Ok(()) } else { Err(refused()) }
    }
}

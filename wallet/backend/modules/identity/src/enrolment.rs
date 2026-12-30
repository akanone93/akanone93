// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `guard.RegisterKey` is given: the keys of a phone and the enrolment that names them,
//! confirmed with the PIN (guard.md, `GuardServiceRegisterKeyRequest`).

use kit_contract::{Base64, PersonalText};
use kit_db::Context;
use kit_ids::DeviceId;
use proofs::Word as _;

use crate::confirm::Sent;
use crate::module::{Fault, row};
use crate::queries::EnrolmentKeys;
use crate::secrets::to_base64;

/// The keys and the confirmation of one enrolment. It has no `Debug`: the content and the
/// statement of the PIN service go to the guard only.
#[derive(Clone)]
pub struct KeyEnrolment {
    /// The public key that proves the phone.
    pub phone_key: Base64,
    /// The public key that signs after finger or face; a phone may have none.
    pub approval_key: Option<Base64>,
    /// The exact content that was confirmed.
    pub content: PersonalText,
    /// The bytes that name release, language and lines shown.
    pub shown: Base64,
    /// The 32 bytes that tie the signature to cell and purpose.
    pub challenge: Base64,
    /// The signature over the signed bytes.
    pub signature: Base64,
    /// Thumbprint of the key that signed.
    pub key: String,
    /// The device as the confirmation names it.
    pub device: String,
    /// The statement of the PIN service; absent if the confirmation was not with the PIN.
    pub pin_proof: Option<Base64>,
}

/// The request of these keys and this stored enrolment; nothing for one that cannot be read.
fn given(stored: &[u8], phone: &[u8], approval: Option<&[u8]>) -> Option<KeyEnrolment> {
    let sent = Sent::read(stored).ok()?;
    let approval = match approval {
        Some(key) => Some(to_base64(key)?),
        None => None,
    };
    let pin_proof = match &sent.pin_proof {
        Some(proof) => Some(to_base64(proof.as_bytes())?),
        None => None,
    };
    Some(KeyEnrolment {
        phone_key: to_base64(phone)?,
        approval_key: approval,
        shown: to_base64(sent.shown.as_bytes())?,
        challenge: to_base64(sent.challenge?.as_bytes())?,
        signature: to_base64(sent.signature.as_bytes())?,
        key: sent.key.write(),
        device: sent.device.as_str().to_owned(),
        content: PersonalText::new(sent.content),
        pin_proof,
    })
}

/// The enrolment of the phone with the keys that it still has; nothing once its phone key has
/// ended or was refused.
pub(crate) async fn enrolment_of(
    ctx: &mut Context,
    device: DeviceId,
    stored: &[u8],
) -> Result<Option<KeyEnrolment>, Fault> {
    let id = row(device.to_bytes());
    let keys = ctx
        .read_boxed(|rx| {
            Box::pin(async move { rx.all::<EnrolmentKeys>((id,)).await.map_err(Fault::from) })
        })
        .await?;
    let public = |kind: &str| {
        let found = keys.iter().find(|(found, ..)| found == kind);
        found.map(|(_, public, _)| public.as_slice())
    };
    let Some(phone) = public("phone") else {
        return Ok(None);
    };
    let given = given(stored, phone, public("approval"));
    given.map(Some).ok_or_else(Fault::damaged)
}

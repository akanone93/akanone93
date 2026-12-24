// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The evidence of a person as it travels inside a statement.

use alloc::string::String;

use crate::members::{INSIDE, Members as _};
use crate::words::{Hash, Text, Word};
use crate::{Object, Refusal, base64url};

/// The longest accepted form, in bytes. The statement around it is shorter than that.
const MAX_BYTES: usize = 8 * 1024;

codes! {
    /// How a person has confirmed on a phone.
    pub enum SentMethod {
        /// With finger or face; the approval key has signed.
        Signature = "signature",
        /// With the PIN; the phone key has signed.
        Pin = "pin",
    }
}

/// The signature of a key of a phone, 64 bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PhoneSignature([u8; 64]);

impl PhoneSignature {
    /// The 64 bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

impl From<[u8; 64]> for PhoneSignature {
    fn from(bytes: [u8; 64]) -> Self {
        Self(bytes)
    }
}

impl Word for PhoneSignature {
    fn guess(text: &str) -> Option<Self> {
        base64url::decode(text)?.try_into().ok().map(Self)
    }

    fn write(&self) -> String {
        base64url::encode(&self.0)
    }
}

members! {
    /// The evidence of a confirmation on a phone, one text in canonical form with the members of
    /// the contract. Nothing in it is checked: the receiver makes an [`Evidence`](crate::Evidence)
    /// of it and checks that. Evidence from USSD has no key and is refused here.
    pub struct SentEvidence {
        /// How the person has confirmed.
        "method" method: SentMethod,
        /// The exact bytes that were confirmed.
        "content" content: Text,
        /// The exact bytes of what was shown.
        "shown" shown: Text,
        /// The challenge that the phone has computed.
        "challenge" challenge: Hash,
        /// ES256 over the signed bytes.
        "signature" signature: PhoneSignature,
        /// Thumbprint of the key that has signed.
        "key" key: Hash,
        /// The device.
        "device" device: Text,
        /// The statement of the PIN service; with the method `pin` and only there.
        "pin_proof" pin_proof: Option<Text>,
    }
}

impl SentEvidence {
    fn fits(&self) -> Result<(), Refusal> {
        if self.pin_proof.is_some() == (self.method == SentMethod::Pin) {
            Ok(())
        } else {
            Err(Refusal::Content)
        }
    }

    pub(crate) fn to_text(&self) -> Result<String, Refusal> {
        self.fits()?;
        let mut object = Object::new();
        self.put(&mut object, INSIDE)?;
        Ok(object.write())
    }

    pub(crate) fn from_text(text: &str) -> Result<Self, Refusal> {
        let mut object = Object::read(text.as_bytes(), MAX_BYTES).map_err(|_| Refusal::Content)?;
        let evidence = Self::take(&mut object, INSIDE)?;
        object.finish()?;
        evidence.fits()?;
        Ok(evidence)
    }
}

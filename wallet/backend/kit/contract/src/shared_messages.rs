// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The shared messages of `types.proto` that no other crate has as a type.

use crate::{Base64, Code, Hash, Misfit, PartContent, Rule, Token};

crate::message! {
    /// One part of a file: one call for each part, all with the same key. The operation checks
    /// it with [`FilePart::checked`].
    pub struct FilePart {
        /// Place of the part, beginning with 0.
        position: u32,
        /// The bytes of the part.
        content: PartContent,
        /// What the file is; in the first part and in no other.
        head: Option<FileHead>,
    }

    /// What the first part of a file says about the whole file.
    pub struct FileHead {
        /// Kind of file, as the operation that takes it lists them.
        kind: Code,
        /// Media type, such as `image/jpeg`.
        media_type: Code,
        /// Size of the whole file in bytes.
        size_bytes: u64,
        /// SHA-256 of the whole file.
        sha256: Hash,
    }

    /// The confirmation of one content by a person. Whoever acts on it computes the content
    /// again and checks all of it.
    pub struct Confirmation {
        /// How the person has confirmed.
        method: ConfirmationMethod,
        /// The exact bytes of the content that were confirmed.
        content: Base64,
        /// The exact bytes of release, language and digest of the lines shown.
        shown: Base64,
        /// 32 bytes that tie the signature to one cell and to this purpose.
        challenge: Base64,
        /// 64 bytes, ES256 over the signed bytes. Absent on USSD.
        signature: Option<Base64>,
        /// Thumbprint of the key that signed.
        key: Token,
        /// Device ID of the platform.
        device: Token,
        /// With the PIN: the statement of the PIN service.
        pin_proof: Option<Base64>,
    }
}

crate::codes! {
    /// How a person has confirmed.
    pub enum ConfirmationMethod {
        /// Signature of the approval key.
        Signature = "CONFIRMATION_METHOD_SIGNATURE", "signature";
        /// PIN, with a statement of the PIN service.
        Pin = "CONFIRMATION_METHOD_PIN", "pin";
    }
}

impl FilePart {
    /// The same part, if the first one and only it says what the file is.
    ///
    /// # Errors
    /// `WLT-0002` for `head`.
    pub fn checked(self) -> Result<Self, Misfit> {
        if (self.position == 0) == self.head.is_some() {
            return Ok(self);
        }
        let rule = if self.head.is_some() {
            Rule::Form
        } else {
            Rule::Missing
        };
        Err(Misfit {
            field: "head",
            rule,
        })
    }
}

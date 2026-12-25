// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a completion keeps sealed until it has ended, and the entries as they come in.

use kit_contract::Base64;
use kit_ids::DeviceId;

use crate::module::Fault;
use crate::secrets::base64;
use crate::{IdentityError, IdentityProofKind, IdentitySealedPin};

pub(crate) const WRONG: Fault = Fault::Refused(IdentityError::ProofInvalid);

/// What is kept, sealed, from the start of the completion to its end.
pub(crate) struct Kept {
    pub(crate) device: DeviceId,
    /// Thumbprint of the phone key that sealed both entries.
    pub(crate) key: String,
    /// The proofs of the set that was complete.
    pub(crate) kinds: Vec<IdentityProofKind>,
    /// Envelope, content and shown of the first and the second entry.
    pub(crate) entries: [String; 6],
    /// Envelope, content, shown and signature of the confirmation of a new phone.
    pub(crate) confirmation: Option<[String; 4]>,
}

impl Kept {
    pub(crate) fn write(&self) -> Vec<u8> {
        let kinds: Vec<_> = self.kinds.iter().map(|kind| kind.code()).collect();
        let head = [self.device.to_string(), self.key.clone(), kinds.join(",")];
        let confirmation = self.confirmation.iter().flatten();
        let lines = head.iter().chain(&self.entries).chain(confirmation);
        let lines: Vec<_> = lines.map(String::as_str).collect();
        lines.join("\n").into_bytes()
    }

    pub(crate) fn read(bytes: &[u8]) -> Result<Self, Fault> {
        let text = core::str::from_utf8(bytes).map_err(|_| Fault::damaged())?;
        let mut lines = text.split('\n').map(str::to_owned);
        let mut next = || lines.next();
        let head = |line: Option<String>| line.ok_or_else(Fault::damaged);
        let device = DeviceId::parse(&head(next())?).map_err(|_| Fault::damaged())?;
        let key = head(next())?;
        let kinds = head(next())?;
        let kinds = kinds.split(',').filter(|kind| !kind.is_empty());
        let kinds = kinds.map(|kind| IdentityProofKind::of(kind).ok_or_else(Fault::damaged));
        let kinds = kinds.collect::<Result<_, _>>()?;
        let mut entries: [String; 6] = Default::default();
        for part in &mut entries {
            *part = head(next())?;
        }
        let rest: Vec<String> = core::iter::from_fn(next).collect();
        let confirmation = match <[String; 4]>::try_from(rest) {
            Ok(parts) => Some(parts),
            Err(rest) if rest.is_empty() => None,
            Err(_) => return Err(Fault::damaged()),
        };
        Ok(Self {
            device,
            key,
            kinds,
            entries,
            confirmation,
        })
    }
}

/// The signed bytes of one entry: what it covers and what was shown.
pub(crate) struct Entry {
    pub(crate) content: String,
    pub(crate) shown: String,
    pub(crate) signature: Vec<u8>,
}

pub(crate) fn entry(sealed: &IdentitySealedPin) -> Result<Entry, Fault> {
    let bytes = |text: &Base64| base64(text.as_str()).ok_or(WRONG);
    let text = |value: &Base64| String::from_utf8(bytes(value)?).map_err(|_| WRONG);
    Ok(Entry {
        content: text(&sealed.content)?,
        shown: text(&sealed.shown)?,
        signature: bytes(sealed.signature.as_ref().ok_or(WRONG)?)?,
    })
}

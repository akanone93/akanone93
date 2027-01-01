// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the request layer of a part has checked itself beside a call and hands on to the module
//! (`ARC-087`, W-0022). None of it is ever taken from a field of a request.

use core::fmt;

use crate::{Hash, Principal};

/// One signature of a person of the staff as it came with a call. The request layer has checked
/// that those of a call sign the same content, with different credentials and nonces, that each
/// challenge is that of its content, and, before anybody counts as a signer, each signature,
/// its key, origin and rights against its own copy of the lists. A module that keeps the content
/// itself compares `digest` with what it is about to do (`PRF-008`).
#[derive(Clone, PartialEq, Eq)]
pub struct StaffSigned {
    /// The signed content in canonical form.
    pub content: Vec<u8>,
    /// The digest that the content names, of what will be done.
    pub digest: [u8; 32],
    /// The random part of the challenge.
    pub nonce: [u8; 32],
    /// ID of the key.
    pub credential: Vec<u8>,
    /// Data of the authenticator.
    pub authenticator_data: Vec<u8>,
    /// Data of the browser, with the web origin.
    pub client_data_json: Vec<u8>,
    /// The signature.
    pub signature: Vec<u8>,
}

/// Prints no value.
impl fmt::Debug for StaffSigned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StaffSigned(..)")
    }
}

/// The facts of one call.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Handed {
    browser_key: Option<Hash>,
    pub(crate) blocking_key: Option<Hash>,
    signatures: Vec<StaffSigned>,
}

/// Prints no value.
impl fmt::Debug for Handed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Handed(..)")
    }
}

impl Handed {
    pub(crate) const NOTHING: Self = Self {
        browser_key: None,
        blocking_key: None,
        signatures: Vec::new(),
    };
}

impl Principal {
    /// The same principal with the fact that the checked pass was signed by this browser key.
    #[must_use]
    pub fn signed_by_browser(mut self, thumbprint: Hash) -> Self {
        self.handed.browser_key = Some(thumbprint);
        self
    }

    /// The thumbprint of the browser key that signed the checked pass; nothing for the pass of a
    /// phone and for a call without a pass.
    #[must_use]
    pub const fn browser_key(&self) -> Option<&Hash> {
        self.handed.browser_key.as_ref()
    }

    /// The same principal with the phone key of a checked pass without a token, which the request
    /// layer takes for `identity.BlockAccess` alone. It names no person: the module finds the
    /// active phone key with this thumbprint itself, or refuses.
    #[must_use]
    pub fn holding_phone_key(mut self, thumbprint: Hash) -> Self {
        self.handed.blocking_key = Some(thumbprint);
        self
    }

    /// The thumbprint of the phone key of a pass without a token.
    #[must_use]
    pub const fn blocking_key(&self) -> Option<&Hash> {
        self.handed.blocking_key.as_ref()
    }

    /// The same principal with the two staff signatures that came with the call.
    #[must_use]
    pub fn with_staff_signatures(mut self, both: [StaffSigned; 2]) -> Self {
        self.handed.signatures = both.into();
        self
    }

    /// The two staff signatures that came with the call; empty without them.
    #[must_use]
    pub fn staff_signatures(&self) -> &[StaffSigned] {
        &self.handed.signatures
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Invitation codes: made from a secret key and the ID of the invitation, so that a repeat
//! gives the same code, and kept only as a keyed hash.

use core::fmt::Write;

use aws_lc_rs::hmac;

/// The letters of a code: none that reads like another.
const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
/// 80 bits of the code, five for each letter.
const LETTERS: u32 = 16;

/// The key of the codes. It has no printed form.
pub struct CodeKey(hmac::Key);

impl CodeKey {
    /// A key of at least 32 bytes.
    #[must_use]
    pub fn new(bytes: &[u8]) -> Option<Self> {
        (bytes.len() >= 32).then(|| Self(hmac::Key::new(hmac::HMAC_SHA256, bytes)))
    }

    fn mac(&self, label: &str, text: &str) -> hmac::Tag {
        let mut context = hmac::Context::with_key(&self.0);
        context.update(label.as_bytes());
        context.update(&[0]);
        context.update(text.as_bytes());
        context.sign()
    }

    /// The code of one invitation.
    pub(crate) fn code_of(&self, invitation: &str) -> String {
        let tag = self.mac("lending.guarantee.code", invitation);
        let mut first = [0_u8; 16];
        for (to, from) in first.iter_mut().zip(tag.as_ref()) {
            *to = *from;
        }
        let number = u128::from_be_bytes(first);
        let letter = |at: u32| {
            let index = (number >> at.saturating_mul(5)) & 31;
            let index = usize::try_from(index).unwrap_or_default();
            ALPHABET.get(index).copied().map(char::from)
        };
        (0..LETTERS).filter_map(letter).collect()
    }

    /// The form under which a code is kept.
    #[must_use]
    pub fn keeps(&self, code: &str) -> String {
        let tag = self.mac("lending.guarantee.hash", code);
        tag.as_ref().iter().fold(String::new(), |mut text, byte| {
            // Writing into a `String` does not fail.
            let _ = write!(text, "{byte:02x}");
            text
        })
    }
}

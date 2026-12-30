// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What staff sign: a short content that names the digest of what will be done.

use alloc::string::String;
use core::fmt;

use crate::members::{INSIDE, Members as _};
use crate::words::{Amount, Currency, Hash, Text};
use crate::{Instant, Object, Refusal};

/// The longest accepted content, in bytes.
const MAX_BYTES: usize = 8 * 1024;

codes! {
    /// What kind of change staff sign.
    pub enum StaffKind {
        /// An adjustment of an account.
        Adjustment = "adjustment",
        /// A batch of settlement.
        Batch = "batch",
        /// The resolution of an unknown outcome.
        Resolution = "resolution",
        /// A reversal.
        Reversal = "reversal",
        /// A version of the configuration.
        Config = "config",
        /// A rule.
        Policy = "policy",
        /// A right, a role or a key.
        Access = "access",
        /// The end of a stop.
        StopLift = "stop_lift",
        /// The rebuilding of a cell.
        Rebuild = "rebuild",
    }
}

codes! {
    /// What a change does to the protections of the cell.
    pub enum Effect {
        /// It makes them tighter.
        Tightens = "tightens",
        /// It leaves them as they are.
        Neutral = "neutral",
        /// It loosens them.
        Loosens = "loosens",
    }
}

members! {
    /// The content that staff sign. It names persons, accounts and files by their IDs only.
    pub struct StaffContent {
        /// The kind of the change.
        "kind" kind: StaffKind,
        /// The operation that will act.
        "op" op: Text,
        /// ID of the object and its version.
        "ref" reference: Text,
        /// Hash of the complete content in canonical form.
        "digest" digest: Hash,
        /// What it does to the protections.
        "effect" effect: Effect,
        /// The amount, where money is concerned; never without the currency.
        "amount" amount: Option<Amount>,
        /// The currency.
        "currency" currency: Option<Currency>,
        /// The destination; only with an amount.
        "to" to: Option<Text>,
        /// From when on the change may act.
        "not_before" not_before: Instant,
        /// From when on the signatures are void.
        "expires" expires: Instant,
    }
}

impl StaffContent {
    /// The canonical bytes.
    ///
    /// # Errors
    /// [`Refusal::Content`] if the members do not fit each other, [`Refusal::Time`] if it ends
    /// before it begins, [`Refusal::Size`] if it is longer than a reader accepts.
    pub fn write(&self) -> Result<String, Refusal> {
        self.fits()?;
        let mut object = Object::new();
        self.put(&mut object, INSIDE)?;
        let text = object.write();
        if text.len() > MAX_BYTES {
            return Err(Refusal::Size);
        }
        Ok(text)
    }

    /// Reads the canonical bytes and refuses every other form.
    ///
    /// # Errors
    /// As [`StaffContent::write`], and [`Refusal::Form`].
    pub fn read(bytes: &[u8]) -> Result<Self, Refusal> {
        let mut object = Object::read(bytes, MAX_BYTES)?;
        let content = Self::take(&mut object, INSIDE)?;
        object.finish()?;
        content.fits()?;
        Ok(content)
    }

    fn fits(&self) -> Result<(), Refusal> {
        let money = self.amount.is_some();
        if money != self.currency.is_some() || (self.to.is_some() && !money) {
            return Err(Refusal::Content);
        }
        if self.not_before >= self.expires {
            return Err(Refusal::Time);
        }
        Ok(())
    }

    /// The challenge of the ceremony with the security key. `nonce` is new for each signature.
    ///
    /// # Errors
    /// As [`StaffContent::write`].
    pub fn challenge(&self, nonce: &[u8; 32]) -> Result<Hash, Refusal> {
        let content = self.write()?;
        let parts = [b"wallet staff 1\0", nonce.as_slice(), content.as_bytes()];
        Ok(Hash::of(&parts.concat()))
    }

    /// Compares the digest with the complete content of what is about to be done.
    ///
    /// # Errors
    /// [`Refusal::Differs`] if one byte differs from what was signed.
    pub fn compare(&self, complete: &[u8]) -> Result<(), Refusal> {
        if self.digest == Hash::of(complete) {
            Ok(())
        } else {
            Err(Refusal::Differs)
        }
    }
}

/// Prints no value.
impl fmt::Debug for StaffContent {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("StaffContent(..)")
    }
}

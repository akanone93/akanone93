// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use core::fmt;

use crate::words::Word as _;

codes! {
    /// Why a statement, or a value for one, was refused. It names the check and nothing of the
    /// content, so it can stand in a log.
    pub enum Refusal {
        /// Longer than the type allows.
        Size = "size",
        /// Not a statement in the one canonical form, or a common member is missing or wrong.
        Form = "form",
        /// Another `typ` than the one asked for.
        Type = "type",
        /// Made by another part than the one expected.
        Issuer = "issuer",
        /// The key is not known, is registered for another type, part or method, or is not one that
        /// may be registered.
        Key = "key",
        /// The signature does not fit content and key.
        Signature = "signature",
        /// Not meant for this receiver.
        Audience = "audience",
        /// Made for or by another cell.
        Cell = "cell",
        /// Made for `test` and shown in `live`, or the reverse.
        Environment = "environment",
        /// Not yet valid, no longer valid, or valid for another time than the type allows.
        Time = "time",
        /// The same bytes were used before. This is no new use: the receiver returns the answer
        /// that it has stored and does nothing else.
        Repeated = "repeated",
        /// The same issuer has used this `jti` before for other bytes. The receiver reports it to
        /// the watch.
        Conflict = "conflict",
        /// The register of used statements could not say whether it was used before, or the answer
        /// belongs to another statement.
        Unsure = "unsure",
        /// A member is missing, unknown, empty or not a value of its type.
        Content = "content",
        /// A genuine stop order names a scope that this library does not know. It may stop just
        /// what the receiver is about to do, so the receiver raises an alarm and does not go on as
        /// if no order had come.
        Scope = "scope",
        /// The act cannot be confirmed on this channel.
        Channel = "channel",
        /// A person has confirmed something else than what is about to be done.
        Differs = "differs",
        /// The release is not approved, is stopped, or does not have the language.
        Release = "release",
        /// The PIN proof is missing where one is needed, or belongs to another person, purpose,
        /// channel, device or content.
        Proof = "proof",
        /// Permit, instruction and request do not fit each other.
        Permit = "permit",
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.write())
    }
}

impl core::error::Error for Refusal {}

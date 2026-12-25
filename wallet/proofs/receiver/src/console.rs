// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the acting part checks for an action of the classes `S3` and `S4` (SAF-043): an
//! approving signature that was given on the safety console, over the content that it is about
//! to act on.

use proofs::{Instant, StaffContent};

/// Checks a signature of a staff person against the part's own copy of the keys.
pub trait Assertions {
    /// The web origin for which this person has signed these bytes; nothing if the signature
    /// is not good or the person has no right.
    fn origin(&self, staff: &str, content: &[u8], signature: &[u8]) -> Option<String>;
}

/// Whether the change may act as far as the second look goes: the signed content has the digest
/// of `complete`, holds now, and at least one other person than the preparer has signed it on
/// the origin `console`.
#[must_use]
pub fn console_approved(
    content: &[u8],
    complete: &[u8],
    preparer: &str,
    approvals: &[(String, Vec<u8>)],
    console: &str,
    now: Instant,
    keys: &impl Assertions,
) -> bool {
    let Ok(signed) = StaffContent::read(content) else {
        return false;
    };
    signed.compare(complete).is_ok()
        && now >= signed.not_before
        && now < signed.expires
        && approvals.iter().any(|(staff, signature)| {
            staff != preparer && keys.origin(staff, content, signature).as_deref() == Some(console)
        })
}

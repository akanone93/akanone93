// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Hints of the phone (`TRS-075`): yes, no or unknown with the time they were taken.

use core::time::Duration;

use kit_ids::Instant;

use crate::TrustHint;

/// What a hint counts for. Absent, without a time, older than `trust.hintMaxAge` or taken
/// after now counts as `unknown`. A hint only ever makes an answer stricter: the callers
/// treat `no` and `unknown` as no reason to ask for less.
#[must_use]
pub fn counted_hint(
    value: Option<TrustHint>,
    taken_at: Option<Instant>,
    now: Instant,
    max_age: Duration,
) -> TrustHint {
    let (Some(value), Some(at)) = (value, taken_at) else {
        return TrustHint::Unknown;
    };
    let age = now.unix_millis().checked_sub(at.unix_millis());
    let fresh = age
        .and_then(|age| u64::try_from(age).ok())
        .is_some_and(|age| u128::from(age) <= max_age.as_millis());
    if fresh { value } else { TrustHint::Unknown }
}

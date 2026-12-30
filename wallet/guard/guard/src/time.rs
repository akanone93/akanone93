// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Steps on the line of time. Every function is pure: the present time is always given.

use proofs::{Date, Instant, Rhythm, Word as _};

pub(crate) const SECOND: u64 = 1000;
pub(crate) const MINUTE: u64 = 60 * SECOND;
pub(crate) const HOUR: u64 = 60 * MINUTE;
pub(crate) const DAY: u64 = 24 * HOUR;

/// The last moment that a statement can name.
const LAST: u64 = 253_402_300_799_999;

/// So many milliseconds later, at most the last moment that can be written.
pub(crate) fn after(moment: Instant, millis: u64) -> Instant {
    let later = moment.as_millis().saturating_add(millis).min(LAST);
    Instant::from_millis(later).unwrap_or(moment)
}

/// So many milliseconds earlier, at least the first moment.
pub(crate) fn before(moment: Instant, millis: u64) -> Instant {
    Instant::from_millis(moment.as_millis().saturating_sub(millis)).unwrap_or(moment)
}

/// The beginning of the piece of time of this length that holds the moment. `begins` moves the
/// beginning, for a business day that does not begin at midnight UTC.
pub(crate) fn start_of(moment: Instant, length: u64, begins: u64) -> Instant {
    let since = moment.as_millis().saturating_sub(begins);
    let past = since.checked_rem(length).unwrap_or(0);
    before(moment, past)
}

/// The day of a moment, for a business day that begins `begins` after midnight UTC.
pub(crate) fn day_of(moment: Instant, begins: u64) -> Option<Date> {
    let text = before(moment, begins).write();
    Date::read(text.get(..10)?).ok()
}

/// The period of a rhythm in which a moment lies, as one text. Two moments of the same period give
/// the same text; a payment without a fixed rhythm has none.
pub(crate) fn period(rhythm: Rhythm, moment: Instant, begins: u64) -> Option<String> {
    let date = day_of(moment, begins)?.write();
    let days = before(moment, begins).as_millis().checked_div(DAY)?;
    // 1970-01-01 was a Thursday: three days later the first week begins.
    let weeks = days.saturating_add(3).checked_div(7)?;
    match rhythm {
        Rhythm::Once => Some("once".into()),
        Rhythm::Daily => Some(date),
        Rhythm::Weekly => Some(format!("week {weeks}")),
        Rhythm::Biweekly => Some(format!("weeks {}", weeks.checked_div(2)?)),
        Rhythm::Monthly => date.get(..7).map(Into::into),
        Rhythm::Yearly => date.get(..4).map(Into::into),
        Rhythm::Any => None,
    }
}

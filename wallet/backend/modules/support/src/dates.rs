// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The date of an answer (SUP-042): business or calendar days after the day of receipt, ending
//! at the close of that day. Without a usable calendar there is no date.

use kit_ids::Instant;

use crate::Calendar;

const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;
/// The last minute of a day.
const DAY_MINUTES: u16 = 1440;
/// No deadline is longer, and no run of days off either.
const FURTHEST: u32 = 4000;

/// The close of the last of `days` days after the day of `received`; nothing where the calendar
/// cannot say.
pub(crate) fn due(
    calendar: &Calendar,
    received: Instant,
    days: u32,
    business: bool,
) -> Option<Instant> {
    if days == 0 || calendar.closes == 0 || calendar.closes > DAY_MINUTES {
        return None;
    }
    let offset = i64::from(calendar.utc_offset).checked_mul(MINUTE_MS)?;
    let mut day = received
        .unix_millis()
        .checked_add(offset)?
        .div_euclid(DAY_MS);
    let mut left = days;
    for _ in 0..FURTHEST {
        day = day.checked_add(1)?;
        // 1970-01-01 was a Thursday, the fourth day of a week that begins on Monday.
        let weekday = u8::try_from(day.checked_add(3)?.rem_euclid(7).checked_add(1)?).ok()?;
        let off = calendar.weekend.contains(&weekday) || calendar.holidays.contains(&day);
        if !business || !off {
            left = left.checked_sub(1)?;
        }
        if left == 0 {
            let closes = i64::from(calendar.closes).checked_mul(MINUTE_MS)?;
            let local = day.checked_mul(DAY_MS)?.checked_add(closes)?;
            return Instant::from_unix_millis(local.checked_sub(offset)?).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::due;
    use crate::Calendar;
    use kit_ids::Instant;

    fn calendar(holidays: &[i64]) -> Calendar {
        Calendar {
            utc_offset: 0,
            weekend: vec![6, 7],
            holidays: holidays.to_vec(),
            closes: 17 * 60,
        }
    }

    fn date(calendar: &Calendar, from: &str, days: u32, business: bool) -> String {
        let from = Instant::parse(from).unwrap();
        let date = due(calendar, from, days, business);
        date.map_or_else(String::new, |d| d.to_string())
    }

    // Verifies: SUP-042.
    // Example: SUP-042/a.
    #[test]
    fn weekends_and_a_holiday_are_not_counted() {
        // Friday 2026-12-04; Tuesday 2026-12-15 (day 20802) is a holiday.
        let friday = "2026-12-04T09:00:00.000Z";
        let calendar_ = calendar(&[20_802]);
        assert_eq!(
            date(&calendar_, friday, 10, true),
            "2026-12-21T17:00:00.000Z"
        );
        assert_eq!(
            date(&calendar(&[]), friday, 10, true),
            "2026-12-18T17:00:00.000Z"
        );
        assert_eq!(
            date(&calendar_, friday, 10, false),
            "2026-12-14T17:00:00.000Z"
        );
    }

    // Verifies: SUP-042.
    #[test]
    fn a_change_of_year_and_the_local_day_are_followed() {
        // Friday 2027-01-01 (day 20819) is a holiday.
        let holiday = calendar(&[20_819]);
        let from = "2026-12-30T10:00:00.000Z";
        assert_eq!(date(&holiday, from, 3, true), "2027-01-05T17:00:00.000Z");
        // 22:00 UTC is already the next day three hours to the east.
        let mut east = calendar(&[]);
        east.utc_offset = 180;
        let late = "2026-12-01T22:00:00.000Z";
        assert_eq!(date(&east, late, 1, true), "2026-12-03T14:00:00.000Z");
    }

    // Verifies: SUP-042.
    #[test]
    fn without_a_usable_calendar_there_is_no_date() {
        let friday = "2026-12-04T09:00:00.000Z";
        let mut none = calendar(&[]);
        none.weekend = (1..=7).collect();
        assert_eq!(date(&none, friday, 1, true), "");
        none.weekend.clear();
        none.closes = 0;
        assert_eq!(date(&none, friday, 1, false), "");
        assert_eq!(date(&calendar(&[]), friday, 0, false), "");
    }
}

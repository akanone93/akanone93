// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening hours of a team: whether it is open and when it opens next.

use crate::Team;

const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;
/// How far ahead an opening day is looked for.
const AHEAD: i64 = 62;

/// Whether the team is open at this moment and, if not, when it opens next, in milliseconds
/// since 1970.
pub(crate) fn at(team: &Team, now: i64) -> (bool, Option<i64>) {
    let offset = i64::from(team.utc_offset).saturating_mul(MINUTE_MS);
    let local = now.saturating_add(offset);
    let today = local.div_euclid(DAY_MS);
    let minute = local.rem_euclid(DAY_MS).div_euclid(MINUTE_MS);
    for ahead in 0..AHEAD {
        let day = today.saturating_add(ahead);
        // 1970-01-01 was a Thursday, the fourth day of a week that begins on Monday.
        let weekday = usize::try_from(day.saturating_add(3).rem_euclid(7)).ok();
        let hours = weekday.and_then(|d| team.week.get(d).copied().flatten());
        let Some((from, to)) = hours.filter(|_| !team.holidays.contains(&day)) else {
            continue;
        };
        let (from, to) = (i64::from(from), i64::from(to));
        if ahead == 0 && minute >= to {
            continue;
        }
        if ahead == 0 && minute >= from {
            return (true, None);
        }
        let opens = day
            .saturating_mul(DAY_MS)
            .saturating_add(from.saturating_mul(MINUTE_MS))
            .saturating_sub(offset);
        return (false, Some(opens));
    }
    (false, None)
}

/// The hours as a short text, such as `1:08:00-17:00`, with 1 for Monday.
pub(crate) fn written(team: &Team) -> String {
    let clock = |m: u16| format!("{:02}:{:02}", m / 60, m % 60);
    let days: Vec<String> = team
        .week
        .iter()
        .zip(1_u8..)
        .filter_map(|(hours, day)| {
            hours.map(|(from, to)| format!("{day}:{}-{}", clock(from), clock(to)))
        })
        .collect();
    if days.is_empty() {
        "-".to_owned()
    } else {
        days.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::at;
    use crate::Team;
    use kit_contract::Code;

    // Verifies: SUP-011.
    #[test]
    fn outside_the_hours_the_next_opening_time_is_given() {
        let day = Some((8 * 60, 17 * 60));
        let team = Team {
            code: Code::parse("general").unwrap(),
            week: [day, day, day, day, day, None, None],
            utc_offset: 180,
            holidays: vec![20_791],
        };
        // Friday 2026-12-04 (day 20791) is a holiday; Thursday 18:00 local time.
        let thursday = 20_790 * 86_400_000 + 15 * 3_600_000;
        let monday = 20_794 * 86_400_000 + 5 * 3_600_000;
        assert_eq!(at(&team, thursday), (false, Some(monday)));
        assert_eq!(at(&team, monday), (true, None));
        assert_eq!(at(&team, monday - 1), (false, Some(monday)));
    }
}

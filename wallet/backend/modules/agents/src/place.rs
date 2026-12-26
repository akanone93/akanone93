// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Where a device is: whole numbers in ten millionths of a degree, no floating point.

const SCALE: i64 = 10_000_000;

/// Reads a decimal degree; nothing for any other text or a value beyond `limit` degrees.
pub(crate) fn degrees(text: &str, limit: i64) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let plain = |t: &str| t.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() || whole.len() > 3 || part.len() > 12 || !plain(whole) || !plain(part) {
        return None;
    }
    let seven: String = part.chars().chain("0000000".chars()).take(7).collect();
    let value = whole.parse::<i64>().ok()?.checked_mul(SCALE)?;
    let value = value.checked_add(seven.parse().ok()?)?;
    (value <= limit.checked_mul(SCALE)?).then(|| value.checked_mul(sign))?
}

/// The cosine of a latitude in millionths, by the formula of Bhaskara (error below 0.2%).
pub(crate) fn cosine_millionths(latitude: i64) -> Option<i64> {
    let millis = latitude.checked_div(10_000)?;
    let square = millis.checked_mul(millis)?;
    let right: i64 = 32_400_000_000;
    let top = right.checked_sub(square.checked_mul(4)?)?;
    top.checked_mul(1_000_000)?
        .checked_div(right.checked_add(square)?)
}

/// Whether two places lie within so many metres of each other. Nothing that cannot be computed
/// is within.
pub(crate) fn within(one: (i64, i64), other: (i64, i64), metres: u32) -> bool {
    let squared = || -> Option<bool> {
        // One ten millionth of a degree of latitude is 11.132 mm.
        let north = i128::from(one.0.checked_sub(other.0)?).checked_mul(11_132)?;
        let around = i128::from(one.1.checked_sub(other.1)?).abs();
        let around = around.min(i128::from(360 * SCALE).checked_sub(around)?);
        let cosine = i128::from(cosine_millionths(one.0)?);
        let east = around
            .checked_mul(11_132)?
            .checked_mul(cosine)?
            .checked_div(1_000_000)?;
        let limit = i128::from(metres).checked_mul(1_000_000)?;
        let far = north
            .checked_mul(north)?
            .checked_add(east.checked_mul(east)?)?;
        // north and east are in micrometres.
        Some(far <= limit.checked_mul(limit)?)
    };
    squared().unwrap_or(false)
}

/// Whether the place lies inside the corners; a ray to the east crosses an odd number of edges.
pub(crate) fn inside(place: (i64, i64), corners: &[(i64, i64)]) -> bool {
    let next = corners.iter().cycle().skip(1);
    let mut within = false;
    for (a, b) in corners.iter().zip(next) {
        if (a.0 > place.0) == (b.0 > place.0) {
            continue;
        }
        let cross = || -> Option<bool> {
            let height = i128::from(b.0.checked_sub(a.0)?);
            let left = i128::from(place.1.checked_sub(a.1)?).checked_mul(height)?;
            let up = i128::from(place.0.checked_sub(a.0)?);
            let right = up.checked_mul(i128::from(b.1.checked_sub(a.1)?))?;
            Some(if height > 0 {
                left < right
            } else {
                left > right
            })
        };
        within ^= cross().unwrap_or(false);
    }
    corners.len() >= 3 && within
}

#[cfg(test)]
mod tests {
    use super::{degrees, inside, within};

    // Verifies: AGT-021, AGT-023.
    // Example: AGT-021/a.
    #[test]
    fn distance_and_area_are_exact_at_the_limit() {
        let outlet = (
            degrees("9.0100000", 90).unwrap(),
            degrees("38.76", 180).unwrap(),
        );
        // 0.000674 degrees north are 75 m, 0.000584 are 65 m; the limit is 50 m plus 20 m.
        assert!(!within((outlet.0 + 6_740, outlet.1), outlet, 70));
        assert!(within((outlet.0 + 5_840, outlet.1), outlet, 70));
        assert!(!within((outlet.0, outlet.1 + 6_840), outlet, 70));
        assert!(within((outlet.0, outlet.1 + 5_900), outlet, 70));
        let square = [(0, 0), (0, 100), (100, 100), (100, 0)];
        assert!(inside((50, 50), &square) && !inside((50, 150), &square));
        assert!(!inside((150, 50), &square) && !inside((50, 50), &square[..2]));
        for text in ["", "91", "9,0", "9.0e1", "+9", "-", ".5"] {
            assert_eq!(degrees(text, 90), None, "{text}");
        }
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Movements with the mix of `RL-1`: one in ten touches the hundred busiest accounts, and each
//! has the end that it will have.

use std::io::{self, Write};

use crate::Rng;

/// Kind and share in a thousand, by `RL-1`: internal transfers and payments through networks in
/// the relation of ten to five, and among them what goes wrong.
const KINDS: [(&str, &str, u64); 8] = [
    ("internal_transfer", "settled", 640),
    ("internal_transfer", "refused", 20),
    ("instant_out", "settled", 230),
    ("instant_out", "refused", 20),
    ("instant_out", "unknown", 10),
    ("instant_out", "returned", 30),
    ("merchant_payment", "refunded", 40),
    ("merchant_payment", "disputed", 10),
];

const BUSIEST: u64 = 100;
const DAY: u64 = 86_400;

/// A holder; the busiest ones are the first hundred.
fn holder(rng: &mut Rng, holders: u64) -> u64 {
    let among = if rng.below(10) == 0 {
        holders.min(BUSIEST)
    } else {
        holders
    };
    rng.below(among.max(1))
}

/// Writes `count` movements of these days in the order of their time, one on each line.
pub(crate) fn write(
    out: &mut dyn Write,
    rng: &mut Rng,
    [holders, count, days]: [u64; 3],
) -> io::Result<()> {
    let span = days.saturating_mul(DAY);
    let step = span.checked_div(count).unwrap_or(0).max(1);
    for index in 0..count {
        let mut at = rng.below(1_000);
        let mut found = ("internal_transfer", "settled");
        for (kind, end, share) in KINDS {
            if at < share {
                found = (kind, end);
                break;
            }
            at = at.saturating_sub(share);
        }
        let from = holder(rng, holders);
        // Nobody pays to the own wallet.
        let other = rng
            .below(holders.saturating_sub(1).max(1))
            .saturating_add(1);
        let to = from
            .saturating_add(other)
            .checked_rem(holders.max(1))
            .unwrap_or(0);
        let second = index.saturating_mul(step).saturating_add(rng.below(step));
        // Small amounts are common, large ones rare.
        let size = [500, 5_000, 50_000, 5_000_000];
        let most = usize::try_from(rng.below(4))
            .ok()
            .and_then(|at| size.get(at));
        let amount = rng.below(*most.unwrap_or(&500)).saturating_add(1);
        writeln!(
            out,
            "{{\"kind\":\"movement\",\"id\":{index},\"type\":\"{}\",\"end\":\"{}\",\
             \"from\":{from},\"to\":{to},\"minorUnits\":{amount},\"second\":{second}}}",
            found.0, found.1,
        )?;
    }
    Ok(())
}

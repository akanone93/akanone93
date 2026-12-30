// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The generator of test data (`wallet/docs/testing.md` §4.1): persons, businesses and phones
//! of the test country `XT`, the same bytes for the same version, seed and profile.

mod names;
mod rng;
mod run;

use std::io::{self, Write};

pub use names::{SCRIPTS, Script, person_name};
pub use rng::Rng;
pub use run::Run;

/// The version of the data. It changes with every change of the bytes.
pub const VERSION: u32 = 1;

/// A profile of §4.1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// Small: for development and journeys.
    Rd0,
    /// Reference data: for load, day closing and migration.
    Rd1,
}

impl Profile {
    /// The profile of this name; none for every other text.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "RD-0" => Some(Self::Rd0),
            "RD-1" => Some(Self::Rd1),
            _ => None,
        }
    }

    /// The name of §4.1.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rd0 => "RD-0",
            Self::Rd1 => "RD-1",
        }
    }

    /// Persons, agents, merchants and companies.
    #[must_use]
    pub const fn counts(self) -> [(&'static str, u64); 4] {
        let [persons, agents, merchants, companies] = match self {
            Self::Rd0 => [200, 5, 5, 2],
            Self::Rd1 => [2_000_000, 0, 0, 0],
        };
        [
            ("person", persons),
            ("agent", agents),
            ("merchant", merchants),
            ("company", companies),
        ]
    }
}

/// A mobile number of the pack of `XT`; different serials below 100,000,000 give different
/// numbers. No operator gives out a number of the country code 999.
#[must_use]
pub fn phone(seed: u64, serial: u64) -> String {
    // An odd factor that is no multiple of 5 permutes the numbers below ten to the eighth.
    let shift = Rng::new(seed).next_u64();
    let number = serial
        .wrapping_mul(48_271)
        .checked_rem(100_000_000)
        .and_then(|n| n.checked_add(shift.checked_rem(100_000_000)?))
        .and_then(|n| n.checked_rem(100_000_000))
        .unwrap_or_default();
    format!("+9995{number:08}")
}

/// The invented name of a business with a legal form.
#[must_use]
pub fn business_name(rng: &mut Rng) -> String {
    const FIRST: [&str; 8] = ["Zor", "Vel", "Quon", "Mib", "Tal", "Brix", "Nuv", "Ope"];
    const SECOND: [&str; 8] = ["ava", "etta", "imo", "ulu", "arn", "ixo", "enda", "oria"];
    const FORM: [&str; 3] = ["Company Limited", "Cooperative", "Partnership"];
    let (first, second) = (rng.pick(&FIRST), rng.pick(&SECOND));
    format!("{first}{second} {}", rng.pick(&FORM))
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Writes the data as one JSON object on each line.
///
/// # Errors
/// Refuses nothing itself; passes on a failed write.
pub fn write(out: &mut dyn Write, seed: u64, profile: Profile) -> io::Result<()> {
    writeln!(
        out,
        "{{\"generator\":{VERSION},\"seed\":{seed},\"profile\":\"{}\"}}",
        profile.name()
    )?;
    let mut rng = Rng::new(seed);
    let mut serial = 0_u64;
    for (kind, count) in profile.counts() {
        for index in 0..count {
            let name = if kind == "person" {
                person_name(&mut rng, index)
            } else {
                business_name(&mut rng)
            };
            let identity = rng.below(100_000_000);
            writeln!(
                out,
                "{{\"kind\":\"{kind}\",\"id\":{serial},\"name\":{},\"phone\":\"{}\",\
                 \"identityNumber\":\"SIM00-{identity:08}\"}}",
                quoted(&name),
                phone(seed, serial),
            )?;
            serial = serial.saturating_add(1);
        }
    }
    Ok(())
}

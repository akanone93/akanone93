// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The generator of test data (`wallet/docs/testing.md` §4.1): persons, businesses and phones
//! of the test country `XT`, the same bytes for the same version, seed and profile.

mod markers;
mod movements;
mod names;
mod rng;
mod run;
mod things;

use std::io::{self, Write};

pub use markers::{Marker, found, markers, search};
pub use names::{SCRIPTS, Script, person_name};
pub use rng::Rng;
pub use run::Run;
pub use things::{account, card, document, free_text};

/// The version of the data. It changes with every change of the bytes.
pub const VERSION: u32 = 3;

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

    /// Persons, agents, merchants, companies and partners.
    #[must_use]
    pub const fn counts(self) -> [(&'static str, u64); 5] {
        let [persons, agents, merchants, companies, partners] = match self {
            Self::Rd0 => [200, 5, 5, 2, 1],
            Self::Rd1 => [2_000_000, 0, 0, 0, 0],
        };
        [
            ("person", persons),
            ("agent", agents),
            ("merchant", merchants),
            ("company", companies),
            ("partner", partners),
        ]
    }

    /// Movements and the days over which they lie.
    #[must_use]
    pub const fn movements(self) -> [u64; 2] {
        match self {
            Self::Rd0 => [9_000, 90],
            Self::Rd1 => [300_000_000, 365],
        }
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
            _ if c.is_control() => {
                let escaped = format!("\\u{:04x}", u32::from(c));
                out.push_str(&escaped);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The duties of staff; the test compares them with the delivered roles.
pub const DUTIES: [&str; 22] = [
    "support_agent",
    "support_lead",
    "kyc_reviewer",
    "fraud_analyst",
    "aml_officer",
    "finance_operator",
    "finance_controller",
    "agent_manager",
    "merchant_manager",
    "loan_officer",
    "card_operator",
    "product_manager",
    "translator",
    "marketing",
    "compliance_officer",
    "auditor",
    "institution_admin",
    "engineer",
    "unit_head",
    "access_admin",
    "guard_admin",
    "safety_officer",
];

/// The source of one record, so that it can be made again without those before it.
fn one(seed: u64, serial: u64) -> Rng {
    Rng::new(Rng::new(seed).next_u64() ^ serial.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

/// A number in the form of an identity number, with an issuer that only the simulator knows.
fn identity_number(rng: &mut Rng) -> String {
    format!("SIM00-{:08}", rng.below(100_000_000))
}

/// The drawn document of the person with this number in the data of this seed.
#[must_use]
pub fn paper(seed: u64, index: u64) -> String {
    let mut rng = one(seed, index);
    let name = person_name(&mut rng, index);
    let identity = identity_number(&mut rng);
    document(&name, &identity, rng.below(360))
}

/// What is particular about a person: a level from 0 to 3, and every twentieth is a child with
/// the person before as guardian.
fn standing(rng: &mut Rng, index: u64, serial: u64) -> String {
    if index.checked_rem(20) == Some(19) {
        let age = rng.below(17).saturating_add(1);
        let guardian = serial.saturating_sub(1);
        return format!("\"level\":0,\"age\":{age},\"guardian\":{guardian}");
    }
    let level = index.checked_rem(4).unwrap_or(0);
    let age = rng.below(82).saturating_add(18);
    format!("\"level\":{level},\"age\":{age}")
}

/// The customer who carries the marker values of testing §4.3, so that every run on this data
/// has them in it. The secrets among the markers are typed or issued in the run, not loaded.
fn plant(out: &mut dyn Write, seed: u64, serial: u64) -> io::Result<()> {
    write!(
        out,
        "{{\"kind\":\"probe\",\"id\":{serial},\"level\":3,\"age\":41"
    )?;
    for marker in markers(seed).iter().filter(|marker| !marker.secret) {
        let key = match marker.kind {
            "identity_number" => "identityNumber",
            kind => kind,
        };
        write!(out, ",\"{key}\":{}", quoted(&marker.value))?;
    }
    writeln!(out, "}}")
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
            let mut rng = one(seed, serial);
            let name = if kind == "person" {
                person_name(&mut rng, index)
            } else {
                business_name(&mut rng)
            };
            let identity = identity_number(&mut rng);
            let more = if kind == "person" {
                standing(&mut rng, index, serial)
            } else {
                "\"level\":3".to_owned()
            };
            writeln!(
                out,
                "{{\"kind\":\"{kind}\",\"id\":{serial},\"name\":{},\"phone\":\"{}\",\
                 \"identityNumber\":\"{identity}\",{more},\"account\":\"{}\",\
                 \"card\":\"{}\",\"text\":{}}}",
                quoted(&name),
                phone(seed, serial),
                account(serial),
                card(&mut rng),
                quoted(&free_text(serial)),
            )?;
            serial = serial.saturating_add(1);
        }
    }
    for duty in DUTIES {
        writeln!(
            out,
            "{{\"kind\":\"staff\",\"id\":{serial},\"duty\":\"{duty}\"}}"
        )?;
        serial = serial.saturating_add(1);
    }
    plant(out, seed, serial)?;
    let holders = profile.counts().iter().map(|(_, count)| *count).sum();
    let [count, days] = profile.movements();
    movements::write(out, &mut rng, [holders, count, days])
}

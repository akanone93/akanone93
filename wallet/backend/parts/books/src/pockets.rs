// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about wallets (wallets.md §9).

use core::time::Duration;

use kit_contract::{Code, Value, Wire as _};
use kit_money::{Currency, Money};
use kit_program::config::ConfigFault;
use standing::Chosen;
use wallets::{Counting, HandOver, Settings};

fn small<T: TryFrom<u32>>(chosen: &Chosen, key: &'static str) -> Result<T, ConfigFault> {
    let count = T::try_from(chosen.count(key)?);
    count.map_err(|_| ConfigFault::Invalid(key, "a small number"))
}

/// An amount of the home currency; none for nothing and where the setting states no amount.
fn amount(chosen: &Chosen, key: &str, home: Currency) -> Vec<Money> {
    let units = chosen.minor_at(key, 0, home.decimals());
    let units = units.filter(|units| *units > 0);
    units
        .map(|units| Money::new(home, units))
        .into_iter()
        .collect()
}

/// Up to which age money counts that others owe (`wallet.safeguardCounting`).
fn counting(chosen: &Chosen) -> Result<Counting, ConfigFault> {
    const KEY: &str = "wallet.safeguardCounting";
    let found = chosen.shaped(KEY, "1100, 1120` {} d; `1110` {} d; `1200` {} d")?;
    let days = |at| {
        let days = u8::try_from(found.count(at)?).ok();
        let days = days.filter(|days| *days <= 5);
        days.ok_or(ConfigFault::Invalid(KEY, "0 to 5 days"))
    };
    let networks = days(0)?;
    Ok(Counting {
        networks,
        cards: days(1)?,
        billers: networks,
        transit: days(2)?,
    })
}

const TOLERANCE: &str = "wallet.safeguardTolerance";

/// A share as `0.0005%` in millionths; the setting allows ten of them at most
/// (`wallet.safeguardTolerance`).
fn tolerance(text: &str) -> Option<u8> {
    let text = text.strip_suffix('%').map_or(text, str::trim_end);
    let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
    let digits = !part.is_empty() && part.len() <= 4 && part.bytes().all(|b| b.is_ascii_digit());
    let share: u8 = format!("{part:0<4}").parse().ok()?;
    (whole == "0" && digits && share <= 10).then_some(share)
}

/// What goes to the authority, as `authority, smallest amount, waiting time`; nothing is off.
fn hand_over(chosen: &Chosen, home: Currency) -> Result<Option<HandOver>, ConfigFault> {
    const KEY: &str = "wallet.handOver";
    let wrong = || ConfigFault::Invalid(KEY, "off, or authority, smallest amount and time");
    let Some(named) = chosen.text_at(KEY, 0).filter(|word| *word != "off") else {
        return Ok(None);
    };
    Code::accept(Value::from(named)).map_err(|_| wrong())?;
    let units = chosen.minor_at(KEY, 1, home.decimals());
    let wait = chosen.spans(KEY).first().map(Duration::as_secs);
    let days = wait.and_then(|time| u16::try_from(time.div_euclid(86_400)).ok());
    Ok(Some(HandOver {
        smallest: vec![Money::new(home, units.ok_or_else(wrong)?)],
        wait_days: days.ok_or_else(wrong)?,
    }))
}

/// The time after which a wallet sleeps or its money is unclaimed: never later than the law
/// says, where it says anything.
fn until(chosen: &Chosen, key: &'static str, law: &str) -> Result<u8, ConfigFault> {
    let own = chosen.count(key)?;
    let time = chosen.law_number(law).map_or(own, |law| own.min(law));
    u8::try_from(time).map_err(|_| ConfigFault::Invalid(key, "a small number"))
}

/// The settings of `wallets`, for these currencies, of which the first is that of the home.
///
/// # Errors
/// A value that is not of the kind of its setting.
pub fn pockets(
    chosen: &Chosen,
    home: Currency,
    currencies: Vec<Currency>,
) -> Result<Settings, ConfigFault> {
    let days = |key| {
        let days = chosen.span(key)?.as_secs().div_euclid(86_400);
        u16::try_from(days).map_err(|_| ConfigFault::Invalid(key, "a span"))
    };
    let notice = "wallet.dormancyNotice";
    let notices = chosen.numbers(notice)?.into_iter();
    let notices = notices.map(|days| {
        let days = u8::try_from(days)
            .ok()
            .filter(|days| (1..=180).contains(days));
        days.ok_or(ConfigFault::Invalid(notice, "days from 1 to 180"))
    });
    let notices = notices.collect::<Result<Vec<_>, _>>()?;
    if notices.is_empty() || notices.len() > 5 {
        return Err(ConfigFault::Invalid(notice, "one to five times"));
    }
    let interest = match chosen.word("wallet.safeguardInterest")? {
        "institution" => 0,
        "customers" | "authority" => 1_000_000,
        _ => {
            return Err(ConfigFault::Invalid(
                "wallet.safeguardInterest",
                "whose it is",
            ));
        }
    };
    let tolerance = chosen.text_at(TOLERANCE, 0).and_then(tolerance);
    let share = chosen.law_number("safeguarding.bankShareMax");
    let share = share.map(|share| u8::try_from(share).unwrap_or(0));
    Ok(Settings {
        max_per_party: small(chosen, "wallet.maxPerParty")?,
        pending_max_seconds: chosen.seconds("wallet.pendingMax")?,
        review_days: days("wallet.restrictionReview")?,
        minimum: amount(chosen, "wallet.minimumBalance", home),
        protected: amount(chosen, "wallet.protectedAmount", home),
        joint_survivor: match chosen.word("wallet.jointOnDeath")? {
            "block" => false,
            "survivor" => true,
            _ => return Err(ConfigFault::Invalid("wallet.jointOnDeath", "what happens")),
        },
        dormant_after_months: until(chosen, "wallet.dormantAfter", "dormancy.dormantMonths")?,
        dormancy_notice_days: notices,
        // A limit that cannot be read is the strictest one.
        bank_share_max: share,
        safeguard_interest_ppm: interest,
        unclaimed_after_years: until(chosen, "wallet.unclaimedAfter", "dormancy.unclaimedYears")?,
        safeguard_counting: counting(chosen)?,
        safeguard_tolerance_ppm: tolerance.ok_or(ConfigFault::Invalid(TOLERANCE, "0 to 0.001%"))?,
        hand_over: hand_over(chosen, home)?,
        ..Settings::new(currencies)
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    const REGISTER: &str = include_str!("../../../../registers/settings/wallets.json");

    fn read(own: &[(&str, &str)]) -> Result<Settings, ConfigFault> {
        let mut register: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
        let rows = register
            .get_mut("settings")
            .unwrap()
            .as_array_mut()
            .unwrap();
        for (key, text) in own {
            let at = |row: &&mut serde_json::Value| row.pointer("/keys/0").unwrap() == key;
            let row = rows.iter_mut().find(at).unwrap();
            *row.get_mut("default").unwrap() = (*text).into();
        }
        let chosen = Chosen::delivered(&register.to_string()).unwrap();
        let home = Currency::parse("KWD").unwrap();
        pockets(&chosen, home, vec![home])
    }

    // Verifies: CFG-113, WAL-096.
    #[test]
    fn the_law_says_how_much_lies_at_one_bank() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let pack = include_str!("../../../../countries/xu/pack.json");
        let home = Currency::parse("KWD").unwrap();
        let read = |share: i64| {
            let law = [("safeguarding.bankShareMax", share.into())];
            let pack = Chosen::pack_with(pack, &law).unwrap();
            let chosen = Chosen::of_pack(REGISTER, &pack, Some(base)).unwrap();
            pockets(&chosen, home, vec![home]).unwrap().bank_share_max
        };
        assert_eq!(read(40), Some(40));
    }

    // Verifies: CFG-113, WAL-062, WAL-064.
    #[test]
    fn a_wallet_never_sleeps_later_than_the_law_says() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let pack = include_str!("../../../../countries/xu/pack.json");
        let home = Currency::parse("KWD").unwrap();
        let read = |months: i64, years: i64| {
            let law = [
                ("dormancy.dormantMonths", months.into()),
                ("dormancy.unclaimedYears", years.into()),
            ];
            let pack = Chosen::pack_with(pack, &law).unwrap();
            let chosen = Chosen::of_pack(REGISTER, &pack, Some(base)).unwrap();
            let read = pockets(&chosen, home, vec![home]).unwrap();
            (read.dormant_after_months, read.unclaimed_after_years)
        };
        assert_eq!(read(6, 3), (6, 3));
        assert_eq!(read(24, 10), (12, 5));
    }

    // Verifies: CFG-113.
    #[test]
    fn the_delivered_values_are_those_of_the_document_and_every_other_one_has_its_effect() {
        let home = Currency::parse("KWD").unwrap();
        assert_eq!(read(&[]).unwrap(), Settings::new(vec![home]));
        let own = read(&[
            ("wallet.maxPerParty", "7"),
            ("wallet.pendingMax", "2 h"),
            ("wallet.restrictionReview", "30 d"),
            ("wallet.minimumBalance", "1 in the main unit"),
            ("wallet.protectedAmount", "2500"),
            ("wallet.jointOnDeath", "`survivor`"),
            ("wallet.dormantAfter", "6 months"),
            ("wallet.dormancyNotice", "45 and 5 d before"),
            ("wallet.unclaimedAfter", "9 years"),
            ("wallet.safeguardInterest", "`customers`"),
            ("wallet.safeguardTolerance", "0.0005%"),
            (
                "wallet.safeguardCounting",
                "`1100`, `1120` 1 d; `1110` 0 d; `1200` 5 d",
            ),
            ("wallet.handOver", "`treasury`, 3 in the main unit, 365 d"),
        ]);
        let own = own.unwrap();
        assert_eq!((own.max_per_party, own.pending_max_seconds), (7, 7_200));
        assert_eq!((own.review_days, own.joint_survivor), (30, true));
        assert_eq!(own.minimum, [Money::new(home, 1_000)]);
        assert_eq!(own.protected, [Money::new(home, 2_500)]);
        assert_eq!(
            (own.dormant_after_months, own.unclaimed_after_years),
            (6, 9)
        );
        assert_eq!(own.dormancy_notice_days, [45, 5]);
        assert_eq!(own.safeguard_interest_ppm, 1_000_000);
        assert_eq!(own.safeguard_tolerance_ppm, 5);
        let counting = own.safeguard_counting;
        assert_eq!((counting.networks, counting.cards), (1, 0));
        assert_eq!((counting.billers, counting.transit), (1, 5));
        let given = own.hand_over.unwrap();
        assert_eq!(given.smallest, [Money::new(home, 3_000)]);
        assert_eq!(given.wait_days, 365);
        for (key, wrong) in [
            ("wallet.jointOnDeath", "`both`"),
            ("wallet.dormancyNotice", "200 d before"),
            ("wallet.maxPerParty", "900"),
            ("wallet.safeguardTolerance", "0.0011%"),
            ("wallet.safeguardTolerance", "1%"),
            ("wallet.safeguardTolerance", "-0.0001%"),
            (
                "wallet.safeguardCounting",
                "`1100`, `1120` 6 d; `1110` 3 d; `1200` 1 d",
            ),
            ("wallet.handOver", "`treasury`"),
            ("wallet.handOver", "3 in the main unit, 365 d"),
            ("wallet.handOver", "`treasury`, 3 in the main unit"),
        ] {
            assert!(read(&[(key, wrong)]).is_err(), "{key}");
        }
    }
}

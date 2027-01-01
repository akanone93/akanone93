// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the institution and the country pack say about wallets (wallets.md §9).

use kit_money::{Currency, Money};
use kit_program::config::ConfigFault;
use standing::Chosen;
use wallets::Settings;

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
        dormant_after_months: small(chosen, "wallet.dormantAfter")?,
        dormancy_notice_days: notices,
        // A limit that cannot be read is the strictest one.
        bank_share_max: share,
        safeguard_interest_ppm: interest,
        unclaimed_after_years: small(chosen, "wallet.unclaimedAfter")?,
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
        for (key, wrong) in [
            ("wallet.jointOnDeath", "`both`"),
            ("wallet.dormancyNotice", "200 d before"),
            ("wallet.maxPerParty", "900"),
        ] {
            assert!(read(&[(key, wrong)]).is_err(), "{key}");
        }
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `settlement` finds around it in this program. The module answers from its own tables:
//! batches, positions and payout accounts with their end. The days of business and the shares of a
//! position come from the release in force. Everything else still waits for its other side, and
//! nothing here is ever a yes: no batch is closed, nothing is paid and nobody is believed. A payment is unknown and not "never sent", so nothing is paid twice once the
//! payments of `movement` answer.

use core::future::{Future, ready};
use std::sync::Arc;

use configuration::Reader;
use kit_db::Tx;
use kit_ids::{Clock, Instant};
use settlement::{
    Balances, Booking, Crossings, Day, Decision, Destination, Errand, Facts, FilePart, Item, Level,
    Needed, NoAnswer, Outside, Own, Part, PayOrder, Payment, Posting, Registration, Shares, Sides,
    Signing, Standing, Statement, Terms, Wanted,
};
use standing::{Chosen, Place, Release, absent};

const REGISTER: &str = include_str!("../../../../registers/settings/settlement.json");

/// The surroundings of `settlement`.
pub struct Clearing {
    /// The newest snapshot.
    pub reader: Arc<Reader>,
    /// The time.
    pub clock: Arc<dyn Clock>,
}

fn shares(chosen: &Chosen) -> Option<Shares> {
    let key = "settlement.exposureWarn";
    let texts = (0..3).filter_map(|at| chosen.text_at(key, at));
    let found = texts.flat_map(str::split_whitespace);
    let found = found.filter_map(|word| word.strip_suffix('%')?.parse().ok());
    let found: Vec<u32> = found.collect();
    let [first, second] = found.as_slice() else {
        return None;
    };
    let fits = (10..=99).contains(first) && (10..=99).contains(second) && first < second;
    let share = |percent: u32| i64::from(percent).checked_mul(10_000);
    fits.then(|| {
        Some(Shares {
            first: share(*first)?,
            second: share(*second)?,
        })
    })?
}

impl Clearing {
    /// The release, only while it is known to be the newest.
    fn release(&self) -> Option<Release> {
        self.reader.ready().then(|| Release::of(&self.reader))
    }

    fn place(&self) -> Option<Place> {
        Place::of(&self.release()?).ok()
    }

    /// Two shares of the cap in per cent, the second above the first.
    fn warnings(&self) -> Option<Shares> {
        shares(&Chosen::released(REGISTER, &self.release()?).ok()?)
    }

    fn today(&self) -> Option<String> {
        let place = self.place()?;
        let (today, _) = place.now(self.clock.now());
        place.business(today).then(|| today.to_string())
    }

    /// The first moment after the day that lies so many business days back.
    fn ended(&self, days_back: u32) -> Option<Instant> {
        let place = self.place()?;
        let (today, _) = place.now(self.clock.now());
        let day = place.earlier(today, u16::try_from(days_back).ok()?)?;
        place.starts(day.plus_days(1)?)
    }
}

impl Sides for Clearing {
    fn shares(&self) -> impl Future<Output = Option<Shares>> + Send {
        ready(self.warnings())
    }

    fn business_day(&self) -> impl Future<Output = Option<String>> + Send {
        ready(self.today())
    }

    absent! { Err(NoAnswer) =>
        statement(&Wanted, u32) -> Result<Option<Part>, NoAnswer>;
        crossings(&str, &str, Option<&str>) -> Result<Crossings, NoAnswer>;
        position(&str, &str) -> Result<Facts, NoAnswer>;
        needs() -> Result<Vec<Needed>, NoAnswer>;
        owed(&str, &str) -> Result<(i64, i64), NoAnswer>;
        own_money(&str) -> Result<Own, NoAnswer>;
        item(&str) -> Result<Option<Item>, NoAnswer>;
        pdf(&str, u32) -> Result<Option<FilePart>, NoAnswer>;
        errand(&str, &Errand) -> Result<(), NoAnswer>;
    }
    absent! { None =>
        day(&str, &str) -> Option<Day>;
        level() -> Option<Level>;
    }
    absent! { false =>
        signed_by_hand(&str, &str, (&str, &str)) -> bool;
        watch_receives(&str, &str) -> bool;
        exit_open(&str) -> bool;
        may_sign(&Signing<'_>) -> bool;
    }
    absent! { Payment::Unknown =>
        post(&Posting) -> Payment;
    }
}

impl Outside for Clearing {
    fn business_day_end(
        &self,
        _: &str,
        days_back: u32,
    ) -> impl Future<Output = Option<Instant>> + Send {
        ready(self.ended(days_back))
    }

    absent! { Err(NoAnswer) =>
        lines(&str, i64, Option<i64>) -> Result<Statement, NoAnswer>;
        balances(&str, &str) -> Result<Balances, NoAnswer>;
        book(&mut Tx<'_>, &Booking<'_>) -> Result<Vec<String>, NoAnswer>;
        register(&Registration<'_>) -> Result<Option<Destination>, NoAnswer>;
        destination(&str) -> Result<Option<Destination>, NoAnswer>;
        end_destination(&str) -> Result<Destination, NoAnswer>;
    }
    absent! { None =>
        wallet_of(&str, &str) -> Option<String>;
        charge(&str, &str, i64) -> Option<i64>;
        next_payout(&str) -> Option<Instant>;
        terms(&str) -> Option<Terms>;
    }
    absent! { false =>
        may_decide(&Decision<'_>) -> bool;
        scheduled(&str, u32) -> bool;
    }
    absent! { Payment::Unknown =>
        pay(&PayOrder) -> Payment;
        payment(&str) -> Payment;
    }
    absent! { Standing::Unknown =>
        standing(&str) -> Standing;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: CFG-113, STL-042.
    #[test]
    fn two_rising_shares_warn_and_anything_else_is_no_warning() {
        let of = |value: &str| {
            let row = format!(
                r#"{{"settings": [{{"keys": ["settlement.exposureWarn"], "default": "{value}"}}]}}"#
            );
            let found = shares(&Chosen::delivered(&row).unwrap());
            found.map(|shares| (shares.first, shares.second))
        };
        let delivered = shares(&Chosen::delivered(REGISTER).unwrap()).unwrap();
        assert_eq!((delivered.first, delivered.second), (700_000, 900_000));
        assert_eq!(of("60%, 70%"), Some((600_000, 700_000)));
        for wrong in [
            "70%, 60%",
            "60%",
            "5%, 70%",
            "60%, 100%",
            "60%, 70%, 80%",
            "off",
        ] {
            assert_eq!(of(wrong), None, "{wrong}");
        }
    }
}

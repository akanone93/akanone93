// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `settlement` finds around it in this program. The module answers from its own tables:
//! batches, positions and payout accounts with their end. The days of business, the schedules, the
//! shares of a position and the terms of a batch come from the release in force. Everything else still waits for its other side, and
//! nothing here is ever a yes: no batch is closed, nothing is paid and nobody is believed. A payment is unknown and not "never sent", so nothing is paid twice once the
//! payments of `movement` answer.

use core::future::{Future, ready};
use std::sync::Arc;

use configuration::Reader;
use kit_db::Tx;
use kit_ids::{Clock, Instant};
use kit_money::{Currency, Ppm};
use settlement::{
    Balances, Booking, Crossings, Day, Decision, Destination, Errand, Facts, FilePart, Item, Level,
    Needed, NoAnswer, Outside, Own, Part, PayOrder, Payment, Posting, Registration, Shares, Sides,
    Signing, Standing, Statement, Terms, Wanted,
};
use standing::{Chosen, Place, Release, absent};

use crate::holdings::Holdings;
use crate::schedule;

/// A schedule needs a date within so many days (`STL-002`).
const SCHEDULE_DAYS: u32 = 35;
const STAFF: &str = include_str!("../../../../registers/settings/staff.json");
const REGISTER: &str = include_str!("../../../../registers/settings/settlement.json");

/// The surroundings of `settlement`.
pub struct Clearing {
    /// The newest snapshot.
    pub reader: Arc<Reader>,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// The currency of the institution. Another one has no daily limit here, so it has no terms.
    pub currency: Currency,
    /// The ledger and the wallets of this program.
    pub holdings: Holdings,
}

/// `staff.moneyStep` in the smallest daily limit of the levels in use: a payout above it needs
/// two people, so the smaller step is the stricter one.
fn money_step(chosen: &Chosen, staff: &Chosen) -> Option<i64> {
    let steps = staff.count("staff.moneyStep").ok()?;
    let mut limits = Vec::new();
    for level in chosen.law_words("levels.used") {
        let key = format!("limits.{level}.dayMax");
        match chosen.law_amount(&key) {
            Some(limit) => limits.push(limit),
            None if chosen.law_says_none(&key) => {}
            None => return None,
        }
    }
    // A level that may not pay at all says nothing about the size of a payout.
    let least = limits.into_iter().filter(|limit| *limit > 0).min()?;
    least.checked_mul(i64::from(steps))
}

/// What the institution has chosen for its payouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Agreed {
    instant_per_day: u32,
    new_account_days: u32,
    average_factor: u32,
    average_of: u32,
    /// In millionths.
    refund_share: i32,
    exception_days: u16,
}

/// Nothing where one of the values cannot be read.
fn agreed(chosen: &Chosen) -> Option<Agreed> {
    const WARNINGS: &str = "first payout; account active for less than {} d; more than {} times \
        the average of the last {} batches; refunds and chargebacks above {}%";
    const DEADLINE: &str = "{} business days; {} where a customer was charged";
    let warnings = chosen.shaped("settlement.warnings", WARNINGS).ok()?;
    let share = warnings.count(3).ok().filter(|share| *share <= 100)?;
    let deadline = chosen.shaped("settlement.exceptionDeadline", DEADLINE);
    Some(Agreed {
        instant_per_day: chosen.count("settlement.instantPerDay").ok()?,
        new_account_days: warnings.count(0).ok()?,
        average_factor: warnings.count(1).ok()?,
        average_of: warnings.count(2).ok()?,
        refund_share: i32::try_from(share).ok()?.checked_mul(10_000)?,
        exception_days: u16::try_from(deadline.ok()?.count(0).ok()?).ok()?,
    })
}

/// The terms of today; nothing where one of them cannot be read.
fn terms(chosen: &Chosen, staff: &Chosen, place: &Place, now: Instant) -> Option<Terms> {
    let agreed = agreed(chosen)?;
    Some(Terms {
        business_date: place.now(now).0.to_string(),
        money_step: money_step(chosen, staff)?,
        instant_per_day: agreed.instant_per_day,
        schedule_days: SCHEDULE_DAYS,
        new_account_days: agreed.new_account_days,
        average_factor: agreed.average_factor,
        average_of: agreed.average_of,
        refund_share: Ppm::new(agreed.refund_share).ok()?,
        // No bank says when it books, so the end of the next business day is told.
        arrival: place.ends(now, 1)?,
        exception_due: place.ends(now, agreed.exception_days)?,
    })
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

    fn terms_of(&self, currency: &str) -> Option<Terms> {
        let release = self.release()?;
        let chosen = Chosen::released(REGISTER, &release).ok()?;
        let staff = Chosen::released(STAFF, &release).ok()?;
        let place = Place::of(&release).ok()?;
        let own = currency == self.currency.code();
        own.then(|| terms(&chosen, &staff, &place, self.clock.now()))?
    }

    fn next(&self, schedule: &str, within_days: u32) -> Option<Instant> {
        schedule::next(&self.place()?, schedule, self.clock.now(), within_days)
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

    fn own_money(&self, currency: &str) -> impl Future<Output = Result<Own, NoAnswer>> + Send {
        self.holdings.own_money(currency)
    }

    absent! { Err(NoAnswer) =>
        statement(&Wanted, u32) -> Result<Option<Part>, NoAnswer>;
        crossings(&str, &str, Option<&str>) -> Result<Crossings, NoAnswer>;
        position(&str, &str) -> Result<Facts, NoAnswer>;
        needs() -> Result<Vec<Needed>, NoAnswer>;
        owed(&str, &str) -> Result<(i64, i64), NoAnswer>;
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

    fn balances(
        &self,
        party_id: &str,
        currency: &str,
    ) -> impl Future<Output = Result<Balances, NoAnswer>> + Send {
        self.holdings.balances(party_id, currency)
    }

    fn scheduled(&self, schedule: &str, within_days: u32) -> impl Future<Output = bool> + Send {
        ready(self.next(schedule, within_days).is_some())
    }

    fn next_payout(&self, schedule: &str) -> impl Future<Output = Option<Instant>> + Send {
        ready(self.next(schedule, SCHEDULE_DAYS))
    }

    fn terms(&self, currency: &str) -> impl Future<Output = Option<Terms>> + Send {
        ready(self.terms_of(currency))
    }

    absent! { Err(NoAnswer) =>
        lines(&str, i64, Option<i64>) -> Result<Statement, NoAnswer>;
        book(&mut Tx<'_>, &Booking<'_>) -> Result<Vec<String>, NoAnswer>;
        register(&Registration<'_>) -> Result<Option<Destination>, NoAnswer>;
        destination(&str) -> Result<Option<Destination>, NoAnswer>;
        end_destination(&str) -> Result<Destination, NoAnswer>;
    }
    absent! { None =>
        wallet_of(&str, &str) -> Option<String>;
        charge(&str, &str, i64) -> Option<i64>;
    }
    absent! { false =>
        may_decide(&Decision<'_>) -> bool;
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

    // Verifies: CFG-113, STL-024.
    #[test]
    fn the_values_of_payouts_are_read_and_a_wrong_one_leaves_no_terms() {
        let read = |key: &str, value: &str| {
            let mut register: serde_json::Value = serde_json::from_str(REGISTER).unwrap();
            let rows = register.pointer_mut("/settings").unwrap();
            let mut rows = rows.as_array_mut().unwrap().iter_mut();
            let named = |row: &serde_json::Value| row.pointer("/keys/0").is_some_and(|k| k == key);
            let row = rows.find(|row| named(row)).unwrap();
            row.as_object_mut()
                .unwrap()
                .insert("default".to_owned(), value.into());
            agreed(&Chosen::delivered(&register.to_string()).unwrap())
        };
        let delivered = agreed(&Chosen::delivered(REGISTER).unwrap()).unwrap();
        let more = read("settlement.instantPerDay", "9").unwrap();
        assert_ne!(more, delivered);
        assert_eq!(more.instant_per_day, 9);
        let warnings = |share: &str| {
            let text = format!(
                "first payout; account active for less than 20 d; more than 4 times the average \
                of the last 6 batches; refunds and chargebacks above {share}"
            );
            read("settlement.warnings", &text)
        };
        let found = warnings("7%").unwrap();
        let counts = (
            found.new_account_days,
            found.average_factor,
            found.average_of,
        );
        assert_eq!((counts, found.refund_share), ((20, 4, 6), 70_000));
        assert_eq!(warnings("101%"), None);
        assert_eq!(warnings("many"), None);
        let deadline = "5 business days; 2 where a customer was charged";
        let found = read("settlement.exceptionDeadline", deadline).unwrap();
        assert_eq!(found.exception_days, 5);
        assert_eq!(read("settlement.exceptionDeadline", "soon"), None);
    }

    // Verifies: STL-024, CFG-113.
    #[test]
    fn a_payout_above_the_smallest_daily_limit_needs_two_people() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let read = |values: &[(&str, serde_json::Value)], steps: &str| {
            let pack = Chosen::pack_with(own, values).unwrap();
            let staff = STAFF.replace("1 daily product limit", steps);
            let chosen = Chosen::of_pack(REGISTER, &pack, Some(base)).unwrap();
            money_step(
                &chosen,
                &Chosen::of_pack(&staff, &pack, Some(base)).unwrap(),
            )
        };
        let limits = |first: &str, second: &str| {
            [
                ("limits.level1.dayMax", first.into()),
                ("limits.level2.dayMax", second.into()),
            ]
        };
        let one = "1 daily product limit";
        assert_eq!(read(&limits("50000", "90000"), one), Some(50_000));
        assert_eq!(read(&limits("50000", "20000"), one), Some(20_000));
        let three = "3 daily product limits";
        assert_eq!(read(&limits("50000", "90000"), three), Some(150_000));
        assert_eq!(read(&limits("50000", "90000"), "0"), Some(0));
        assert_eq!(read(&limits("0", "90000"), one), Some(90_000));
        // A level without a limit does not count, and without any limit there is no step.
        assert_eq!(read(&limits("none", "90000"), one), Some(90_000));
        assert_eq!(read(&limits("none", "none"), one), None);
    }
}

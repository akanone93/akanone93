// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The banks that the network reaches, and the days and times at which it takes money.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use kit_contract::Value;
use kit_ids::{CalendarDate, Instant};
use kit_money::{Currency, Money};
use kit_program::ask::NotDone;
use serde_json::json;
use standing::{Chosen, House};
use transfers::{Bank, BankAccount};

use crate::net::{Kind, Net, text, unread};

/// How long a list of banks is used before it is asked for again, in milliseconds.
const FRESH: i64 = 600_000;
/// The most pages of a list. A longer one is no answer.
const PAGES: usize = 100;

/// When the networks take money, as the pack states it.
pub(crate) struct Timetable {
    /// The instant network, if there is one.
    instant: Option<String>,
    /// The times of the batches, in minutes after midnight.
    batches: Vec<u16>,
    /// The days on which one network rests, each with its name.
    rests: Vec<(String, CalendarDate)>,
}

fn minute(text: &str) -> Option<u16> {
    let (hour, minute) = text.split_once(':')?;
    let (hour, minute): (u16, u16) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60)
        .then(|| hour.checked_mul(60)?.checked_add(minute))
        .flatten()
}

impl Timetable {
    /// Nothing comes back if a time or a day of the pack cannot be read.
    pub(crate) fn of(chosen: &Chosen) -> Option<Self> {
        let words = |key| chosen.law_words(key).into_iter().filter(|w| w != "none");
        let rest = |word: String| {
            let (network, day) = word.split_once(' ')?;
            Some((network.to_owned(), CalendarDate::parse(day).ok()?))
        };
        Some(Self {
            instant: chosen.law_word("networks.instant").filter(|w| w != "none"),
            batches: words("networks.batchTimes")
                .map(|time| minute(&time))
                .collect::<Option<_>>()?,
            rests: words("networks.holidays")
                .map(rest)
                .collect::<Option<_>>()?,
        })
    }

    fn instant_on(&self, day: CalendarDate) -> bool {
        self.instant.as_ref().is_some_and(|network| {
            let rests = self.rests.iter();
            !rests
                .into_iter()
                .any(|(name, rest)| name == network && *rest == day)
        })
    }

    /// The day of the next batch that has not left yet.
    fn next_batch(&self, house: &House, at: Instant) -> Option<CalendarDate> {
        let (today, now) = house.now(at);
        let last = self.batches.iter().max()?;
        let rests = |day: CalendarDate| {
            let other = |name: &String| Some(name) != self.instant.as_ref();
            self.rests
                .iter()
                .any(|(name, rest)| other(name) && *rest == day)
        };
        let open = |day: &CalendarDate| house.business(*day) && !rests(*day);
        let first = i32::from(now >= *last);
        (first..=31).filter_map(|n| today.plus_days(n)).find(open)
    }
}

/// A bank of the list: whether it is on the instant network.
type Listed = BTreeMap<String, bool>;

/// The list of banks with the moment at which it was read.
#[derive(Default)]
pub(crate) struct Banks(Mutex<Option<(Instant, Arc<Listed>)>>);

/// Adds the open banks of one page; nothing comes back if one row cannot be read.
fn page(answer: &Value, listed: &mut Listed) -> Option<()> {
    for row in answer.get("participants")?.as_array()? {
        let services = row.get("services")?.as_array()?;
        if text(row, "state")? == "open" {
            let instant = services.iter().any(|one| one.as_str() == Some("instant"));
            listed.insert(text(row, "participant")?, instant);
        }
    }
    Some(())
}

impl Banks {
    fn kept(&self, now: Instant) -> Option<Arc<Listed>> {
        let kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (read, listed) = kept.as_ref()?;
        let age = now.unix_millis().checked_sub(read.unix_millis())?;
        (0..FRESH).contains(&age).then(|| listed.clone())
    }

    /// The open banks. A list that did not come whole is no list.
    async fn listed(&self, net: &Net, now: Instant) -> Result<Arc<Listed>, NotDone> {
        if let Some(kept) = self.kept(now) {
            return Ok(kept);
        }
        let mut listed = Listed::new();
        let mut content = json!({"page": {"page_size": 100}});
        for _ in 0..PAGES {
            let kind = Kind::PaymentNetwork;
            let answer = net.enquire(kind, "ListParticipants", "enquiry", &content);
            let answer = answer.await?.ok_or_else(unread)?;
            page(&answer, &mut listed).ok_or_else(unread)?;
            let token = answer
                .get("page")
                .and_then(|page| text(page, "next_page_token"));
            let Some(token) = token else {
                let listed = Arc::new(listed);
                let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                *kept = Some((now, listed.clone()));
                return Ok(listed);
            };
            content = json!({"page": {"page_size": 100, "page_token": token}});
        }
        Err(unread())
    }

    /// The bank with this code, if the network reaches it now. The network names no smallest
    /// and largest amount of an instant payment: what it does not take is refused with the quote.
    pub(crate) async fn bank(
        &self,
        net: &Net,
        (times, house): (&Timetable, &House),
        code: &str,
        now: Instant,
    ) -> Result<Option<Bank>, NotDone> {
        let listed = self.listed(net, now).await?;
        Ok(listed.get(code).map(|instant| {
            let any = |currency: Currency| {
                let amount = |units| Money::new(currency, units);
                (amount(1), amount(i64::MAX))
            };
            let instant = *instant && times.instant_on(house.now(now).0);
            Bank {
                instant: instant.then(|| any(house.currency)),
                next_batch: times.next_batch(house, now).map(|day| day.to_string()),
            }
        }))
    }
}

/// Whether the number passes the check-digit rule of its country. A number that begins like an
/// IBAN is one; for every other form no pack states a rule, so only its signs are looked at.
pub(crate) fn fits(account: &BankAccount) -> bool {
    let number = account.number.as_bytes();
    let iban = number.iter().take(2).all(u8::is_ascii_alphabetic)
        && number.iter().skip(2).take(2).all(u8::is_ascii_digit);
    let plain = (4..=34).contains(&number.len()) && number.iter().all(u8::is_ascii_alphanumeric);
    plain && (!iban || kit_formats::is_iban(&account.number))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    use super::*;

    fn account(number: &str) -> BankAccount {
        BankAccount {
            bank_code: "B".to_owned(),
            number: number.to_owned(),
        }
    }

    // Verifies: TRF-006 (U).
    #[test]
    fn a_wrong_check_digit_and_a_foreign_sign_are_no_account() {
        assert!(fits(&account("GB82WEST12345698765432")));
        assert!(fits(&account("1002003004")));
        for wrong in [
            "GB82WEST12345698765433",
            "gb82WEST12345698765432",
            "",
            "12",
            "12 34 56",
            "<12345>",
        ] {
            assert!(!fits(&account(wrong)), "{wrong}");
        }
    }

    // Verifies: TRF-006, TRF-027 (C).
    #[test]
    fn a_closed_bank_is_not_listed_and_an_unread_row_spoils_the_list() {
        let row = |code: &str, state: &str, services: &[&str]| json!({"participant": code, "state": state, "services": services});
        let mut listed = Listed::new();
        let rows = [
            row("A", "open", &["instant", "batch"]),
            row("B", "open", &["batch"]),
            row("C", "suspended", &["instant"]),
        ];
        let answer = json!({"participants": rows});
        assert!(page(&answer, &mut listed).is_some());
        let expected = [("A".to_owned(), true), ("B".to_owned(), false)];
        assert_eq!(listed, Listed::from(expected));
        for broken in [json!({}), json!({"participants": [{"participant": "D"}]})] {
            assert!(page(&broken, &mut listed).is_none());
        }
    }

    // Verifies: TRF-027, CFG-113 (U).
    #[test]
    fn the_instant_network_rests_on_its_own_days_only() {
        let base = include_str!("../../../../countries/xb/pack.json");
        let own = include_str!("../../../../countries/xu/pack.json");
        let register = include_str!("../../../../registers/settings/transfers.json");
        let of = |instant: &str, times: Value, days: Value| {
            let values = [
                ("networks.instant", json!(instant)),
                ("networks.batchTimes", times),
                ("networks.holidays", days),
            ];
            let base = Chosen::pack_with(base, &values).unwrap();
            Timetable::of(&Chosen::of_pack(register, own, Some(&base)).unwrap())
        };
        let day = |text: &str| CalendarDate::parse(text).unwrap();
        let times = || json!(["10:00", "14:30"]);
        let days = json!(["fast 2026-12-25", "batch 2026-12-26"]);
        let found = of("fast", times(), days).unwrap();
        assert_eq!(found.batches, [600, 870]);
        assert!(!found.instant_on(day("2026-12-25")));
        assert!(found.instant_on(day("2026-12-26")));
        let without = of("none", times(), json!(["none"])).unwrap();
        assert!(!without.instant_on(day("2026-12-24")));
        // A time or a day that cannot be read is no timetable.
        assert!(of("fast", json!(["24:00"]), json!(["none"])).is_none());
        assert!(of("fast", times(), json!(["2026-12-25"])).is_none());
    }

    #[test]
    fn a_list_is_kept_for_a_while_only() {
        let banks = Banks::default();
        let at = |text: &str| Instant::parse(text).unwrap();
        *banks.0.lock().unwrap() = Some((at("2026-12-01T10:00:00.000Z"), Arc::default()));
        assert!(banks.kept(at("2026-12-01T10:09:59.999Z")).is_some());
        assert!(banks.kept(at("2026-12-01T10:10:00.000Z")).is_none());
        assert!(banks.kept(at("2026-12-01T09:59:59.999Z")).is_none());
    }
}

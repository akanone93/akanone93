// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The parts that the module does not own, as the tests need them.

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cards::ports::{
    Alerts, Booked, Booking, CardProcessor, Configuration, Filed, Filing, Funding, Issue, Issued,
    Later, Movements, NoMoney, OnlineOrder, Parties, Payment, Person, ProcessorControls, Product,
    Products, Proof, Reserved, Said, Session, Settings,
};
use kit_ids::{CardId, Instant, PartyId};
use kit_money::{Currency, Money};

use crate::world::{FINE_WALLET, MOVEMENT, NOW, OTHER, PERSON, WALLET};

/// What the parts outside do and have seen.
#[derive(Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each is a switch of one test"
)]
pub(crate) struct Outside {
    pub(crate) down: bool,
    pub(crate) silent_money: bool,
    /// Why movement does not reserve, whatever the balance.
    pub(crate) no_money: Option<NoMoney>,
    pub(crate) session_ended: bool,
    pub(crate) pay_delay: Duration,
    pub(crate) issued: Vec<String>,
    pub(crate) states: Vec<(String, String)>,
    pub(crate) controls: Vec<ProcessorControls>,
    pub(crate) balance: BTreeMap<String, i64>,
    /// Key to wallet, movement and amount.
    pub(crate) holds: BTreeMap<String, (String, String, i64)>,
    pub(crate) released: Vec<(String, i64)>,
    pub(crate) fees: Vec<String>,
    pub(crate) alerts: Vec<String>,
    pub(crate) max_cards: Option<i64>,
    pub(crate) paid_product: bool,
    /// What the processor gives as the reference of a new card, if not its own.
    pub(crate) card_ref: Option<String>,
    pub(crate) child: bool,
    pub(crate) time_zone: Option<String>,
    /// Key of a booking to its shortfall, so that a repeat books nothing.
    pub(crate) booked: BTreeMap<String, i64>,
    /// Keys of the bookings in the order in which they were made or held.
    pub(crate) order: Vec<String>,
    pub(crate) stand_in_max: i64,
    /// References of the approvals that the processor got as declined, and as approved.
    pub(crate) declined: Vec<String>,
    pub(crate) approved: Vec<(String, i64, String)>,
    pub(crate) removed: Vec<String>,
    pub(crate) no_app: bool,
    pub(crate) no_topup: bool,
    /// Whether the outside card has paid; nothing means no answer.
    pub(crate) paid: Option<bool>,
    pub(crate) topped_up: BTreeMap<String, i64>,
    pub(crate) filed: std::collections::BTreeSet<String>,
    pub(crate) provisional: bool,
    pub(crate) credit_used: i64,
    pub(crate) provisioned: std::collections::BTreeSet<String>,
    pub(crate) fallback: Option<String>,
}

#[derive(Clone, Default)]
pub(crate) struct Fakes(pub(crate) Arc<Mutex<Outside>>);

impl Fakes {
    pub(crate) fn get(&self) -> MutexGuard<'_, Outside> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn said<T>(&self, value: T) -> Said<T> {
        if self.get().down {
            Said::Unconfirmed
        } else {
            Said::Done(value)
        }
    }
}

fn letter(c: char) -> char {
    c.to_digit(10)
        .map_or(c, |d| char::from(b'A' + u8::try_from(d).unwrap()))
}

fn ready<'a, T: Send + 'a>(value: T) -> Later<'a, T> {
    Box::pin(core::future::ready(value))
}

impl CardProcessor for Fakes {
    fn issue<'a>(&'a self, order: &'a Issue) -> Later<'a, Said<Issued>> {
        let key = order.key.to_string();
        self.get().issued.push(key.clone());
        let given = self.get().card_ref.clone();
        ready(self.said(Issued {
            connector: "sample".to_owned(),
            // The same key gives the same card.
            card_ref: given.unwrap_or_else(|| key.chars().map(letter).collect()),
            last_four: "0001".to_owned(),
            expiry_month: "2029-12".to_owned(),
            scheme: "sample".to_owned(),
        }))
    }

    fn activate<'a>(&'a self, _: &'a str, _: &'a Proof) -> Later<'a, Said<()>> {
        ready(self.said(()))
    }

    fn set_state<'a>(&'a self, card: &'a str, state: &'a str, _: &'a str) -> Later<'a, Said<()>> {
        if !self.get().down {
            self.get().states.push((card.to_owned(), state.to_owned()));
        }
        ready(self.said(()))
    }

    fn set_controls<'a>(&'a self, _: &'a str, c: &'a ProcessorControls) -> Later<'a, Said<()>> {
        if !self.get().down {
            self.get().controls.push(c.clone());
        }
        ready(self.said(()))
    }

    fn decline_online<'a>(&'a self, reference: &'a str) -> Later<'a, Said<()>> {
        if !self.get().down {
            let mut out = self.get();
            if !out.declined.iter().any(|d| d == reference) {
                out.declined.push(reference.to_owned());
            }
        }
        ready(self.said(()))
    }

    fn fall_back<'a>(&'a self, _: &'a str, _: &'a str) -> Later<'a, Said<()>> {
        ready(self.said(()))
    }

    fn start_provisioning<'a>(
        &'a self,
        key: &'a str,
        _: &'a str,
        wallet: &'a str,
        _: &'a str,
    ) -> Later<'a, Said<String>> {
        if wallet == "none" {
            return ready(Said::Refused);
        }
        self.get().provisioned.insert(key.to_owned());
        ready(self.said("ZGF0YQ==".to_owned()))
    }

    fn remove_token<'a>(&'a self, _: &'a str, token: &'a str) -> Later<'a, Said<()>> {
        if !self.get().down {
            self.get().removed.push(token.to_owned());
        }
        ready(self.said(()))
    }

    fn move_token<'a>(&'a self, _: &'a str, _: &'a str) -> Later<'a, Said<()>> {
        ready(self.said(()))
    }

    fn raise_dispute<'a>(&'a self, filing: &'a Filing) -> Later<'a, Said<Filed>> {
        if !self.get().down {
            assert!(filing.amount.minor_units() > 0 && !filing.clearing.is_empty());
            self.get().filed.insert(filing.key.clone());
        }
        ready(self.said(Filed {
            reference: format!("ref-{}", filing.key),
            deadline: Instant::from_unix_millis(NOW + 20 * 86_400_000).ok(),
            complete: filing.evidence.is_empty(),
        }))
    }

    fn add_evidence<'a>(&'a self, _: &'a str, documents: &'a [String]) -> Later<'a, Said<()>> {
        if documents.iter().any(|d| d == "bad") {
            return ready(Said::Refused);
        }
        ready(self.said(()))
    }

    fn withdraw_dispute<'a>(&'a self, _: &'a str) -> Later<'a, Said<()>> {
        ready(self.said(()))
    }

    fn start_session<'a>(
        &'a self,
        _: &'a str,
        _: bool,
        life: Duration,
    ) -> Later<'a, Said<Session>> {
        let millis = i64::try_from(life.as_millis()).unwrap();
        let end = if self.get().session_ended {
            NOW - 1_000
        } else {
            NOW + millis
        };
        ready(self.said(Session {
            token: "session-1".to_owned(),
            expires_at: Instant::from_unix_millis(end).unwrap(),
        }))
    }
}

impl Parties for Fakes {
    fn person(&self, party: PartyId) -> Later<'_, Option<Person>> {
        let child = self.get().child && party.to_string() == OTHER;
        ready(Some(Person {
            level: 2,
            name: "Ada Example".to_owned(),
            latin_name: None,
            child,
        }))
    }

    fn is_guardian(&self, guardian: PartyId, child: PartyId) -> Later<'_, bool> {
        let right = self.get().child && guardian.to_string() == PERSON;
        ready(right && child.to_string() == OTHER)
    }

    fn verified_address<'a>(&'a self, _: PartyId, address: &'a str) -> Later<'a, bool> {
        ready(address == "home" || address == "office")
    }

    fn has_app(&self, _: PartyId) -> Later<'_, bool> {
        ready(!self.get().no_app)
    }

    fn branch<'a>(&'a self, code: &'a str) -> Later<'a, bool> {
        ready(code == "central")
    }
}

impl Products for Fakes {
    fn all(&self) -> Vec<Product> {
        let classic = Product {
            code: "classic".to_owned(),
            kind: "wallet".to_owned(),
            forms: ["physical", "virtual", "single_use"]
                .map(str::to_owned)
                .to_vec(),
            min_level: 1,
            fee: self.get().paid_product.then(|| money("XAF", 500)),
            maximum: [Some(100_000), Some(200_000), Some(500_000)],
            switches: [true, false, true, true, false],
            blocked_categories: vec!["gambling".to_owned()],
            renews: true,
        };
        let debit = Product {
            code: "debit".to_owned(),
            kind: "debit".to_owned(),
            ..classic.clone()
        };
        vec![classic, debit]
    }

    fn funding<'a>(&'a self, reference: &'a str) -> Later<'a, Option<Funding>> {
        let (owner, currency) = match reference {
            WALLET => (PERSON, "XAF"),
            FINE_WALLET => (PERSON, "KWD"),
            "wal_01m8qedc00e008000000000002" => (OTHER, "XAF"),
            _ => return ready(None),
        };
        ready(Some(Funding {
            owner: PartyId::parse(owner).unwrap(),
            currency: Currency::parse(currency).unwrap(),
        }))
    }
}

pub(crate) fn money(currency: &str, minor: i64) -> Money {
    Money::new(Currency::parse(currency).unwrap(), minor)
}

impl Movements for Fakes {
    fn pay<'a>(&'a self, payment: &'a Payment) -> Later<'a, Reserved> {
        Box::pin(async move {
            let delay = self.get().pay_delay;
            let reserved = {
                let mut out = self.get();
                let wallet = payment.funding.clone();
                let held: i64 = out
                    .holds
                    .values()
                    .filter(|h| h.0 == wallet)
                    .map(|h| h.2)
                    .sum();
                let amount = payment.amount.minor_units();
                if out.silent_money {
                    Reserved::Unconfirmed
                } else if let Some(why) = out.no_money {
                    Reserved::Refused(why)
                } else if out.balance.get(&wallet).copied().unwrap_or(0) - held < amount {
                    Reserved::Refused(NoMoney::Funds)
                } else {
                    let movement = MOVEMENT.to_owned();
                    out.order.push(payment.key.clone());
                    out.holds
                        .insert(payment.key.clone(), (wallet, movement.clone(), amount));
                    Reserved::Held(movement)
                }
            };
            // The money is reserved before the answer is on its way.
            tokio::time::sleep(delay).await;
            reserved
        })
    }

    fn void<'a>(&'a self, key: &'a str) -> Later<'a, bool> {
        let mut out = self.get();
        let done = !out.down;
        if done {
            out.holds.remove(key);
        }
        ready(done)
    }

    fn release<'a>(&'a self, _: &'a str, amount: Money, key: &'a str) -> Later<'a, bool> {
        self.get()
            .released
            .push((key.to_owned(), amount.minor_units()));
        ready(true)
    }

    fn book<'a>(&'a self, booking: &'a Booking) -> Later<'a, Booked> {
        let mut out = self.get();
        if out.down {
            return ready(Booked::Unconfirmed);
        }
        let shortfall = if let Some(first) = out.booked.get(&booking.key) {
            *first
        } else {
            let wallet = booking.funding.clone();
            // The captured hold is money for this booking; other holds are not.
            let captured = booking.hold.as_ref().and_then(|h| out.holds.remove(h));
            let held: i64 = out
                .holds
                .values()
                .filter(|h| h.0 == wallet)
                .map(|h| h.2)
                .sum();
            let balance = out.balance.get(&wallet).copied().unwrap_or(0);
            let amount = booking.amount.minor_units();
            let taken = amount.min((balance - held).max(0));
            out.balance.insert(wallet, balance - taken);
            out.booked.insert(booking.key.clone(), amount - taken);
            out.order.push(booking.key.clone());
            drop(captured);
            amount - taken
        };
        ready(Booked::Done {
            movement: MOVEMENT.to_owned(),
            shortfall,
        })
    }

    fn approve_online<'a>(&'a self, order: &'a OnlineOrder) -> Later<'a, Said<()>> {
        let down = self.get().down;
        if !down {
            let shown = (order.approval_ref.clone(), order.amount.minor_units());
            // The same key sends once.
            let shown = (shown.0, shown.1, order.merchant_ref.clone());
            let mut out = self.get();
            if !out.approved.contains(&shown) {
                out.approved.push(shown);
            }
        }
        ready(self.said(()))
    }

    fn quote_topup<'a>(&'a self, _: &'a str, amount: Money) -> Later<'a, Said<Money>> {
        if self.get().no_topup {
            return ready(Said::Refused);
        }
        let fee = Money::new(amount.currency(), 10);
        ready(self.said(fee))
    }

    fn enquire_topup<'a>(&'a self, _: &'a str) -> Later<'a, Said<bool>> {
        let paid = self.get().paid;
        ready(paid.map_or(Said::Unconfirmed, Said::Done))
    }

    fn credit_topup<'a>(
        &'a self,
        key: &'a str,
        _: &'a str,
        amount: Money,
        _: Money,
    ) -> Later<'a, bool> {
        self.get()
            .topped_up
            .insert(key.to_owned(), amount.minor_units());
        ready(true)
    }

    fn credit_used(&self, _: PartyId) -> Later<'_, Option<i64>> {
        ready(Some(self.get().credit_used))
    }

    fn reserve_fee<'a>(&'a self, card: CardId, _: &'a str, _: Money) -> Later<'a, bool> {
        self.get().fees.push(format!("reserve {card}"));
        ready(!self.get().silent_money)
    }

    fn book_fee(&self, card: CardId) -> Later<'_, bool> {
        self.get().fees.push(format!("book {card}"));
        ready(true)
    }

    fn release_fee(&self, card: CardId) -> Later<'_, bool> {
        self.get().fees.push(format!("release {card}"));
        ready(true)
    }
}

impl Alerts for Fakes {
    fn raise(&self, code: &'static str, _: &str) {
        self.get().alerts.push(code.to_owned());
    }
}

impl Configuration for Fakes {
    fn settings(&self) -> Settings {
        let mut settings = Settings::defaults("XA");
        if let Some(most) = self.get().max_cards {
            settings.max_per_person = most;
        }
        if let Some(zone) = &self.get().time_zone {
            settings.time_zone.clone_from(zone);
        }
        if let Some(method) = &self.get().fallback {
            settings.online_fallback.clone_from(method);
        }
        settings.topup_day_max = 2_000_000;
        settings.topup_card_max = 1_000_000;
        settings.new_card_max = 3_000;
        if self.get().provisional {
            settings.provisional_credit = Some(Duration::from_secs(0));
        }
        settings.stand_in_payment_max = self.get().stand_in_max;
        settings.stand_in_day_max = self.get().stand_in_max;
        settings
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The vault of accounts outside, the guard and the external system, as a test scripts them.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use kit_contract::{Code, EntityRef};
use kit_db::{DbError, Tx, Work};
use kit_ids::{Instant, MovementId, OutsideAccountId, PartyId};
use kit_money::{Currency, Money};
use movement::{
    Answer, Class, Departure, Fault, Gate, Movement, MovementAmountMode, MovementEndpoint,
    MovementEndpointKind, MovementQuote, Network, Payee, Payees, Permission, QuoteRequest, Request,
    Route, Ruling, SendRules, Silence, op,
};

use crate::world::{Person, World, code, key, money};

/// What the external system says to one sending or enquiry. Silence while nothing is queued.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Say {
    Silence,
    Is(Class),
    OtherKey(Class),
    OtherAmount(Class),
    OtherCurrency(Class),
    OtherConnector(Class),
}

pub(crate) const BANK: &str = "bank-1";
pub(crate) const MINUTE: i64 = 60_000;

pub(crate) struct Sea {
    pub(crate) payees: Mutex<BTreeMap<[u8; 16], (PartyId, Payee)>>,
    /// Saved accounts at billers.
    pub(crate) billers: Mutex<BTreeMap<[u8; 16], (PartyId, Payee)>>,
    /// The reference that the external system gives with its answers.
    pub(crate) reference: Mutex<String>,
    pub(crate) shut: AtomicBool,
    /// Whether the guard refuses for good.
    pub(crate) refuses: AtomicBool,
    pub(crate) permits: AtomicU32,
    /// Which of the two outbound types is quoted.
    pub(crate) instant: AtomicBool,
    /// The end of every permission; the clock of a test starts on 2026-03-10.
    pub(crate) until: Mutex<&'static str>,
    pub(crate) rules: Mutex<SendRules>,
    pub(crate) send_says: Mutex<VecDeque<Say>>,
    pub(crate) ask_says: Mutex<VecDeque<Say>>,
    /// Every request that has left.
    pub(crate) sent: Mutex<Vec<(MovementId, [u8; 16], i64)>>,
    /// The requests whose answers speak of the currency abroad.
    pub(crate) abroad: Mutex<BTreeSet<[u8; 16]>>,
    /// Whether receivers abroad are now paid in the home currency.
    pub(crate) paid_home: AtomicBool,
    /// Signed statements and references of evidence by their text.
    pub(crate) papers: Mutex<BTreeMap<String, Answer>>,
}

pub(crate) fn route(connector: &str, cost: i64, available: bool) -> Route {
    Route {
        connector: connector.to_owned(),
        network: format!("net-of-{connector}"),
        available,
        cut_off: false,
        cost,
        seconds: 10,
        amounts: (1, 1_000_000_000),
        not_found_after_ms: 2 * MINUTE,
        kept_for_ms: 30 * 24 * 60 * MINUTE,
    }
}

impl Default for Sea {
    fn default() -> Self {
        Self {
            payees: Mutex::default(),
            billers: Mutex::default(),
            reference: Mutex::new("ref-1".to_owned()),
            shut: AtomicBool::new(false),
            refuses: AtomicBool::new(false),
            permits: AtomicU32::new(0),
            instant: AtomicBool::new(false),
            until: Mutex::new("2026-03-10T09:01:00.000Z"),
            rules: Mutex::new(SendRules {
                routes: vec![route("bank-9", 1, false), route(BANK, 5, true)],
                deadline_ms: 400 * 24 * 60 * MINUTE,
                send_window_ms: 60 * MINUTE,
                enquiry_ms: vec![5_000, 15_000, MINUTE],
                unknown_alert_ms: 15 * MINUTE,
            }),
            send_says: Mutex::default(),
            ask_says: Mutex::default(),
            sent: Mutex::default(),
            papers: Mutex::default(),
            abroad: Mutex::default(),
            paid_home: AtomicBool::new(false),
        }
    }
}

/// What a partner abroad says of a request: the same in its currency; in the home currency
/// where it is told to name another one.
fn of_abroad(said: Option<Answer>, say: Say) -> Option<Answer> {
    let code = if matches!(say, Say::OtherCurrency(_)) {
        "ETB"
    } else {
        "USD"
    };
    said.map(|mut answer| {
        let units = answer.amount.minor_units();
        answer.amount = Money::new(Currency::parse(code).unwrap(), units);
        answer
    })
}

pub(crate) fn answer(say: Say, request: Request<'_>, amount: i64) -> Option<Answer> {
    let etb = Currency::parse("ETB").unwrap();
    let mut answer = Answer {
        connector: request.connector.to_owned(),
        request_key: request.request_key,
        amount: Money::new(etb, amount),
        class: Class::Unknown,
        network_ref: Some("ref-1".to_owned()),
        proof: [3; 32],
    };
    answer.class = match say {
        Say::Silence => return None,
        Say::Is(class) => class,
        Say::OtherKey(class) => {
            answer.request_key[15] ^= 1;
            class
        }
        Say::OtherAmount(class) => {
            answer.amount = Money::new(etb, amount + 1);
            class
        }
        Say::OtherCurrency(class) => {
            answer.amount = Money::new(Currency::parse("USD").unwrap(), amount);
            class
        }
        Say::OtherConnector(class) => {
            "bank-2".clone_into(&mut answer.connector);
            class
        }
    };
    Some(answer)
}

impl Sea {
    fn said(&self, say: Say, request: Request<'_>, amount: i64) -> Option<Answer> {
        let mut answer = answer(say, request, amount)?;
        answer.network_ref = Some(self.reference.lock().unwrap().clone());
        Some(answer)
    }
}

impl Payees for Sea {
    fn payee<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        owner: PartyId,
        account: OutsideAccountId,
    ) -> Work<'t, Option<Payee>, DbError> {
        let found = self
            .payees
            .lock()
            .unwrap()
            .get(&account.to_bytes())
            .cloned();
        let found = found.filter(|(of, _)| *of == owner).map(|(_, payee)| payee);
        Box::pin(async move { Ok(found) })
    }

    fn abroad<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        owner: PartyId,
        account: OutsideAccountId,
    ) -> Work<'t, Option<(Payee, kit_money::Currency)>, DbError> {
        let currency = if self.paid_home.load(Ordering::SeqCst) {
            crate::world::etb()
        } else {
            crate::fixtures::usd()
        };
        let found = self.payee(tx, owner, account);
        Box::pin(async move { Ok(found.await?.map(|payee| (payee, currency))) })
    }

    fn biller_account<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        owner: PartyId,
        account: OutsideAccountId,
    ) -> Work<'t, Option<Payee>, DbError> {
        let found = self
            .billers
            .lock()
            .unwrap()
            .get(&account.to_bytes())
            .cloned();
        let found = found.filter(|(of, _)| *of == owner).map(|(_, payee)| payee);
        Box::pin(async move { Ok(found) })
    }
}

impl Gate for Sea {
    fn permit<'a>(&'a self, _: &'a Departure) -> Work<'a, Option<Ruling>, kit_contract::Refused> {
        let shut = self.shut.load(Ordering::SeqCst);
        let nth = self.permits.fetch_add(1, Ordering::SeqCst);
        let mut id = [0; 16];
        id[..4].copy_from_slice(&nth.to_be_bytes());
        let mut permit = id;
        permit[15] = 1;
        let not_after = Instant::parse(*self.until.lock().unwrap()).unwrap();
        let given = Permission {
            instruction: id,
            permit,
            not_after_ms: not_after.unix_millis(),
        };
        let ruling = if self.refuses.load(Ordering::SeqCst) {
            Ruling::Refused
        } else {
            Ruling::Permitted(given)
        };
        Box::pin(async move { Ok((!shut).then_some(ruling)) })
    }
}

impl Network for Sea {
    fn send<'a>(
        &'a self,
        request: Request<'a>,
        departure: &'a Departure,
        _: Permission,
    ) -> Work<'a, Answer, Silence> {
        let amount = departure.amount.minor_units();
        self.sent
            .lock()
            .unwrap()
            .push((request.movement, request.request_key, amount));
        let say = self.send_says.lock().unwrap().pop_front();
        let say = say.unwrap_or(Say::Silence);
        let mut said = answer(say, request, amount);
        if departure.amount.currency().code() != "ETB" {
            self.abroad.lock().unwrap().insert(request.request_key);
            said = of_abroad(said, say);
        }
        Box::pin(async move { said.ok_or(Silence) })
    }

    fn enquire<'a>(&'a self, request: Request<'a>) -> Work<'a, Answer, Silence> {
        let found = self
            .sent
            .lock()
            .unwrap()
            .iter()
            .find(|sent| sent.1 == request.request_key)
            .map(|sent| sent.2);
        let say = self.ask_says.lock().unwrap().pop_front();
        let mut say = say.unwrap_or(Say::Silence);
        // What never arrived is not known, whatever the test would say of it.
        if found.is_none() && !matches!(say, Say::Silence) {
            say = Say::Is(Class::NotKnown);
        }
        let mut said = self.said(say, request, found.unwrap_or(0));
        if self.abroad.lock().unwrap().contains(&request.request_key) {
            said = of_abroad(said, say);
        }
        Box::pin(async move { said.ok_or(Silence) })
    }

    fn read(&self, _: &str, statement: &str) -> Option<Answer> {
        self.papers.lock().unwrap().get(statement).cloned()
    }

    fn evidence<'a>(
        &'a self,
        _: Request<'a>,
        reference: &'a str,
    ) -> Work<'a, Option<Answer>, Silence> {
        let found = self.papers.lock().unwrap().get(reference).cloned();
        Box::pin(async move { Ok(found) })
    }
}

impl World {
    /// Saves an account outside for this person and answers its ID.
    pub(crate) fn payee(&self, who: &Person) -> OutsideAccountId {
        let id = OutsideAccountId::new(&*self.clock, &*self.random);
        let payee = Payee {
            account: "BANKXXAA 1000123456789".to_owned(),
            name: "Abebe \"B\"".to_owned(),
        };
        let mut payees = self.outside.sea.payees.lock().unwrap();
        payees.insert(id.to_bytes(), (who.party, payee));
        id
    }

    pub(crate) async fn quote_out(
        &self,
        who: &Person,
        to: OutsideAccountId,
        units: i64,
    ) -> Result<MovementQuote, Fault> {
        let endpoint = |kind, reference: String| MovementEndpoint {
            kind,
            reference: Some(EntityRef::parse(&reference).unwrap()),
            account_id: None,
            account_code: None,
        };
        let request = QuoteRequest {
            movement_type: code(if self.outside.sea.instant.load(Ordering::SeqCst) {
                "instant_out"
            } else {
                "bank_transfer_out"
            }),
            source: endpoint(MovementEndpointKind::Wallet, who.wallet.to_string()),
            destination: endpoint(MovementEndpointKind::ExternalAccount, to.to_string()),
            amount_mode: MovementAmountMode::Send,
            amount: money(units),
            parts: Vec::new(),
            structured_reference: None::<Code>,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
            counter: None,
            counter_receiver: None,
        };
        let admitted = self
            .admitted::<op::Quote>(who, None, key(self.next()))
            .unwrap();
        let quoted = self
            .engine
            .quote(&mut self.context(), &admitted, request)
            .await?;
        Ok(quoted.quote)
    }

    /// Sends money to a new account outside and answers the movement as it then stands.
    pub(crate) async fn send_out(&self, who: &Person, units: i64) -> Movement {
        let to = self.payee(who);
        let quote = self.quote_out(who, to, units).await.unwrap();
        self.submit(who, &quote, key(self.next()), true)
            .await
            .unwrap()
    }

    pub(crate) fn at(&self, instant: &str) {
        self.clock.set(Instant::parse(instant).unwrap());
    }

    /// One run of the job.
    pub(crate) async fn work(&self) {
        self.engine
            .resume(&mut self.context(), i64::MAX / 2, 50)
            .await
            .unwrap();
    }

    pub(crate) fn state_of(&self, movement: &Movement) -> String {
        let id = uuid(movement.movement_id);
        self.db
            .ask(&format!(
                "SELECT state FROM movement.movement WHERE id = '{id}'"
            ))
            .trim()
            .to_owned()
    }

    /// Booked minus nothing: what is held of this wallet, as the difference.
    pub(crate) fn number(&self, question: &str) -> i64 {
        self.db.ask(question).trim().parse().unwrap()
    }
}

pub(crate) fn uuid(id: MovementId) -> String {
    let hex = id.to_bytes().iter().fold(String::new(), |mut hex, byte| {
        write!(hex, "{byte:02x}").unwrap();
        hex
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

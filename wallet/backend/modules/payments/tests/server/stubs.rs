// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other parts, played by a test: every answer can be set, also a hostile one.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use kit_contract::{Admitted, Declared, Halted, Refusal, Wire};
use kit_errors::GeneralError;
use kit_ids::{CalendarDate, PartyId, WalletId};
use kit_money::{Currency, Money};
use payments::{
    Answered, AutoTerms, BillFound, BillerPayment, Billers, DebitMandated, DebitNews, DebitOrder,
    DebitSent, DebitTerms, Debits, Down, Holder, ImportedBiller, ImportedProduct, Mandated,
    Mandates, Merchants, Messages, MovementNews, Operator, Outlets, Parties, PaymentError,
    PaymentQuote, PaymentSource, Payments, ProgramTerms, QuoteAsk, Quoted, Resolved, Rules, RunAsk,
    RunRefusal, RunSent, Seat, ServeAsk, Settings, Staff, Standing,
};
use serde_json::json;

/// What the parts say. A test changes it at any time.
#[derive(Default)]
pub(crate) struct Says {
    pub(crate) billers: Vec<ImportedBiller>,
    pub(crate) own: Vec<ImportedBiller>,
    pub(crate) products: Vec<ImportedProduct>,
    pub(crate) holders: BTreeMap<String, Option<Holder>>,
    pub(crate) bills: BTreeMap<String, BillFound>,
    pub(crate) operators: BTreeMap<String, Operator>,
    pub(crate) payments: BTreeMap<String, BillerPayment>,
    pub(crate) standing: BTreeMap<String, Standing>,
    pub(crate) references: BTreeMap<String, String>,
    pub(crate) notes: BTreeMap<String, String>,
    /// What a code leads to; unknown codes cannot be paid.
    pub(crate) codes: BTreeMap<String, Resolved>,
    /// Mandates that were put, and whether each is in force.
    pub(crate) mandates: BTreeMap<String, bool>,
    pub(crate) ended: Vec<String>,
    /// The program of each mandate that was put for one.
    pub(crate) programs: BTreeMap<String, ProgramTerms>,
    /// What was asked for a program, and what it had signed.
    pub(crate) orders: Vec<(String, u32)>,
    /// Why a run gets no quote.
    pub(crate) no_quote: Option<RunRefusal>,
    /// What a quote of a run charges on top.
    pub(crate) run_charge: i64,
    /// What movement says to the sending of a run; taken where nothing is set.
    pub(crate) sending: Option<RunSent>,
    /// Every sending: the key and the quote.
    pub(crate) sends: Vec<([u8; 16], String)>,
    /// Parties that are not `active`.
    pub(crate) inactive: Vec<String>,
    /// What was sent: `(number, token)`.
    pub(crate) sent: Vec<(String, String)>,
    pub(crate) late: Vec<String>,
    /// Keys of debits that were submitted, and of returns.
    pub(crate) debits: Vec<[u8; 16]>,
    pub(crate) returns: Vec<[u8; 16]>,
    /// The next answers of a submission are lost.
    pub(crate) debit_lost: u32,
    /// Movement refuses a debit for missing funds.
    pub(crate) debit_unfunded: bool,
    /// The next answers to a return, or to a refusal at the network, are lost.
    pub(crate) return_lost: u32,
    pub(crate) network_lost: u32,
    /// Refusals at the network, by reference and reason.
    pub(crate) refused_at_network: Vec<(String, String)>,
    pub(crate) debit_news: Vec<DebitNews>,
    /// What each executed debit told: the person, the amount and the day.
    pub(crate) debit_told: Vec<(String, i64, String)>,
    /// What the customer chose as the largest debit, and how often that has no answer.
    pub(crate) own_debit_max: Option<i64>,
    pub(crate) own_debit_lost: u32,
    /// Available money.
    pub(crate) available: Option<i64>,
    /// What the calendar answers for the notice of a debit; today without it.
    pub(crate) notice_until: Option<String>,
    /// Results that were sent: the purchase and whether it was paid.
    pub(crate) results: Vec<(String, bool)>,
    pub(crate) alerts: Vec<&'static str>,
    pub(crate) asks: Vec<QuoteAsk>,
    pub(crate) quotes: BTreeMap<[u8; 16], u32>,
    /// What the outlet was asked: airtime or a bill, and amount, fees and taxes to record.
    pub(crate) served: Vec<(bool, Option<[i64; 3]>)>,
    /// The outlet may not serve.
    pub(crate) outlet_shut: bool,
    /// Changes the quote before it is returned.
    pub(crate) twist: Option<fn(&mut Quoted)>,
}

pub(crate) struct Stub {
    pub(crate) says: Mutex<Says>,
    pub(crate) rules: Mutex<Rules>,
    /// No biller answers.
    pub(crate) down: AtomicBool,
    /// How long a biller takes, in milliseconds.
    pub(crate) slow: AtomicU32,
    /// Messages cannot be sent.
    pub(crate) mute: AtomicBool,
    /// How often a biller was asked about a reference or a number.
    pub(crate) asked: AtomicU32,
}

fn seconds(n: u64) -> Duration {
    Duration::from_secs(n)
}

pub(crate) fn rules() -> Rules {
    Rules {
        catalogue_refresh: seconds(86_400),
        debits_allowed: true,
        debits_without_confirmation: false,
        debit_refund_days: 56,
        debit_unauthorised_months: 13,
        debit_max: 100_000,
        debit_notice_days: 1,
        catalogue_max_removal: 10,
        lookup_timeout: seconds(2),
        lookups_per_hour: 30,
        bill_lifetime: seconds(900),
        failure_share: 20,
        minimum_sample: 20,
        biller_window: seconds(3_600),
        token_retries: vec![seconds(5), seconds(30), seconds(120), seconds(600)],
        token_then: seconds(1_800),
        token_alert_age: seconds(1_800),
        token_retention: seconds(730 * 86_400),
        resends_per_day: 5,
        reminder_lead_days: 3,
        favourites_max: 20,
        new_merchant_age_days: 30,
        tip_max_percent: 30,
        programs_max: 2,
        program_answer_time: seconds(900),
        auto_pay_notice_days: 2,
        auto_pay_minute: 360,
        auto_pay_retry_minutes: vec![720, 1_080],
        auto_pay_pause_after: 3,
        minute_of_day: 600,
        saved_list_max: 500,
        favourite_list_max: 100,
        token_missing_retry: seconds(86_400),
        today: "2026-12-01".to_owned(),
        languages: vec!["en".to_owned()],
    }
}

impl Stub {
    pub(crate) fn new() -> Self {
        Self {
            says: Mutex::new(Says::default()),
            rules: Mutex::new(rules()),
            down: AtomicBool::new(false),
            slow: AtomicU32::new(0),
            mute: AtomicBool::new(false),
            asked: AtomicU32::new(0),
        }
    }

    pub(crate) fn set<T>(&self, change: impl FnOnce(&mut Says) -> T) -> T {
        change(&mut self.says.lock().unwrap())
    }

    async fn biller(&self) -> Answered<()> {
        let slow = self.slow.load(Ordering::Relaxed);
        if slow > 0 {
            tokio::time::sleep(Duration::from_millis(slow.into())).await;
        }
        (!self.down.load(Ordering::Relaxed))
            .then_some(())
            .ok_or(Down)
    }
}

impl Billers for Stub {
    async fn list_billers(&self) -> Answered<Vec<ImportedBiller>> {
        self.biller().await?;
        Ok(self.set(|s| s.billers.clone()))
    }

    async fn list_products(&self) -> Answered<Vec<ImportedProduct>> {
        self.biller().await?;
        Ok(self.set(|s| s.products.clone()))
    }

    async fn validate_reference(&self, _: &str, reference: &str) -> Answered<Option<Holder>> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.biller().await?;
        let known = Holder {
            reference: reference.to_owned(),
            name: None,
        };
        Ok(self.set(|s| s.holders.get(reference).cloned().unwrap_or(Some(known))))
    }

    async fn get_bill(&self, _: &str, reference: &str) -> Answered<BillFound> {
        self.biller().await?;
        Ok(self.set(|s| {
            s.bills
                .get(reference)
                .cloned()
                .unwrap_or(BillFound::Unknown)
        }))
    }

    async fn operator_of(&self, number: &str) -> Answered<Option<Operator>> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        self.biller().await?;
        Ok(self.set(|s| s.operators.get(number).cloned()))
    }

    async fn get_payment(&self, movement_id: &str) -> Answered<Option<BillerPayment>> {
        self.biller().await?;
        Ok(self.set(|s| s.payments.get(movement_id).cloned()))
    }
}

/// The quote that movement would give for this ask.
fn quoted(number: u32, ask: &QuoteAsk) -> Quoted {
    let id = format!("qte_01m8qedc00e00800000000{number:04}");
    let amount = ask.amount.write();
    let act = match ask.movement_type {
        "airtime_purchase" => "payment_airtime",
        "merchant_payment" => "payment_shop",
        _ => "payment_bill",
    };
    let value = json!({
        "quoteId": id, "movementType": ask.movement_type, "amount": amount,
        "received": amount, "total": amount, "arrivesFrom": "2026-12-01T09:15:04.120Z",
        "arrivesTo": "2026-12-01T09:15:04.120Z", "approvalLevel": "session",
        "content": {"v": "1", "act": act, "ref": id, "until": "2099-01-01T00:00:00.000Z"},
        "expiresAt": "2099-01-01T00:00:00.000Z",
    });
    Quoted {
        source: ask.source.clone(),
        biller_id: ask.biller_id.clone(),
        shop: ask.shop.clone(),
        tip: ask.tip,
        quote: PaymentQuote::accept(value).unwrap(),
    }
}

impl Payments for Stub {
    async fn quote<O: Declared>(
        &self,
        _: &Admitted<O>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        tokio::task::yield_now().await;
        Ok(self.set(|s| {
            s.asks.push(ask.clone());
            let next = u32::try_from(s.quotes.len()).unwrap() + 1;
            let number = *s.quotes.entry(key).or_insert(next);
            let mut quote = quoted(number, ask);
            if let Some(twist) = s.twist {
                twist(&mut quote);
            }
            quote
        }))
    }

    async fn standing(&self, quote_id: &str) -> Answered<Standing> {
        let open = Standing {
            movement: None,
            may_follow: false,
        };
        Ok(self.set(|s| s.standing.get(quote_id).cloned().unwrap_or(open)))
    }
}

/// The agent to whom the float of the outlet belongs.
pub(crate) const AGENT: &str = "pty_01jv000000e00800000000000s";
/// The float of the outlet.
pub(crate) const FLOAT: &str = "wal_01m8qedc00e008000000000009";

impl Outlets for Stub {
    async fn serve(&self, _: [u8; 16], ask: &ServeAsk) -> Result<Seat, Halted> {
        tokio::task::yield_now().await;
        let quote = ask.quote.as_ref();
        let sums = quote.map(|q| [q.amount, q.fee, q.tax].map(|money| money.minor_units()));
        let shut = self.set(|s| {
            s.served.push((ask.airtime, sums));
            s.outlet_shut
        });
        if shut {
            return Err(Refusal::<PaymentError>::from(GeneralError::NotAllowed).into());
        }
        Ok(Seat {
            outlet: ask.counter.outlet_id,
            agent: PartyId::parse(AGENT).unwrap(),
            number: "1042".to_owned(),
            name: "A shop".to_owned(),
            float: WalletId::parse(FLOAT).unwrap(),
        })
    }
}

impl Merchants for Stub {
    async fn resolve_code(&self, code: &str) -> Answered<Resolved> {
        self.biller().await?;
        Ok(self.set(|s| s.codes.get(code).cloned().unwrap_or(Resolved::NotPayable)))
    }
}

impl Mandates for Stub {
    async fn put_mandate<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &AutoTerms,
    ) -> Result<Mandated, Halted> {
        let session = admitted.evidence().session().unwrap();
        let party_id = session.party().to_string();
        Ok(self.set(|s| {
            let mandate_id = format!("mnd_01m8qedc00e00800000000{:04}", s.mandates.len() + 1);
            s.mandates.insert(mandate_id.clone(), true);
            Mandated {
                mandate_id,
                party_id,
                owner: "payments".to_owned(),
                terms: terms.clone(),
            }
        }))
    }

    async fn put_program<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        terms: &ProgramTerms,
    ) -> Result<(String, String), Halted> {
        let session = admitted.evidence().session().unwrap();
        let mandate = terms.mandate_id.to_string();
        self.set(|s| {
            s.mandates.insert(mandate.clone(), true);
            s.programs.insert(mandate, terms.clone());
        });
        Ok((session.party().to_string(), "payments".to_owned()))
    }

    async fn mandate_active(&self, mandate_id: &str) -> Answered<bool> {
        Ok(self.set(|s| s.mandates.get(mandate_id).copied().unwrap_or(false)))
    }

    async fn end_mandate(&self, mandate_id: &str) -> Answered<()> {
        self.set(|s| {
            s.mandates.insert(mandate_id.to_owned(), false);
            s.ended.push(mandate_id.to_owned());
        });
        Ok(())
    }

    async fn quote_run(&self, key: [u8; 16], ask: &RunAsk) -> Result<Quoted, RunRefusal> {
        tokio::task::yield_now().await;
        self.set(|s| {
            if let Some(order) = &ask.order {
                let order = order.order_id.as_str().to_owned();
                s.orders.push((order, ask.execution));
            }
            if let Some(refusal) = s.no_quote {
                return Err(refusal);
            }
            let next = u32::try_from(s.quotes.len()).unwrap() + 1;
            let number = *s.quotes.entry(key).or_insert(next);
            let mut quoted = quoted(number, &ask.quote);
            if s.run_charge > 0 {
                let mut value = quoted.quote.write();
                let total = ask.quote.amount.minor_units() + s.run_charge;
                value["total"] = money(total).write();
                value["charges"] = json!([{"code": "fee", "payer": "source", "amount": money(s.run_charge).write()}]);
                quoted.quote = PaymentQuote::accept(value).unwrap();
            }
            Ok(quoted)
        })
    }

    async fn submit_run(&self, key: [u8; 16], _: &RunAsk, quote_id: &str) -> RunSent {
        self.set(|s| {
            s.sends.push((key, quote_id.to_owned()));
            let answer = s.sending.unwrap_or(RunSent::Taken);
            if answer == RunSent::Taken {
                let movement = format!("mov_01m8qedc00e00800000000{:04}", s.sends.len());
                let standing = Standing {
                    movement: Some((movement, MovementNews::Started)),
                    may_follow: true,
                };
                s.standing.entry(quote_id.to_owned()).or_insert(standing);
            }
            answer
        })
    }
}

impl Parties for Stub {
    async fn source_currency(&self, _: &str, source: &PaymentSource) -> Answered<Option<Currency>> {
        let own = match source {
            PaymentSource::WalletId(id) => !id.to_string().ends_with('9'),
            PaymentSource::AccountId(id) => !id.as_str().ends_with('9'),
        };
        Ok(own.then(|| Currency::parse("ETB").unwrap()))
    }

    async fn active(&self, party: &str) -> Answered<bool> {
        Ok(self.set(|s| !s.inactive.iter().any(|p| p == party)))
    }

    async fn phones(&self, _: &str) -> Answered<Vec<String>> {
        Ok(vec!["+999911000001".to_owned()])
    }

    async fn put_reference(&self, party: &str, value: &str, _: [u8; 16]) -> Answered<String> {
        Ok(self.set(|s| {
            let held = format!("{party}|{value}");
            let found = s.references.iter().find(|(_, v)| **v == held);
            if let Some((id, _)) = found {
                return id.clone();
            }
            let id = format!("xac_01m8qedc00e00800000000{:04}", s.references.len());
            s.references.insert(id.clone(), held);
            id
        }))
    }

    async fn reference(&self, reference: &str) -> Answered<Option<String>> {
        let held = self.set(|s| s.references.get(reference).cloned());
        Ok(held.and_then(|h| h.split_once('|').map(|(_, v)| v.to_owned())))
    }

    async fn put_note(&self, _: &str, text: &str, _: [u8; 16]) -> Answered<String> {
        Ok(self.set(|s| {
            let id = format!("nte_01m8qedc00e00800000000{:04}", s.notes.len());
            s.notes.insert(id.clone(), text.to_owned());
            id
        }))
    }

    async fn notes(&self, references: &[&str]) -> Answered<Vec<Option<String>>> {
        Ok(self.set(|s| {
            references
                .iter()
                .map(|r| s.notes.get(*r).cloned())
                .collect()
        }))
    }
}

impl Messages for Stub {
    async fn send_token(
        &self,
        _: &str,
        number: &str,
        _: &str,
        token: &str,
        _: [u8; 16],
    ) -> Answered<()> {
        if self.mute.load(Ordering::Relaxed) {
            return Err(Down);
        }
        self.set(|s| s.sent.push((number.to_owned(), token.to_owned())));
        Ok(())
    }

    async fn payment_result(
        &self,
        _: &str,
        purchase_id: &str,
        paid: bool,
        _: [u8; 16],
    ) -> Answered<()> {
        if self.mute.load(Ordering::Relaxed) {
            return Err(Down);
        }
        self.set(|s| s.results.push((purchase_id.to_owned(), paid)));
        Ok(())
    }

    async fn debit_news(
        &self,
        party: &str,
        news: DebitNews,
        name: &str,
        amount: Money,
        day: &str,
        _: [u8; 16],
    ) -> Answered<()> {
        assert!(name.starts_with("nte_"), "the name goes as a reference");
        self.set(|s| {
            if news == DebitNews::Executed {
                let told = (party.to_owned(), amount.minor_units(), day.to_owned());
                s.debit_told.push(told);
            }
            s.debit_news.push(news);
        });
        Ok(())
    }

    async fn token_late(&self, _: &str, purchase_id: &str, _: [u8; 16]) -> Answered<()> {
        self.set(|s| s.late.push(purchase_id.to_owned()));
        Ok(())
    }
}

impl Settings for Stub {
    fn rules(&self) -> Rules {
        self.rules.lock().unwrap().clone()
    }

    async fn own_debit_max(&self, _: &str) -> Answered<Option<i64>> {
        if self.set(|s| core::mem::replace(&mut s.own_debit_lost, 0)) > 0 {
            return Err(Down);
        }
        Ok(self.set(|s| s.own_debit_max))
    }

    async fn notice_until(&self, today: CalendarDate, _: u16) -> Answered<CalendarDate> {
        let until = self.set(|s| s.notice_until.clone());
        Ok(until.map_or(today, |day| CalendarDate::parse(&day).unwrap()))
    }

    async fn own_billers(&self) -> Answered<Vec<ImportedBiller>> {
        Ok(self.set(|s| s.own.clone()))
    }
}

impl Staff for Stub {
    async fn alert(&self, code: &'static str) {
        self.set(|s| s.alerts.push(code));
    }
}

/// A biller as a connector would list it: kind `bill`, one field of 6 to 12 digits.
pub(crate) fn biller(code: &str, name: &str) -> ImportedBiller {
    let shown = json!({
        "billerId": "bil_01m8qedc00e008000000000001",
        "source": "PAYMENT_BILLER_SOURCE_CONNECTOR", "kind": "PAYMENT_KIND_BILL",
        "names": [{"language": "en", "text": name}], "category": "utility", "region": "north",
        "state": "PAYMENT_BILLER_STATE_ACTIVE",
        "amountRule": {"kind": "PAYMENT_AMOUNT_RULE_KIND_FIXED"},
        "fields": [{"key": "account", "labels": [{"language": "en", "text": "Account"}],
            "type": "PAYMENT_FIELD_TYPE_DIGITS", "minLength": 6, "maxLength": 12,
            "checkRule": "PAYMENT_CHECK_RULE_NONE", "identifies": true}],
        "readsBill": true,
    });
    ImportedBiller {
        external_code: code.to_owned(),
        fee_rule_ref: None,
        currency: Currency::parse("ETB").unwrap(),
        shown: payments::PaymentBiller::accept(shown).unwrap(),
    }
}

pub(crate) fn money(minor_units: i64) -> Money {
    Money::new(Currency::parse("ETB").unwrap(), minor_units)
}

impl Debits for Stub {
    async fn holder(&self, account: &str) -> Answered<Option<String>> {
        Ok((account == "acct-1").then(|| kit_contract::testing::PERSON.to_owned()))
    }

    async fn available(&self, _: &str, _: &str) -> Answered<i64> {
        Ok(self.set(|s| s.available.unwrap_or(1_000_000)))
    }

    async fn put_debit_mandate<O: Declared>(
        &self,
        _: &Admitted<O>,
        terms: &DebitTerms,
    ) -> Result<DebitMandated, Halted> {
        Ok(DebitMandated {
            mandate_id: terms.mandate_id.clone(),
            party_id: terms.party_id.clone(),
            owner: "payments".to_owned(),
        })
    }

    async fn execute_debit(&self, key: [u8; 16], _: &DebitOrder) -> DebitSent {
        self.set(|s| {
            s.debits.push(key);
            if s.debit_lost > 0 {
                s.debit_lost -= 1;
                return DebitSent::Unknown;
            }
            if s.debit_unfunded {
                return DebitSent::Unfunded;
            }
            DebitSent::Taken("mov_01m8qedc00e008000000000001".to_owned())
        })
    }

    async fn give_back(&self, key: [u8; 16], _: &str, _: Money) -> Answered<String> {
        self.set(|s| {
            s.returns.push(key);
            if s.return_lost > 0 {
                s.return_lost -= 1;
                return Err(Down);
            }
            Ok("mov_01m8qedc00e008000000000002".to_owned())
        })
    }

    async fn refuse_at_network(&self, reference: &str, reason: &str, _: [u8; 16]) -> Answered<()> {
        self.set(|s| {
            s.refused_at_network
                .push((reference.to_owned(), reason.to_owned()));
            if s.network_lost > 0 {
                s.network_lost -= 1;
                return Err(Down);
            }
            Ok(())
        })
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations of the interface over a real database.

use std::sync::{Arc, Mutex};

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Declared, Operation, UuidText, Wire};
use kit_db::{Cause, Context, DbError, Tx};
use kit_ids::{FixedClock, PartyId};
use pricing_limits::{
    Allowed, Calendar, Cell, Customer, Documents, History, MidRate, NewRate, Outbox, Packs, Places,
    PricingApi, PricingEvent, PricingLimits, PricingModule, Surroundings, Work, op,
};
use serde_json::{Value, json};

use crate::harness::{TestDb, migrated};
use crate::support::{allowed, at, currency, empty_place, facts, packs, ppm};
use crate::work::NOON;

/// The knowledge of a cell of the tests.
struct Known;

impl Surroundings for Known {
    fn allowed(&self, _: &Documents) -> Option<Vec<Allowed>> {
        let mut exchange = allowed("p2p_transfer", "XOF", (1, 1_000_000));
        exchange.received_currency = Some(currency("KWD"));
        Some(vec![
            allowed("p2p_transfer", "XOF", (1, 1_000_000)),
            exchange,
        ])
    }

    fn packs(&self, _: &Documents) -> Option<Packs> {
        Some(packs(empty_place()))
    }

    fn calendar(&self, _: &Documents) -> Option<Calendar> {
        Calendar::new(empty_place().zone, 1).ok()
    }

    fn history(&self) -> Option<History> {
        Some(History::default())
    }
}

impl Cell for Known {
    fn documents(&self) -> Option<Documents> {
        let limits = json!({
            "code": "limits", "version": 1, "effectiveFrom": "2027-01-01T00:00:00.000Z",
            "limits": [{
                "code": "day", "measure": "amount", "scope": "party", "side": "source",
                "period": "day", "group": {"code": "payments"}, "when": [],
                "maximum": 100_000, "currency": "XOF", "effect": "refuse",
                "owner": "institution", "freesOnReturn": true,
            }],
            "ownGroups": [{"code": "payments"}], "ownCurrency": "XOF",
        });
        let rates = json!({
            "code": "standard", "version": 1, "effectiveFrom": "2027-01-01T00:00:00.000Z",
            "rules": [{"code": "a", "from": "XOF", "to": "KWD", "when": [], "margin": 10}],
        });
        Some(Documents::from([
            (("limits".to_owned(), "limits".to_owned()), limits),
            (("rates".to_owned(), "standard".to_owned()), rates),
        ]))
    }

    fn customer(&self, _: PartyId) -> Option<Customer> {
        Some(Customer {
            facts: facts("p2p_transfer"),
            places: Places::default(),
            home: empty_place(),
        })
    }

    fn raise_delay(&self, _: PartyId) -> Option<i64> {
        Some(3_600_000)
    }

    fn rate_rules(&self) -> Option<(i64, u32)> {
        Some((900_000, 50_000))
    }

    fn languages(&self) -> Option<Vec<String>> {
        Some(vec!["en".to_owned()])
    }
}

#[derive(Default)]
struct Sent(Mutex<Vec<PricingEvent>>);

impl Outbox for Sent {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: String, event: PricingEvent) -> Work<'t> {
        self.0.lock().unwrap().push(event);
        Box::pin(core::future::ready(Ok(())))
    }
}

fn at_time(time: &str, sent: &Arc<Sent>) -> PricingModule {
    let clock = Arc::new(FixedClock::new(at(time)));
    PricingModule::new(clock, Arc::new(Known), sent.clone())
}

#[derive(Debug)]
struct Failed(String);

impl From<DbError> for Failed {
    fn from(error: DbError) -> Self {
        Self(format!("{error:?}"))
    }
}

fn ask<O: Declared>(caller: Caller, key: u32) -> Admitted<O> {
    let call = Ask::new(O::OPERATION, caller).unwrap().call().unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    Admitted::check(&call.with_key(key)).unwrap()
}

macro_rules! change {
    ($context:expr, $module:expr, $method:ident, $op:ident, $caller:expr, $key:expr, $body:expr) => {{
        let admitted = ask::<op::$op>($caller, $key);
        let request = <op::$op as Declared>::Request::read($body).map_err(|e| format!("{e:?}"));
        let (module, admitted) = (&$module, &admitted);
        match request {
            Err(unread) => Err(unread),
            Ok(request) => $context
                .transaction_boxed(Cause::operation("pricing.Test"), |tx| {
                    let request = request.clone();
                    Box::pin(async move {
                        let done = module.$method(tx, admitted, request).await;
                        done.map_err(|e| Failed(format!("{e:?}")))
                    })
                })
                .await
                .map(|answer| answer.write())
                .map_err(|failed: Failed| failed.0),
        }
    }};
}

macro_rules! read {
    ($context:expr, $module:expr, $method:ident, $op:ident, $caller:expr, $body:expr) => {{
        let admitted = ask::<op::$op>($caller, 0);
        let request = <op::$op as Declared>::Request::read($body).unwrap();
        $module
            .$method(&mut $context, &admitted, request)
            .await
            .map(|answer| answer.write())
            .map_err(|e| format!("{e:?}"))
    }};
}

async fn own_limit(
    context: &mut Context,
    module: &PricingModule,
    key: u32,
    amount: i64,
) -> Result<Value, String> {
    let body = json!({"group": "payments", "period": "day",
        "maximum": {"currencyCode": "XOF", "minorUnits": amount.to_string()}});
    change!(
        context,
        module,
        set_own_limit,
        SetOwnLimit,
        Caller::Customer,
        key,
        body
    )
}

fn stored(db: &TestDb<'_>) -> String {
    db.ask("SELECT amount, waiting_amount FROM pricing.own_limits")
}

// Verifies: PRL-040, PRL-041, PRL-042.
#[tokio::test]
async fn a_raise_waits_its_delay_also_when_it_is_asked_for_again() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let sent = Arc::new(Sent::default());
    let noon = at_time(NOON, &sent);
    assert_eq!(
        own_limit(&mut context, &noon, 1, 1_000).await,
        Ok(json!({}))
    );
    let first = own_limit(&mut context, &noon, 2, 5_000).await.unwrap();
    assert_eq!(first["startsAt"], "2027-01-10T13:00:00.000Z");
    let half = at_time("2027-01-10T12:30:00.000Z", &sent);
    let cancelled = change!(
        context,
        half,
        cancel_limit_raise,
        CancelLimitRaise,
        Caller::Customer,
        3,
        json!({})
    );
    assert_eq!(cancelled.unwrap()["cancelled"], 1);
    let late = at_time("2027-01-10T12:59:00.000Z", &sent);
    let again = own_limit(&mut context, &late, 4, 5_000).await.unwrap();
    assert_eq!(again["startsAt"], "2027-01-10T13:59:00.000Z");
    assert_eq!(stored(&db), "1000|5000");
}

// Verifies: PRL-041.
#[tokio::test]
async fn two_raises_at_once_both_wait() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let sent = Arc::new(Sent::default());
    let noon = at_time(NOON, &sent);
    own_limit(&mut context, &noon, 1, 1_000).await.unwrap();
    let (mut one, mut other) = (db.context("part_core"), db.context("part_core"));
    let (a, b) = tokio::join!(
        own_limit(&mut one, &noon, 2, 5_000),
        own_limit(&mut other, &noon, 3, 7_000),
    );
    assert!(a.unwrap()["startsAt"].is_string());
    assert!(b.unwrap()["startsAt"].is_string());
    assert!(["1000|5000", "1000|7000"].contains(&stored(&db).as_str()));
}

// Verifies: PRL-041, ARC-097.
#[tokio::test]
async fn a_repeat_has_one_effect_and_one_event() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let sent = Arc::new(Sent::default());
    let noon = at_time(NOON, &sent);
    let first = own_limit(&mut context, &noon, 1, 1_000).await;
    assert_eq!(own_limit(&mut context, &noon, 1, 1_000).await, first);
    let other = own_limit(&mut context, &noon, 1, 2_000).await;
    assert!(other.is_err(), "the key holds another content");
    assert_eq!(stored(&db), "1000|");
    let events = sent.0.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0], PricingEvent::OwnLimitChanged(_)));
}

// Verifies: PRL-039.
#[tokio::test]
async fn nobody_reads_the_limits_of_another_person() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let noon = at_time(NOON, &Arc::new(Sent::default()));
    let own = read!(
        context,
        noon,
        get_remaining_limits,
        GetRemainingLimits,
        Caller::Customer,
        json!({"movementType": "p2p_transfer"})
    );
    assert_eq!(own.unwrap()["limits"][0]["left"], "100000");
    let foreign = read!(
        context,
        noon,
        get_remaining_limits,
        GetRemainingLimits,
        Caller::Customer,
        json!({"partyId": "pty_01jv000000e00800000000000b", "movementType": "p2p_transfer"})
    );
    assert!(foreign.unwrap_err().contains("NOT_FOUND"));
}

// Verifies: PRL-043.
#[tokio::test]
async fn a_temporary_limit_has_an_end() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let noon = at_time(NOON, &Arc::new(Sent::default()));
    let party = "pty_01jv000000e00800000000000b";
    let endless =
        json!({"partyId": party, "limit": "day", "maximum": "200000", "reason": "purchase"});
    let mut past = endless.clone();
    past["until"] = json!("2027-01-10T11:00:00.000Z");
    let mut good = endless.clone();
    good["until"] = json!("2027-01-11T12:00:00.000Z");
    for (key, body, expected) in [(1, endless, false), (2, past, false), (3, good, true)] {
        let done = change!(
            context,
            noon,
            grant_temporary_limit,
            GrantTemporaryLimit,
            Caller::Staff,
            key,
            body
        );
        assert_eq!(done.is_ok(), expected, "{done:?}");
    }
    assert_eq!(db.ask("SELECT count(*) FROM pricing.temporary_limits"), "1");
}

fn one_person(operation: &'static Operation) -> bool {
    let call = Ask::new(operation, Caller::Staff)
        .unwrap()
        .showing(&[Approval::Permission])
        .call()
        .unwrap();
    Admitted::<op::EnterRate>::check(&call).is_err()
}

// Verifies: PRL-021.
// Example: PRL-021/a.
#[tokio::test]
async fn a_rate_by_hand_needs_two_people_and_a_jump_waits_for_them() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let noon = at_time(NOON, &Arc::new(Sent::default()));
    assert!(one_person(<op::EnterRate as Declared>::OPERATION));
    // Who entered a rate cannot be the second person.
    let staff = kit_ids::StaffId::parse("stf_01jv000000e00800000000000a").unwrap();
    assert!(
        kit_contract::Signed::proven(staff, [])
            .proven_twice(staff)
            .is_none()
    );
    let entered = |mid: &str| json!({"base": "XOF", "quote": "KWD", "mid": mid, "endsAt": "2027-01-11T12:00:00.000Z"});
    for (key, mid) in [
        (1, "0"),
        (2, "-1"),
        (3, "1e3"),
        (4, "0.00000000000000000001"),
    ] {
        let done = change!(
            context,
            noon,
            enter_rate,
            EnterRate,
            Caller::Staff,
            key,
            entered(mid)
        );
        assert!(done.is_err(), "{mid}");
    }
    let store = &PricingLimits::new(Arc::new(FixedClock::new(at(NOON))));
    for (mid, waits) in [("57.1", false), ("5.71", true)] {
        let rate = &NewRate {
            mid: MidRate::parse(currency("XOF"), currency("KWD"), mid).unwrap(),
            source: "connector",
            read_at: at(NOON),
            ends_at: at("2027-01-11T12:00:00.000Z"),
            max_jump: ppm(50_000),
            entered_by: None,
        };
        let waiting: Result<bool, pricing_limits::PricingFault> = context
            .transaction_boxed(Cause::operation("pricing.Test"), |tx| {
                Box::pin(store.add_rate(tx, rate))
            })
            .await;
        assert_eq!(waiting, Ok(waits));
    }
    let held = read!(
        context,
        noon,
        get_rates,
        GetRates,
        Caller::Public,
        json!({})
    )
    .unwrap();
    assert!(held.get("rates").is_none_or(|r| r == &json!([])), "{held}");
    let listed = read!(
        context,
        noon,
        list_rates,
        ListRates,
        Caller::Staff,
        json!({"base": "XOF", "quote": "KWD"})
    )
    .unwrap();
    let rates = listed["rates"].as_array().unwrap();
    let waiting = rates.iter().find(|r| r["waiting"] == true).unwrap();
    let body = json!({"rateId": waiting["rateId"]});
    let confirmed = change!(
        context,
        noon,
        confirm_rate,
        ConfirmRate,
        Caller::Staff,
        5,
        body
    );
    assert!(confirmed.is_ok(), "{confirmed:?}");
    let shown = read!(
        context,
        noon,
        get_rates,
        GetRates,
        Caller::Public,
        json!({})
    )
    .unwrap();
    assert_eq!(shown["rates"][0]["mid"], "5.71");
}

/// Tells the event and then fails, as a change does whose last step is refused.
struct Broken;

impl Outbox for Broken {
    fn write<'t>(&'t self, tx: &'t mut Tx<'_>, subject: String, event: PricingEvent) -> Work<'t> {
        Box::pin(async move {
            pricing_limits::EventOutbox
                .write(tx, subject, event)
                .await?;
            Err(DbError::Unavailable)
        })
    }
}

// Verifies: PRL-041, ARC-097.
#[tokio::test]
async fn an_event_is_kept_with_its_change_or_not_at_all() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let told = "SELECT count(*), count(DISTINCT subject) FROM pricing.kit_outbox";
    let with = |outbox: Arc<dyn Outbox>| {
        PricingModule::new(Arc::new(FixedClock::new(at(NOON))), Arc::new(Known), outbox)
    };
    let broken = with(Arc::new(Broken));
    assert!(own_limit(&mut context, &broken, 1, 1_000).await.is_err());
    assert_eq!(
        (stored(&db), db.ask(told)),
        (String::new(), "0|0".to_owned())
    );
    let real = with(Arc::new(pricing_limits::EventOutbox));
    // The same key after the fault, and once more.
    for _ in 0..2 {
        let done = own_limit(&mut context, &real, 1, 1_000).await;
        assert_eq!(done, Ok(json!({})));
    }
    assert_eq!(stored(&db), "1000|");
    assert_eq!(db.ask(told), "1|1");
}

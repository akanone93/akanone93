// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bills and airtime paid in cash at an outlet: the float pays, the payment is the agent's, and
//! no quote is shown that the outlet has not recorded.

use kit_contract::{Caller, Halted, Wire};
use kit_money::Currency;
use payments::{
    PaymentApi, PaymentCharge, PaymentError, PrepareAirtimeRequest, PrepareBillRequest,
    PrepareBillResponse, op,
};
use serde_json::{Value, json};

use crate::airtime::OWN;
use crate::auto::ACCOUNT;
use crate::bills::{bill, refused, request, set_bill, world};
use crate::stubs::{AGENT, FLOAT, money};
use crate::world::World;

fn counter() -> Value {
    json!({"outletId": "agt_01m8qedc00e008000000000001", "receiptPhone": OWN,
        "fix": {"latitude": "9.0100", "longitude": "38.7600", "accuracyMetres": 10,
            "measuredAt": "2026-12-01T09:15:04.120Z", "source": "device"}})
}

/// The person at the outlet reads a bill of 9,000.
async fn looked(world: &World, biller: &str) -> String {
    let due = bill(ACCOUNT, Some("n100"), 9_000);
    set_bill(world, ACCOUNT, payments::BillFound::Due(due));
    let mut ctx = world.context();
    let admitted = world.call::<op::GetBill>(Caller::Agent);
    let found = world
        .module
        .get_bill(&mut ctx, &admitted, request(biller, ACCOUNT))
        .await;
    found.unwrap().bill.lookup_id.as_str().to_owned()
}

async fn send(
    world: &World,
    admitted: &kit_contract::Admitted<op::PrepareBill>,
    value: Value,
) -> Result<PrepareBillResponse, String> {
    let mut ctx = world.context();
    let request = PrepareBillRequest::accept(value).unwrap();
    let answer = world.module.prepare_bill(&mut ctx, admitted, request).await;
    answer.map_err(|halt| match halt.pass() {
        Halted::Refused(refused) => format!("{refused:?} {:?}", refused.failure.values()),
        Halted::Unknown(unresolved) => format!("{unresolved:?}"),
    })
}

fn charge(code: &str, units: i64, payer: &str, tax: bool) -> PaymentCharge {
    let value = json!({"code": code, "amount": money(units).write(), "payer": payer, "tax": tax});
    PaymentCharge::accept(value).unwrap()
}

// Verifies: AGT-081.
#[tokio::test]
async fn the_float_pays_a_bill_and_the_outlet_records_it_before_the_quote_is_shown() {
    let (world, biller) = world().await;
    let lookup = looked(&world, &biller).await;
    world.stub.set(|s| {
        s.twist = Some(|quoted| {
            let quote = &mut quoted.quote;
            quote.charges = vec![
                charge("service", 200, "source", false),
                charge("vat", 30, "source", true),
                charge("biller", 70, "receiver", false),
            ];
            quote.total = kit_money::Money::new(Currency::parse("ETB").unwrap(), 9_230);
        });
    });
    let asked = json!({"lookupId": lookup, "source": {"walletId": FLOAT}, "counter": counter()});
    let admitted = world.call::<op::PrepareBill>(Caller::Agent);
    let first = send(&world, &admitted, asked.clone()).await.unwrap();
    let again = send(&world, &admitted, asked).await.unwrap();
    assert_eq!(first.quote.quote_id, again.quote.quote_id);
    // Asked before the quote, and recorded with what whoever pays bears; the same once more.
    let recorded = Some([9_000, 200, 30]);
    let served = world.stub.set(|s| s.served.clone());
    let whole = [(false, None), (false, recorded)];
    assert_eq!(served, [whole, whole].concat());
    let number = world
        .stub
        .set(|s| s.asks.iter().map(|a| a.counter.clone()).collect::<Vec<_>>());
    assert!(number.iter().all(|seat| {
        seat.as_ref()
            .is_some_and(|s| s.number == "1042" && s.agent.to_string() == AGENT)
    }));
    let owner = world.db.ask("SELECT party_id FROM payment.purchase");
    assert_eq!(owner, AGENT);
    // The check is of whoever serves; who that was stays.
    let asked = "SELECT p.asked_by = l.party_id AND p.asked_by <> p.party_id \
        FROM payment.purchase p JOIN payment.bill_lookup l ON l.id = p.lookup_id";
    assert_eq!(world.db.ask(asked), "t");
    for statement in [
        "UPDATE payment.purchase SET asked_by = NULL",
        "UPDATE payment.purchase SET asked_by = party_id",
    ] {
        assert!(world.by_hand(statement).is_err(), "{statement}");
    }
}

// Verifies: AGT-081.
#[tokio::test]
async fn another_wallet_a_shut_outlet_and_a_caller_without_an_outlet_are_refused() {
    let (world, biller) = world().await;
    let lookup = looked(&world, &biller).await;
    let ask = |source: &str, counter: Option<Value>| {
        let mut value = json!({"lookupId": lookup, "source": {"walletId": source}});
        if let Some(counter) = counter {
            value["counter"] = counter;
        }
        value
    };
    let as_agent = || world.call::<op::PrepareBill>(Caller::Agent);
    let own = "wal_01m8qedc00e008000000000001";
    let error = send(&world, &as_agent(), ask(own, Some(counter()))).await;
    let error = error.unwrap_err();
    assert!(error.contains("source"), "{error}");
    let error = send(&world, &as_agent(), ask(FLOAT, None)).await;
    let error = error.unwrap_err();
    assert!(error.contains("counter"), "{error}");
    // A customer stands at no outlet.
    let customer = world.call::<op::PrepareBill>(Caller::Customer);
    let error = send(&world, &customer, ask(own, Some(counter()))).await;
    let error = error.unwrap_err();
    assert!(error.contains("counter"), "{error}");
    world.stub.set(|s| s.outlet_shut = true);
    let error = send(&world, &as_agent(), ask(FLOAT, Some(counter()))).await;
    let error = error.unwrap_err();
    assert!(error.contains("NOT_ALLOWED"), "{error}");
    assert_eq!(world.stub.set(|s| s.asks.len()), 0);
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.purchase"), "0");
}

// Verifies: AGT-081, PMT-051.
#[tokio::test]
async fn airtime_at_an_outlet_is_always_for_another_number() {
    let world = crate::airtime::world().await;
    let admitted = world.call::<op::PrepareAirtime>(Caller::Agent);
    let mut value = json!({"number": OWN, "amount": money(5_000).write(),
        "source": {"walletId": FLOAT}, "counter": counter()});
    let refusal = top_up(&world, &admitted, &value).await.unwrap_err();
    assert_eq!(refusal, refused(PaymentError::IrreversibleConfirmation));
    value["irreversibleConfirmed"] = json!(true);
    let admitted = world.call::<op::PrepareAirtime>(Caller::Agent);
    let done = top_up(&world, &admitted, &value).await.unwrap();
    assert!(!done.own_number);
    let served = world.stub.set(|s| s.served.last().copied());
    assert_eq!(served, Some((true, Some([5_000, 0, 0]))));
}

async fn top_up(
    world: &World,
    admitted: &kit_contract::Admitted<op::PrepareAirtime>,
    value: &Value,
) -> Result<payments::PrepareAirtimeResponse, String> {
    let mut ctx = world.context();
    let request = PrepareAirtimeRequest::accept(value.clone()).unwrap();
    let answer = world
        .module
        .prepare_airtime(&mut ctx, admitted, request)
        .await;
    answer.map_err(|e| format!("{e:?}"))
}

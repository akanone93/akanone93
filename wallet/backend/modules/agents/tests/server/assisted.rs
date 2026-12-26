// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Assisted services, registration commission and money services on USSD.

use kit_contract::{
    Assurance, Body, Call, Caller, Channel, Device, Door, Halted, Hash, Principal, Session,
    UuidText,
};
use kit_ids::{ApplicationId, CellId, DeviceId, Instant, OutletId, PartyId, SessionId};
use serde_json::{Value, json};

use crate::cash_in::{MOVEMENT, deposit};
use crate::seed;
use crate::shifts::fix;
use crate::stage::CUSTOMER;
use crate::world::{ME, World};

pub(crate) async fn counter() -> World {
    let world = World::new().await;
    world.network();
    world.by_hand(&["UPDATE agents.outlet SET services = \
                     '{cash_in,card_handout,balance_print,registration}'"
        .to_owned()]);
    world.outside.state().customer = Some(PartyId::parse(CUSTOMER).unwrap());
    world
}

fn print(code: &str) -> Value {
    json!({"outletId": seed::outlet(1), "customerPhone": "+251911000000", "payerCode": code,
        "fix": fix()})
}

fn card(envelope: &str) -> Value {
    let mut request = print("123456");
    request["envelopeNumber"] = json!(envelope);
    request
}

fn count(world: &World, what: &str) -> usize {
    let calls = world.outside.state().calls.clone();
    calls.iter().filter(|c| c.starts_with(what)).count()
}

// Verifies: AGT-083, AGT-084.
#[tokio::test]
async fn help_needs_the_code_of_the_customer_and_shows_no_balance() {
    let world = counter().await;
    let wrong = world.agent_does("PrintBalance", 1, print("000000")).await;
    assert_eq!(wrong, Err("WLT-0012".to_owned()));
    assert_eq!(count(&world, "balance_sent"), 0);
    let failed = "SELECT count(*) FROM agents.signal WHERE kind = 'code_failed'";
    assert_eq!(world.db.ask(failed), "1");
    let answer = world.agent_does("PrintBalance", 2, print("123456")).await;
    assert_eq!(answer, Ok(json!({"sent": true})));
    let again = world.agent_does("PrintBalance", 2, print("123456")).await;
    assert_eq!(again, Ok(json!({"sent": true})));
    assert_eq!(count(&world, "balance_sent"), 1);
    world.outside.state().silent.insert("send_balance");
    world.outside.state().silent.insert("code");
    let silent = world.agent_does("PrintBalance", 3, print("123456")).await;
    assert_eq!(silent, Err("WLT-0010".to_owned()));
    world.outside.state().silent.clear();
    world
        .agent_does("RecordCardHandout", 4, card("100001"))
        .await
        .unwrap();
    let used = count(&world, "code");
    let twice = world
        .agent_does("RecordCardHandout", 5, card("100001"))
        .await;
    assert!(twice.is_err());
    assert_eq!(count(&world, "code"), used, "no code for a gone envelope");
    let told = "SELECT count(*) FROM agents.kit_outbox WHERE kind LIKE 'agent.cardHandedOut%'";
    assert_eq!(world.db.ask(told), "1");
    let move_it = "UPDATE agents.card_handout SET envelope_number = '2'";
    assert!(world.db.psql("agents_write", &[move_it]).is_err());
    world.module.tend(&mut world.context(), 50).await.unwrap();
    assert_eq!(count(&world, "notify"), 1);
}

async fn first_used(world: &World, application: &str, customer: &str) {
    let application = ApplicationId::parse(application).unwrap();
    let customer = PartyId::parse(customer).unwrap();
    let outlet = OutletId::parse(&seed::outlet(1)).unwrap();
    let mut context = world.context();
    let done = world
        .module
        .first_used(&mut context, application, customer, outlet);
    done.await.unwrap();
}

// Verifies: AGT-080.
#[tokio::test]
async fn a_registration_earns_once_and_never_on_the_own_numbers() {
    let world = counter().await;
    let one = "app_01m8qedc00e008000000000001";
    let two = "app_01m8qedc00e008000000000002";
    let three = "app_01m8qedc00e008000000000003";
    // The agent, an assistant and a customer with one of their numbers.
    first_used(&world, one, ME).await;
    first_used(&world, two, kit_contract::testing::OTHER_PERSON).await;
    world.outside.state().yes.insert("shares_number");
    first_used(&world, three, CUSTOMER).await;
    assert_eq!(count(&world, "credit"), 0);
    world.outside.state().yes.clear();
    let four = "app_01m8qedc00e008000000000004";
    let other = "pty_01jv000000e00800000000000v";
    first_used(&world, four, other).await;
    first_used(&world, four, other).await;
    // The same customer under another application earns nothing more.
    first_used(&world, "app_01m8qedc00e008000000000005", other).await;
    assert_eq!(count(&world, "credit"), 1);
    let items = "SELECT concat(count(*), ':', sum(net_minor)) FROM agents.commission";
    assert_eq!(world.db.ask(items), "1:180");
    let own = format!(
        "INSERT INTO agents.registration (application_id, customer_id, outlet_id, state) \
         VALUES ('app_01m8qedc00e008000000000009', '{ME}', '{}', 'due')",
        seed::outlet(1)
    );
    assert!(world.db.psql("agents_write", &[&own]).is_err());
}

#[expect(
    clippy::disallowed_methods,
    reason = "a test stands in for the request layer"
)]
pub(crate) fn ussd() -> Principal {
    let session = Session::proven(
        SessionId::parse("ses_01jv000000e00800000000000a").unwrap(),
        PartyId::parse(ME).unwrap(),
        Hash::parse(&"0".repeat(64)).unwrap(),
    );
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let principal = Principal::person(cell, Channel::Ussd, Caller::Agent, session, None).unwrap();
    principal.on_device(Device {
        id: DeviceId::parse("dev_01jv000000e00800000000000z").unwrap(),
        assurance: Assurance::Al2,
    })
}

async fn by_ussd(world: &World, name: &str, key: u32, request: Value) -> Result<Value, String> {
    let deadline = Instant::from_unix_millis(seed::NOW + 60_000).unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    let call = Call::new(ussd(), deadline).with_key(key);
    match world.call(&call, name, Body::new(request)).await {
        Ok(body) => Ok(body.into_value()),
        Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
        Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
    }
}

// Verifies: AGT-025, AGT-020.
#[tokio::test]
async fn ussd_serves_only_from_the_registered_number_where_it_is_allowed() {
    let world = counter().await;
    world.by_hand(&[
        seed::shift_row(1, ME),
        "UPDATE agents.outlet SET ussd_phone_ref = 'ref-1'".to_owned(),
    ]);
    world
        .outside
        .state()
        .balances
        .insert(seed::wallet(1).to_string(), 1_000_000);
    // Far from the outlet: USSD has no distance check.
    let mut request = deposit(500);
    request["fix"]["latitude"] = json!("1.0");
    world.outside.state().yes.insert("number");
    let off = by_ussd(&world, "PrepareCashIn", 1, request.clone()).await;
    assert_eq!(off, Err("WLT-2053".to_owned()), "off by default");
    let mut values = seed::values();
    values.ussd_cash_services = true;
    world.outside.state().values = Some(values);
    world.outside.state().yes.clear();
    let other = by_ussd(&world, "PrepareCashIn", 2, request.clone()).await;
    assert_eq!(
        other,
        Err("WLT-2053".to_owned()),
        "not the registered number"
    );
    world.outside.state().yes.insert("number");
    by_ussd(&world, "PrepareCashIn", 3, request).await.unwrap();
    // The hand-over of cash asks for the number too.
    world.outside.state().yes.clear();
    let handover = json!({"outletId": seed::outlet(1), "movementId": MOVEMENT,
        "identityCompared": false});
    let refused = by_ussd(&world, "ConfirmHandover", 4, handover).await;
    assert_eq!(refused, Err("WLT-2053".to_owned()));
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bills, airtime and transfers that somebody pays in cash: who may ask, what is refused, what
//! the drawer counts and who is told.

use agents::Kind;
use kit_contract::{Approval, Caller, Module};
use kit_ids::{MovementId, PartyId, QuoteId};
use serde_json::{Value, json};

use crate::cash_in::{MOVEMENT, counter};
use crate::seed;
use crate::shifts::{etb, fix};
use crate::stage::CUSTOMER;
use crate::world::{ME, World};

const QUOTE: &str = "qte_01m8qedc00e0080000000000bb";

fn asked(service: &str) -> Value {
    json!({"outletId": seed::outlet(1), "fix": fix(),
        "service": format!("AGENT_SERVICE_KIND_{service}")})
}

pub(crate) fn quoted(service: &str) -> Value {
    let mut request = asked(service);
    request["quote"] = json!({"quoteId": QUOTE, "amount": etb(500), "fee": etb(20),
        "tax": etb(3)});
    request
}

pub(crate) fn with_sender(mut request: Value) -> Value {
    request["senderName"] = json!("A Sender");
    request["senderDocumentType"] = json!("passport");
    request["senderDocumentNumber"] = json!("X1");
    request
}

async fn serve(world: &World, from: Module, key: u32, request: Value) -> Result<Value, String> {
    let ask = World::ask("ServeFromFloat", Caller::System, &[Approval::Session]);
    world
        .send(ask.from_module(from), "ServeFromFloat", key, request)
        .await
}

/// The counter of an outlet that also takes cash for bills, airtime and transfers.
pub(crate) fn serving(world: &World) {
    counter(world);
    world.by_hand(&["UPDATE agents.outlet SET services = services \
         || ARRAY['bills', 'airtime', 'claim_transfer']"
        .to_owned()]);
    let mut values = seed::values();
    if let Some(class) = values.classes.first_mut() {
        let more = [Kind::Bills, Kind::Airtime, Kind::ClaimTransfer];
        class.services.extend(more);
    }
    world.outside.state().values = Some(values);
}

/// A transfer that somebody has paid and whose quote the outlet has recorded.
pub(crate) fn waiting_row() -> String {
    let outlet = seed::outlet(1);
    format!(
        "INSERT INTO agents.cash_service (quote_id, kind, outlet_id, agent_id, actor_id, \
         currency, amount_minor, fee_minor, tax_minor, commission_minor, \
         commission_tax_minor, own_deal, identity_needed, payer_ref, created_at, \
         business_date) VALUES ('{QUOTE}', 'claim_transfer', '{outlet}', '{ME}', '{ME}', 'ETB', \
         500, 20, 3, 0, 0, false, false, 'payer', '2026-12-01T09:15:04.120Z', '2026-12-01')"
    )
}

pub(crate) fn ids() -> (QuoteId, MovementId) {
    (
        QuoteId::parse(QUOTE).unwrap(),
        MovementId::parse(MOVEMENT).unwrap(),
    )
}

async fn ends(world: &World, completed: bool) {
    let (quote, movement) = ids();
    let mut context = world.context();
    let ended = world
        .module
        .service_ended(&mut context, quote, movement, completed);
    ended.await.unwrap();
}

fn drawer(world: &World) -> String {
    let sum = "SELECT concat(count(*), ':', sum(amount_minor)) FROM agents.cash_entry";
    world.db.ask(sum)
}

async fn told(world: &World, what: &str) -> usize {
    let mut context = world.context();
    world.module.tend(&mut context, 50).await.unwrap();
    world.module.tend(&mut context, 50).await.unwrap();
    let calls = &world.outside.state().calls;
    calls.iter().filter(|c| c.contains(what)).count()
}

// Verifies: AGT-081, AGT-090, AGT-091.
#[tokio::test]
async fn only_the_owner_of_a_service_records_it_and_only_where_the_outlet_may_serve() {
    let world = World::new().await;
    serving(&world);
    let refused = async |from, key, request| serve(&world, from, key, request).await.unwrap_err();
    // Each service belongs to one module, and no other service is paid from a float.
    let (payments, transfers) = (Module::Payments, Module::Transfers);
    assert_eq!(refused(transfers, 1, asked("BILLS")).await, "WLT-0002");
    let claim = with_sender(quoted("CLAIM_TRANSFER"));
    assert_eq!(refused(payments, 2, claim).await, "WLT-0002");
    assert_eq!(refused(payments, 3, asked("CASH_IN")).await, "WLT-0002");
    // Whoever serves may ask, and records nothing without the module that quotes.
    let may = world.agent_does("ServeFromFloat", 4, asked("BILLS")).await;
    let may = may.unwrap();
    assert_eq!(may["floatWalletId"], json!(seed::wallet(1).to_string()));
    assert_eq!(may["agentPartyId"], json!(ME));
    let alone = world.agent_does("ServeFromFloat", 5, quoted("BILLS")).await;
    assert_eq!(alone.unwrap_err(), "WLT-0005");
    // Somebody else's outlet, and a place that is not the outlet.
    let mut other = asked("BILLS");
    other["outletId"] = json!("agt_01m8qedc00e00800000000000f");
    assert_eq!(refused(payments, 6, other).await, "WLT-0004");
    let mut far = asked("BILLS");
    far["fix"]["latitude"] = json!("9.5000");
    assert_eq!(refused(payments, 7, far).await, "WLT-2054");
    // What is less than nothing, or in another currency, is no charge.
    let mut less = quoted("BILLS");
    less["quote"]["fee"] = json!({"currencyCode": "ETB", "minorUnits": "-1"});
    assert_eq!(refused(payments, 8, less).await, "WLT-0002");
    let mut foreign = quoted("BILLS");
    foreign["quote"]["amount"]["currencyCode"] = json!("USD");
    assert_eq!(refused(payments, 9, foreign).await, "WLT-0002");
    // Without an open shift nobody serves.
    world.by_hand(&["UPDATE agents.shift SET closed_at = opened_at, \
                     close_state = 'unconfirmed'"
        .to_owned()]);
    assert_eq!(refused(payments, 10, asked("BILLS")).await, "WLT-2063");
    let none = "SELECT count(*) FROM agents.cash_service";
    assert_eq!(world.db.ask(none), "0");
}

// Verifies: AGT-081, AGT-092, AGT-122.
#[tokio::test]
async fn a_bill_paid_in_cash_fills_the_drawer_once_with_its_charges_and_sends_the_receipt() {
    let world = World::new().await;
    serving(&world);
    let mut request = quoted("BILLS");
    request["receiptPhone"] = json!("+999911000000");
    let first = serve(&world, Module::Payments, 1, request.clone()).await;
    let again = serve(&world, Module::Payments, 1, request).await;
    assert_eq!(first.unwrap(), again.unwrap());
    assert_eq!(drawer(&world), "0:");
    ends(&world, true).await;
    ends(&world, true).await;
    assert_eq!(drawer(&world), "1:523");
    assert_eq!(told(&world, "PaidAtOutlet { amount_minor: 523").await, 1);
    assert_eq!(told(&world, "ServiceDone").await, 1);
}

// Verifies: AGT-081.
#[tokio::test]
async fn a_receipt_for_a_number_without_a_wallet_says_so_to_nobody() {
    let world = World::new().await;
    serving(&world);
    world.outside.state().customer = None;
    let mut request = quoted("AIRTIME");
    request["receiptPhone"] = json!("+999911000009");
    let answer = serve(&world, Module::Payments, 1, request).await.unwrap();
    let plain = serve(&world, Module::Payments, 2, asked("AIRTIME")).await;
    assert_eq!(answer, plain.unwrap());
    ends(&world, false).await;
    assert_eq!(drawer(&world), "0:");
    // Only whoever served learns that it failed.
    assert_eq!(told(&world, "ServiceFailed").await, 1);
}

// Verifies: AGT-082, AGT-052.
#[tokio::test]
async fn a_transfer_records_its_sender_and_counts_the_cash_when_it_waits_for_its_receiver() {
    let world = World::new().await;
    serving(&world);
    let (transfers, claim) = (Module::Transfers, quoted("CLAIM_TRANSFER"));
    let nobody = serve(&world, transfers, 1, claim.clone()).await;
    assert_eq!(nobody.unwrap_err(), "WLT-0002");
    let mut half = with_sender(claim.clone());
    half.as_object_mut().unwrap().remove("senderDocumentNumber");
    let half = serve(&world, transfers, 2, half).await;
    assert_eq!(half.unwrap_err(), "WLT-0002");
    world.outside.state().customer = Some(PartyId::parse(CUSTOMER).unwrap());
    let mut request = with_sender(claim);
    request["receiptPhone"] = json!("+999911000000");
    serve(&world, transfers, 3, request).await.unwrap();
    let (quote, movement) = ids();
    for _ in 0..2 {
        let mut context = world.context();
        let waits = world.module.service_waits(&mut context, quote, movement);
        waits.await.unwrap();
    }
    assert_eq!(drawer(&world), "1:523");
    assert_eq!(told(&world, "PaidAtOutlet { amount_minor: 523").await, 1);
    // The receiver has claimed it: the cash was counted already.
    ends(&world, true).await;
    assert_eq!(drawer(&world), "1:523");
    assert_eq!(told(&world, "PaidAtOutlet").await, 1);
}

// Verifies: AGT-082.
#[tokio::test]
async fn a_transfer_that_nobody_claims_is_reviewed_because_the_cash_goes_back() {
    let world = World::new().await;
    serving(&world);
    let request = with_sender(quoted("CLAIM_TRANSFER"));
    serve(&world, Module::Transfers, 1, request).await.unwrap();
    let (quote, movement) = ids();
    let mut context = world.context();
    let waits = world.module.service_waits(&mut context, quote, movement);
    waits.await.unwrap();
    ends(&world, false).await;
    assert_eq!(drawer(&world), "1:523", "the sender has not fetched it yet");
    let asked = "SELECT count(*) FROM agents.errand WHERE kind = 'closed_report'";
    assert_eq!(world.db.ask(asked), "1");
}

// Verifies: AGT-082, AGT-092.
#[tokio::test]
async fn the_database_keeps_no_transfer_without_a_sender_and_changes_no_quoted_service() {
    let world = World::new().await;
    serving(&world);
    serve(&world, Module::Payments, 1, quoted("BILLS"))
        .await
        .unwrap();
    for statement in [
        "UPDATE agents.cash_service SET customer_id = 'pty_01jv000000e00800000000000s'",
        "UPDATE agents.cash_service SET kind = 'claim_transfer'",
        "UPDATE agents.cash_service SET payer_ref = 'x'",
        "UPDATE agents.cash_service SET kind = 'cash_in'",
    ] {
        world.db.psql("agents_write", &[statement]).unwrap_err();
    }
}

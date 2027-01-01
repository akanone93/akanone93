// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `messages` as a running program: another module sends by a rule of the release, the text
//! comes from the signed pack, the number from `parties`, and the gateway gets it once.

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::similar_names,
    clippy::too_many_lines,
    reason = "a test of a whole program may stop"
)]

mod harness;
#[path = "harness/neighbour.rs"]
mod neighbour;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use harness::{CAUSE, HOUSE, Installation};
use kit_contract::{Module, Value};
use kit_db::Migration;
use kit_request::Part;
use kit_testdb::TestDb;
use neighbour::Neighbour;
use serde_json::json;

const LOAN: &str = "lon_01jv000000e00800000000000k";
const PERSON: &str = "pty_01jv000000e00800000000000a";
const UNREACHED: &str = "pty_01jv000000e00800000000000b";
const NUMBER: &str = "+15550100199";
const SEND: (&str, &str) = ("wallet.v1.MessageService", "Send");
const WORDS: &str = "You received ";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `parties`: one person with a number, one without.
fn people(operation: &str, request: &Value) -> Value {
    let party = request["partyId"].as_str().unwrap();
    if operation == "GetMasked" {
        let mut masked = json!({"partyId": party, "kind": "PARTY_KIND_PERSON",
            "state": "PARTY_STATE_ACTIVE", "level": "PARTY_LEVEL_LEVEL2", "language": "en"});
        if party == PERSON {
            masked["phone"] = json!("+1•••••99");
        }
        return json!({"party": masked});
    }
    assert_eq!(operation, "Get");
    assert_eq!(request["purpose"], "delivery");
    json!({"partyId": party, "data": {"contacts": [{"contactId": "c",
        "type": "PARTY_CONTACT_TYPE_PHONE", "value": NUMBER,
        "state": "PARTY_CONTACT_STATE_VERIFIED", "primary": true}]}})
}

/// The gateway: the text with `unclear` gets no clear answer, but the enquiry finds it.
fn gateway(operation: &str, request: &Value) -> Value {
    assert_eq!(operation, "CallDirect");
    let content: Value =
        serde_json::from_str(request["contentParts"][0].as_str().unwrap()).unwrap();
    if request["operation"] == "GetStatus" {
        let state = json!({"state": "sent"}).to_string();
        return json!({"class": "CONNECTOR_ANSWER_CLASS_DONE", "contentParts": [state]});
    }
    if content["text"].as_str().unwrap().contains("unclear") {
        return json!({"class": "CONNECTOR_ANSWER_CLASS_UNKNOWN"});
    }
    json!({"class": "CONNECTOR_ANSWER_CLASS_DONE", "externalRef": "gw-1"})
}

struct Pack {
    release: String,
    digest: String,
}

/// A signed pack in the folder, and the key of the platform beside the keys of the program.
fn pack(installation: &Installation) -> Pack {
    let text = |text: &str| json!({"en": {"text": text, "draft": false}});
    let release = "ab".repeat(32);
    let words = json!({"secrets": ["PIN"], "asks": ["send"], "negations": ["never"],
        "draft": false});
    let pack = json!({"release": release, "languages": ["en"], "words": {"en": words},
        "texts": {"message.cash_in_done.inbox": text("You received {money}, {reference}."),
            "message.cash_in_done.push": text("You received money."),
            "message.cash_in_done.sms": text("You received {money}, {reference}."),
            "message.loan_overdue.inbox": text("{money} is overdue, {reference}."),
            "message.loan_overdue.push": text("A payment is overdue."),
            "message.loan_overdue.sms": text("{money} is overdue, {reference}.")}})
    .to_string();
    let random = SystemRandom::new();
    let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
    let signature = pair.sign(&random, pack.as_bytes()).unwrap();
    let digest = hex(digest(&SHA256, pack.as_bytes()).as_ref());
    let folder = installation.folder.join("texts");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(format!("{digest}.json")), pack).unwrap();
    std::fs::write(folder.join(format!("{digest}.sig")), signature).unwrap();
    let key = hex(pair.public_key().as_ref());
    std::fs::write(installation.folder.join("keys/text-packs"), key).unwrap();
    Pack { release, digest }
}

fn body(party: &str, reference: &str) -> Vec<u8> {
    let money = json!({"currencyCode": "ETB", "minorUnits": "12500"});
    json!({"templateKey": "cash_in_done", "partyId": party, "values": [
        {"name": "money", "money": money}, {"name": "reference", "text": reference}]})
    .to_string()
    .into_bytes()
}

async fn until(what: &str, yes: impl Fn() -> bool) {
    for _ in 0..200 {
        if yes() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never: {what}");
}

async fn database(own: &[Migration], schema: &str) -> TestDb {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit.into_iter().chain(own.iter().copied()).collect();
    let db = TestDb::new(&all).await;
    let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
    db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
        .unwrap();
    db
}

// Verifies: MSG-001, MSG-002, MSG-015, MSG-016, MSG-030, RCH-083, ARC-087, ARC-105.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_is_told_once_by_a_rule_and_a_text_of_the_release() {
    let db = database(messages::MIGRATIONS, "message").await;
    let binary = env!("CARGO_BIN_EXE_service");
    let own = Installation::new(&db, Module::Messages, binary, HOUSE).await;
    let at = (&*own.folder, &own.authority);
    let parties = (
        Module::Parties,
        "wallet.v1.PartyService",
        parties::OPERATIONS,
    );
    let parties = Neighbour::new(at, parties, people).await;
    let consent = (
        Module::Consent,
        "wallet.v1.ConsentService",
        consent::OPERATIONS,
    );
    let consent = Neighbour::new(at, consent, |_, _| json!({})).await;
    let connectors = (
        Module::Connectors,
        "wallet.v1.ConnectorService",
        connectors::OPERATIONS,
    );
    let connectors = Neighbour::new(at, connectors, gateway).await;
    let (_watch, orders, key) = watch::serve(&db, &own.folder.join("watch"), &own.authority);
    std::fs::write(own.folder.join("keys/watch"), key).unwrap();
    std::fs::write(own.folder.join("keys/connector-content"), "0a".repeat(32)).unwrap();
    let pack = pack(&own);
    let conf = own.folder.join("service.conf");
    let more = format!(
        "watch.address = {orders}\nparties.address = {}\nconsent.address = {}\n\
         connectors.address = {}\nconnector.sms = con_01jv000000e008000000000001\n\
         texts.folder = {}/texts\n",
        parties.address,
        consent.address,
        connectors.address,
        own.folder.display(),
    );
    let before = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, before + &more).unwrap();
    let rules = json!({"rules": [{"templateKey": "cash_in_done", "events": [], "to": "owner",
        "senders": ["agents"], "topic": "money", "category": "payment", "off": "no",
        "channels": ["push", "sms_after_push"], "placeholders": [
            {"name": "money", "type": "money"}, {"name": "reference", "type": "text"}]},
        {"templateKey": "loan_overdue", "events": ["lending.overdue"], "to": "owner",
        "senders": [], "topic": "money", "category": "payment", "off": "no",
        "channels": ["push", "sms_after_push"], "placeholders": [
            {"name": "money", "type": "money"}, {"name": "reference", "type": "text"}]}]});
    let releases = json!({"approved": [{"release": pack.release, "languages": ["en"],
        "textPack": pack.digest}]});
    own.configured.release_with(
        "",
        &[
            ("message_rules", "default", &rules.to_string()),
            ("releases", "inbox", &releases.to_string()),
        ],
    );
    let _child = own.start();

    let service = Part::home(Module::Agents).unwrap();
    let send = async |module, key: &str, body: Vec<u8>| {
        let key = [("wallet-key", key)];
        let answer = own.ask_with(service, Some(module), SEND, &key, &body).await;
        let answer = answer.unwrap();
        (
            answer.status,
            serde_json::from_slice::<Value>(&answer.body).unwrap_or(Value::Null),
        )
    };
    let first = "00000000-0000-7000-8000-000000000001";
    // The program follows the orders of the watch and the release before it changes anything.
    let mut told = (0, Value::Null);
    for _ in 0..100 {
        told = send(Module::Agents, first, body(PERSON, "CI-7")).await;
        if told.0 == 200 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let masked = parties.asked("GetMasked").len();
    assert_eq!(told.0, 200, "{} after {masked} questions", told.1);
    until("the text", || !connectors.asked("CallDirect").is_empty()).await;
    let call = &connectors.asked("CallDirect")[0];
    let content: Value = serde_json::from_str(call["contentParts"][0].as_str().unwrap()).unwrap();
    assert_eq!(call["operation"], "Send");
    assert_eq!(call["purpose"], "delivery");
    assert_eq!(content["to"], NUMBER);
    assert_eq!(content["channel"], "sms");
    assert_eq!(content["text"], "A: You received ETB 125.00, CI-7.");

    // A repeat is the same message, and only the module of the rule may send it.
    let again = send(Module::Agents, first, body(PERSON, "CI-7")).await;
    assert_eq!(again, told);
    let second = "00000000-0000-7000-8000-000000000002";
    let foreign = send(Module::Cards, second, body(PERSON, "CI-8")).await;
    assert_eq!(foreign.0, 403, "{}", foreign.1);
    // Without a number the message waits in the inbox and nobody is asked for one.
    let quiet = send(Module::Agents, second, body(UNREACHED, "CI-8")).await;
    assert_eq!(quiet.0, 200, "{}", quiet.1);

    // An unclear answer is asked about; the text does not go out twice.
    let third = "00000000-0000-7000-8000-000000000003";
    let unclear = send(Module::Agents, third, body(PERSON, "unclear")).await;
    assert_eq!(unclear.0, 200, "{}", unclear.1);
    let of = |operation: &str| {
        let all = connectors.asked("CallDirect");
        all.iter()
            .filter(|call| call["operation"] == operation)
            .count()
    };
    until("the enquiry", || of("GetStatus") > 0).await;
    until("the end", || {
        db.ask("SELECT count(*) FROM message.delivery WHERE state = 'handed_over'") == "2"
    })
    .await;
    assert_eq!(of("Send"), 2);

    // An event of a rule tells its person once. One that lacks what the text shows is kept as
    // withheld and stays with its sender; one without a rule tells nobody.
    let news = async |number: u8, kind: &str, amount: Value| {
        let at = ("wallet.v1.EventService", "Deliver");
        let event = json!({
            "specversion": "1.0", "id": format!("evt_01m8qedc00e0080000000000{number:02}"),
            "type": kind, "source": "cel_01m8qedc00e008000000000001/lending",
            "subject": LOAN, "time": "2026-12-01T10:00:00.000Z", "sequence": number.to_string(),
            "cause": "cau_01m8qedc00e008000000000003",
            "traceparent": "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
            "data": {"loanId": LOAN, "partyId": PERSON, "arrearsClass": "late",
                "amount": amount}});
        let event = event.to_string().into_bytes();
        let part = Part::home(Module::Lending).unwrap();
        let sent = own.ask_with(part, None, at, &[], &event);
        sent.await.unwrap().status
    };
    let amount = json!({"currencyCode": "ETB", "minorUnits": "9900"});
    let made = || db.ask("SELECT count(*) FROM message.message");
    let before: u32 = made().parse().unwrap();
    for _ in 0..2 {
        assert_eq!(news(1, "lending.overdue.v1", amount.clone()).await, 200);
    }
    assert_eq!(made(), (before + 1).to_string());
    until("the text of the event", || of("Send") == 3).await;
    let calls = connectors.asked("CallDirect");
    let text = calls.iter().rfind(|call| call["operation"] == "Send");
    let text = text.unwrap()["contentParts"][0].as_str().unwrap();
    assert!(
        text.contains(&format!("ETB 99.00 is overdue, {LOAN}.")),
        "{text}"
    );
    assert_eq!(news(2, "lending.overdue.v1", Value::Null).await, 503);
    assert_eq!(news(3, "lending.repaid.v1", Value::Null).await, 200);
    assert_eq!(made(), (before + 1).to_string());

    let log = std::fs::read_to_string(own.folder.join("log")).unwrap();
    for private in [NUMBER, WORDS, "CI-7"] {
        assert!(!log.contains(private), "{private}");
    }
}

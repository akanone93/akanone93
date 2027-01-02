// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of other modules at the running program (`ARC-106`): each module takes what its
//! document names, once, and nothing from anybody else.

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

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use harness::{CAUSE, CELL, HOUSE, Installation, Running};
use kit_contract::Module;
use kit_db::Migration;
use kit_request::Part;
use kit_testdb::TestDb;
use neighbour::Neighbour;
use serde_json::{Value, json};

const PERSON: &str = "pty_01jv000000e00800000000000a";
const RELATION: &str = "rel_01jv000000e00800000000000b";
const RECORD: &str = "cns_01jv000000e00800000000000c";
const MOVEMENT: &str = "mov_01jv000000e00800000000000h";
/// The movement that another one reverses.
const FIRST: &str = "mov_01jv000000e00800000000000f";
const QUOTE: &str = "qte_01jv000000e00800000000000j";
const APPLICATION: &str = "app_01jv000000e00800000000000d";

/// A module with its migrations and schema, and the events that it takes with their senders.
type Case = (
    Module,
    &'static [Migration],
    &'static str,
    Vec<(Module, Value)>,
);

/// One program of a module with its database.
struct Started {
    db: TestDb,
    installation: Installation,
    schema: &'static str,
    _child: Running,
}

/// The database and the settings of a program that does not run yet.
async fn prepare(module: Module, own: &[Migration], schema: &str) -> (TestDb, Installation) {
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
    let binary = env!("CARGO_BIN_EXE_service");
    let installation = Installation::new(&db, module, binary, HOUSE).await;
    (db, installation)
}

async fn start(module: Module, own: &[Migration], schema: &'static str) -> Started {
    let (db, installation) = prepare(module, own, schema).await;
    let child = installation.start();
    Started {
        db,
        installation,
        schema,
        _child: child,
    }
}

/// An event with a number of its own, as its module sends it.
fn event(from: Module, number: u8, kind: &str, subject: &str, data: &Value) -> Value {
    json!({
        "specversion": "1.0",
        "id": format!("evt_01m8qedc00e0080000000000{number:02}"),
        "type": format!("{kind}.v1"),
        "source": format!("{CELL}/{}", from.name()),
        "subject": subject,
        "time": "2026-12-01T10:00:00.000Z",
        "sequence": number.to_string(),
        "cause": "cau_01m8qedc00e008000000000003",
        "traceparent": "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
        "data": data,
    })
}

impl Started {
    /// The status of the answer; nothing without a connection.
    async fn send(&self, from: Module, event: &Value) -> Option<u16> {
        let at = ("wallet.v1.EventService", "Deliver");
        let part = Part::home(from).unwrap();
        let body = event.to_string().into_bytes();
        let sent = self.installation.ask_with(part, None, at, &[], &body).await;
        sent.ok().map(|answer| answer.status)
    }

    fn noted(&self) -> String {
        let schema = self.schema;
        self.db
            .ask(&format!("SELECT count(*) FROM {schema}.kit_inbox"))
    }
}

fn status(number: u8, state: &str) -> Value {
    let data = json!({"entityId": PERSON, "oldState": "x", "newState": state});
    event(
        Module::Parties,
        number,
        "party.statusChanged",
        PERSON,
        &data,
    )
}

fn dispute(number: u8, what: &str) -> Value {
    let id = "dsp_01jv000000e00800000000000j";
    let data = json!({"disputeId": id, "partyId": PERSON, "kind": "not_received",
        "movementId": "mov_01jv000000e00800000000000h", "reasonCode": "not_shown",
        "result": "SUPPORT_RESULT_REFUND",
        "amount": {"currencyCode": "ETB", "minorUnits": "500"}});
    event(
        Module::Support,
        number,
        &format!("support.dispute{what}"),
        id,
        &data,
    )
}

fn relation(kind: &str, to: &str) -> Value {
    let data = json!({"relationId": RELATION, "kind": format!("PARTY_RELATION_KIND_{kind}"),
        "fromRef": PERSON, "toRef": to});
    event(Module::Parties, 1, "party.relationEnded", RELATION, &data)
}

// Verifies: ARC-106, ARC-076, PMT-048.
#[tokio::test(flavor = "multi_thread")]
async fn payments_of_a_person_stop_with_the_event_and_only_with_the_true_one() {
    let own = start(Module::Payments, payments::MIGRATIONS, "payment").await;
    let stopped = || {
        own.db
            .ask("SELECT count(*) FROM payment.stopped_party WHERE stopped")
    };
    let restricted = status(1, "restricted");
    // `agents` is no sender for `payments`, and `consent` does not define this event.
    assert_eq!(own.send(Module::Agents, &restricted).await, None);
    let mut forged = restricted.clone();
    forged["source"] = format!("{CELL}/consent").into();
    assert_eq!(own.send(Module::Parties, &forged).await, Some(403));
    // One that does not say the state is not taken over, and comes again.
    let mut unclear = restricted.clone();
    unclear["data"].as_object_mut().unwrap().remove("newState");
    assert_eq!(own.send(Module::Parties, &unclear).await, Some(503));
    assert_eq!((stopped().as_str(), own.noted().as_str()), ("0", "0"));

    for _ in 0..2 {
        assert_eq!(own.send(Module::Parties, &restricted).await, Some(200));
        assert_eq!((stopped().as_str(), own.noted().as_str()), ("1", "1"));
    }
    // The state of a relation is no state of a party.
    let mut other = status(2, "restricted");
    other["data"]["entityId"] = RELATION.into();
    assert_eq!(own.send(Module::Parties, &other).await, Some(200));
    assert_eq!(own.noted(), "1", "one row for each subject");
    assert_eq!(
        own.send(Module::Parties, &status(3, "active")).await,
        Some(200)
    );
    assert_eq!(stopped(), "0");
}

/// What `movement` tells of a movement with this quote.
fn moved(number: u8, kind: &str, amount: &str) -> Value {
    let data = json!({"movementId": MOVEMENT, "quoteId": QUOTE,
        "movementType": "airtime_purchase", "state": "MOVEMENT_STATE_COMPLETED",
        "channel": "app", "amount": {"currencyCode": "ETB", "minorUnits": amount},
        "sourcePartyId": PERSON, "parentId": FIRST, "reason": "route_down",
        "relation": "MOVEMENT_RELATION_REVERSES",
        "charges": [{"code": "shop_fee", "payer": "MOVEMENT_PAYER_RECEIVER",
            "amount": {"currencyCode": "ETB", "minorUnits": "5"}}]});
    let kind = format!("movement.{kind}");
    event(Module::Movement, number, &kind, MOVEMENT, &data)
}

// Verifies: ARC-106, ARC-021.
#[tokio::test(flavor = "multi_thread")]
async fn a_purchase_ends_with_its_movement_once_and_for_good() {
    let own = start(Module::Payments, payments::MIGRATIONS, "payment").await;
    let hash = format!("decode('{}', 'hex')", "07".repeat(32));
    let row = format!(
        "INSERT INTO payment.purchase (cause_id, id, party_id, kind, biller_id, returns_token, \
         returns_receipt, target_ref, target_hash, target_masked, bill_key, numbered, partial, \
         amount, currency, quote_id, quote_expires_at) VALUES (kit.current_cause(), \
         gen_random_uuid(), '{PERSON}', 'airtime', 'bil_01jv000000e00800000000000m', false, \
         false, 'xac_01jv000000e00800000000000n', {hash}, '•••1', {hash}, false, false, 500, \
         'ETB', '{QUOTE}', now() + interval '1 hour')"
    );
    let biller = "INSERT INTO payment.biller (cause_id, id, source, external_code, version, \
         details, category, region, kind, currency, partial_allowed, overpay_allowed, \
         reads_bill, returns_token, returns_receipt) VALUES (kit.current_cause(), \
         'bil_01jv000000e00800000000000m', 'institution', 'air', 1, '{}', 'phone', 'north', \
         'airtime', 'ETB', false, false, false, false, false)";
    let bare = "SET LOCAL session_replication_role = replica";
    own.db
        .psql("postgres", &["BEGIN", CAUSE, bare, biller, &row, "COMMIT"])
        .unwrap();
    let state = || own.db.ask("SELECT state FROM payment.purchase");
    let paid = || {
        own.db
            .ask("SELECT count(*) FROM payment.kit_outbox WHERE kind = 'payment.billPaid.v1'")
    };
    // An amount that is not that of the purchase ends nothing.
    let other = moved(1, "completed", "501");
    assert_eq!(own.send(Module::Movement, &other).await, Some(200));
    assert_eq!(state(), "prepared");
    // Another module has no say about a movement.
    let good = moved(2, "completed", "500");
    assert_eq!(own.send(Module::Parties, &good).await, Some(403));
    for _ in 0..2 {
        assert_eq!(own.send(Module::Movement, &good).await, Some(200));
        assert_eq!((state().as_str(), paid().as_str()), ("succeeded", "1"));
    }
    // What is paid does not fail afterwards.
    let late = moved(3, "failed", "500");
    assert_eq!(own.send(Module::Movement, &late).await, Some(200));
    assert_eq!((state().as_str(), paid().as_str()), ("succeeded", "1"));
}

// Verifies: ARC-106, INS-003.
#[tokio::test(flavor = "multi_thread")]
async fn insights_hears_the_end_of_its_own_consent_and_of_no_other() {
    let own = start(Module::Insights, insights::MIGRATIONS, "insight").await;
    let known = || own.db.ask("SELECT count(*) FROM insight.ended");
    let withdrawn = |number, purpose: &str| {
        let data = json!({"recordId": RECORD, "partyId": PERSON,
            "purpose": format!("CONSENT_PURPOSE_{purpose}"), "reasonCode": "by_person"});
        event(Module::Consent, number, "consent.withdrawn", RECORD, &data)
    };
    let other = withdrawn(1, "MARKETING");
    assert_eq!(own.send(Module::Consent, &other).await, Some(200));
    assert_eq!(known(), "0");
    let of_insights = withdrawn(2, "INSIGHTS");
    for _ in 0..2 {
        assert_eq!(own.send(Module::Consent, &of_insights).await, Some(200));
        assert_eq!(known(), "1");
    }
    assert_eq!(
        own.send(Module::Parties, &status(3, "closed")).await,
        Some(200)
    );
}

// Verifies: ARC-106, RPT-056. An erasure heard twice is one, and it does not wait for a job.
#[tokio::test(flavor = "multi_thread")]
async fn reporting_forgets_a_person_whose_data_is_erased() {
    let own = start(Module::Reporting, reporting::MIGRATIONS, "report").await;
    let data = json!({"partyId": PERSON, "certificateId": RECORD});
    let erased = event(Module::Consent, 1, "consent.dataErased", PERSON, &data);
    let gone = || own.db.ask("SELECT count(*) FROM report.erased");
    assert_eq!(gone(), "0");
    for _ in 0..2 {
        assert_eq!(own.send(Module::Consent, &erased).await, Some(200));
        assert_eq!(gone(), "1");
    }
}

/// Says that everything up to this time has been delivered, as the program of `from`.
async fn up_to(own: &Started, from: Module, said: &str, at: &str) -> Option<u16> {
    let to = ("wallet.v1.EventService", "DeliveredUpTo");
    let body = json!({"module": said, "upTo": at}).to_string().into_bytes();
    let part = Part::home(from).unwrap();
    let sent = own.installation.ask_with(part, None, to, &[], &body).await;
    sent.ok().map(|answer| answer.status)
}

// Verifies: RPT-005, RPT-007, ARC-106. The data of a report comes from the events of its owner,
// and only the owner says up to when it is whole.
#[tokio::test(flavor = "multi_thread")]
async fn the_reports_are_filled_by_events_and_know_how_old_they_are() {
    const CASE: &str = "cas_01jv000000e00800000000000a";
    let own = start(Module::Reporting, reporting::MIGRATIONS, "report").await;
    let facts = || {
        own.db.ask(
            "SELECT coalesce(string_agg(data_set || ' ' || category, ',' ORDER BY data_set), '')
             FROM report.fact",
        )
    };
    let opened = json!({"caseId": CASE, "queue": "RISK_QUEUE_SCREENING_HITS",
        "kind": "RISK_CASE_KIND_SCREENING", "subjectId": PERSON});
    let opened = event(Module::Risk, 1, "risk.caseOpened", CASE, &opened);
    // Only the module of the event may send it.
    assert_eq!(own.send(Module::Support, &opened).await, Some(403));
    assert_eq!(facts(), "");
    for _ in 0..2 {
        assert_eq!(own.send(Module::Risk, &opened).await, Some(200));
        assert_eq!(facts(), "risk_items open_screening_hits");
    }
    let closed = json!({"caseId": CASE, "queue": "RISK_QUEUE_SCREENING_HITS",
        "kind": "RISK_CASE_KIND_SCREENING", "subjectId": PERSON,
        "result": "RISK_CASE_RESULT_NO_MATCH"});
    let closed = event(Module::Risk, 2, "risk.caseClosed", CASE, &closed);
    assert_eq!(own.send(Module::Risk, &closed).await, Some(200));
    let all = "risk_items closed_no_match,screening false_hit";
    assert_eq!(facts(), all);
    // The older event again takes nothing back.
    assert_eq!(own.send(Module::Risk, &opened).await, Some(200));
    assert_eq!(facts(), all);
    let person = "SELECT count(*) FROM report.fact WHERE fact::text LIKE '%pty_%'";
    assert_eq!(own.db.ask(person), "0");

    let whole = || {
        own.db.ask(
            "SELECT coalesce(string_agg(code || ' ' || to_char(as_of AT TIME ZONE 'UTC',
                 'HH24:MI'), ',' ORDER BY code), '') FROM report.data_set",
        )
    };
    let (ten, nine) = ("2026-12-01T10:00:00.000Z", "2026-12-01T09:00:00.000Z");
    // Nobody speaks for another module, and a program whose events no report needs is not even
    // let in.
    assert_eq!(up_to(&own, Module::Support, "risk", ten).await, Some(403));
    assert_eq!(up_to(&own, Module::Savings, "savings", ten).await, None);
    assert_eq!(up_to(&own, Module::Risk, "risk", "soon").await, Some(403));
    assert_eq!(whole(), "");
    let sets = "alerts 10:00,rating_changes 10:00,risk_decisions 10:00,risk_items 10:00,\
        screening 10:00";
    for at in [ten, nine] {
        assert_eq!(up_to(&own, Module::Risk, "risk", at).await, Some(200));
        assert_eq!(whole(), sets, "the time never goes back");
    }
}

// Verifies: SAV-067, ARC-077. A child that comes of age gets its goals, but not on the word of an
// event while `parties` still names a guardian.
#[tokio::test(flavor = "multi_thread")]
async fn goals_go_to_the_child_only_when_no_guardian_is_left() {
    const WARD: &str = "pty_01jv000000e00800000000000w";
    let (db, installation) = prepare(Module::Savings, savings::MIGRATIONS, "savings").await;
    let at = (&*installation.folder, &installation.authority);
    let parties = (
        Module::Parties,
        "wallet.v1.PartyService",
        parties::OPERATIONS,
    );
    let guarded = Arc::new(AtomicBool::new(true));
    let still = guarded.clone();
    let parties = Neighbour::new(at, parties, move |_, _| {
        let held = json!([{"relationId": RELATION, "kind": "PARTY_RELATION_KIND_GUARDIAN_OF",
            "fromRef": PERSON, "toRef": WARD, "state": "PARTY_RELATION_STATE_ACTIVE"}]);
        let held = if still.load(Ordering::SeqCst) {
            held
        } else {
            json!([])
        };
        json!({"relations": held})
    })
    .await;
    let conf = installation.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    let address = format!("parties.address = {}\n", parties.address);
    std::fs::write(&conf, before + &address).unwrap();
    let child = installation.start();
    let own = Started {
        db,
        installation,
        schema: "savings",
        _child: child,
    };
    let over = |number: u8, reason: &str| {
        let data = json!({"relationId": RELATION, "kind": "PARTY_RELATION_KIND_GUARDIAN_OF",
            "fromRef": PERSON, "toRef": WARD, "reasonCode": reason});
        event(
            Module::Parties,
            number,
            "party.relationEnded",
            RELATION,
            &data,
        )
    };
    // Another end of a guardianship says nothing about the age, and nobody is asked.
    assert_eq!(
        own.send(Module::Parties, &over(1, "by_court")).await,
        Some(200)
    );
    assert_eq!(parties.asked("ListRelations"), [] as [Value; 0]);
    let came = over(2, "majority");
    assert_eq!(own.send(Module::Parties, &came).await, Some(503));
    guarded.store(false, Ordering::SeqCst);
    assert_eq!(own.send(Module::Parties, &came).await, Some(200));
    let asked = parties.asked("ListRelations");
    assert_eq!(asked.len(), 2);
    assert!(asked.iter().all(|one| one["entityRef"] == WARD));
}

// Verifies: RPT-005, ARC-106. Two real programs: the one that sends says by itself that
// everything has arrived.
#[tokio::test(flavor = "multi_thread")]
async fn a_running_sender_tells_the_reports_up_to_when_they_are_whole() {
    let reports = start(Module::Reporting, reporting::MIGRATIONS, "report").await;
    let (_db, sender) = prepare(Module::Operations, operations::MIGRATIONS, "operations").await;
    let whole = "SELECT count(*) FROM report.data_set WHERE code = 'queues'
        AND as_of BETWEEN now() - interval '5 minutes' AND now()";
    assert_eq!(reports.db.ask(whole), "0");

    // Both programs belong to the cell of the first one, with its certificates and its owners
    // of the lists.
    let part = Part::home(Module::Operations).unwrap();
    let authority = &reports.installation.authority;
    let own = authority.issue(&[&harness::home(part).identity(part)], harness::NOW);
    let folder = authority.folder(&sender.folder.join("joined"), &own);
    let read = |folder: &std::path::Path| std::fs::read_to_string(folder.join("service.conf"));
    let shared =
        |line: &&str| line.contains(".address = ") && !line.starts_with("database.address");
    let (first, second) = (
        read(&reports.installation.folder).unwrap(),
        read(&sender.folder).unwrap(),
    );
    let mut lines: Vec<String> = second
        .lines()
        .filter(|line| !shared(line) && !line.starts_with("certificates.folder"))
        .chain(first.lines().filter(shared))
        .map(str::to_owned)
        .collect();
    lines.push(format!("certificates.folder = {}", folder.display()));
    lines.push(format!(
        "events.receivers = reporting {}",
        reports.installation.listen
    ));
    let conf = sender.folder.join("service.conf");
    std::fs::write(&conf, lines.join("\n") + "\n").unwrap();
    let _sender = sender.start();
    for _ in 0..100 {
        if reports.db.ask(whole) == "1" {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("the reports never heard how far the events have come");
}

// Verifies: ARC-106, MKT-036.
#[tokio::test(flavor = "multi_thread")]
async fn the_marketplace_asks_consent_while_it_takes_a_withdrawal() {
    let schema = "market";
    let (db, installation) = prepare(Module::Marketplace, marketplace::MIGRATIONS, schema).await;
    let at = (&*installation.folder, &installation.authority);
    let consent = (
        Module::Consent,
        "wallet.v1.ConsentService",
        consent::OPERATIONS,
    );
    let consent = Neighbour::new(at, consent, |_, _| json!({"allowed": false})).await;
    let conf = installation.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    let address = format!("consent.address = {}\n", consent.address);
    std::fs::write(&conf, before + &address).unwrap();
    let child = installation.start();
    let own = Started {
        db,
        installation,
        schema,
        _child: child,
    };
    let data = json!({"recordId": RECORD, "partyId": PERSON,
        "purpose": "CONSENT_PURPOSE_PARTNER_SHARE",
        "receiver": "ptn_01jv000000e00800000000000k", "reasonCode": "by_person"});
    let withdrawn = event(Module::Consent, 1, "consent.withdrawn", RECORD, &data);
    assert_eq!(own.send(Module::Consent, &withdrawn).await, Some(200));
    assert_eq!(own.noted(), "1");
    let asked = consent.asked("Check");
    assert_ne!(asked, [] as [Value; 0]);
    assert!(asked.iter().all(|one| one["partyId"] == PERSON));
}

// Verifies: ARC-106, TRF-013, SUP-068, ACC-022, AGT-001, MER-003, MER-015, MKT-003, SAV-052, TRS-058, ONB-077, MER-080, MER-081, MER-084, MKT-045, MKT-074,
// AGT-072, SAV-054, LND-087, CRD-025.
#[tokio::test(flavor = "multi_thread")]
async fn every_other_module_takes_what_its_document_names() {
    let shop = "shp_01jv000000e00800000000000e";
    let refused = json!({"applicationId": APPLICATION, "reasonCode": "documents"});
    let refused = event(
        Module::Onboarding,
        2,
        "onboarding.refused",
        APPLICATION,
        &refused,
    );
    let removed = json!({"deviceId": "dev_01jv000000e00800000000000f", "partyId": PERSON,
        "reasonCode": "by_person"});
    let removed = event(
        Module::Identity,
        3,
        "identity.deviceRemoved",
        "dev_01jv000000e00800000000000f",
        &removed,
    );
    let case = json!({"caseId": "cas_01jv000000e00800000000000g",
        "queue": "RISK_QUEUE_FRAUD_REPORTS", "kind": "RISK_CASE_KIND_HELD_MOVEMENT",
        "subjectId": "mov_01jv000000e00800000000000h", "result": "RISK_CASE_RESULT_RELEASE"});
    let case = event(
        Module::Risk,
        1,
        "risk.caseClosed",
        "cas_01jv000000e00800000000000g",
        &case,
    );
    let cases: [Case; 11] = [
        (
            Module::Cards,
            cards::MIGRATIONS,
            "cards",
            // The cards of who leaves are cancelled, heard once or twice.
            vec![(Module::Parties, status(1, "closed"))],
        ),
        (
            Module::Support,
            support::MIGRATIONS,
            "support",
            vec![(Module::Movement, moved(1, "linked", "500"))],
        ),
        (
            Module::Transfers,
            transfers::MIGRATIONS,
            "transfer",
            vec![
                (Module::Movement, moved(1, "completed", "500")),
                (Module::Movement, moved(2, "failed", "500")),
                (Module::Movement, moved(3, "expired", "500")),
                (Module::Movement, moved(4, "held", "500")),
            ],
        ),
        (
            Module::Marketplace,
            marketplace::MIGRATIONS,
            "market",
            vec![
                (Module::Movement, moved(1, "completed", "500")),
                (Module::Movement, moved(2, "linked", "500")),
                (Module::Movement, moved(3, "cancelled", "500")),
            ],
        ),
        (
            Module::Lending,
            lending::MIGRATIONS,
            "lending",
            // No repayment, and a person who has not died: nobody is asked anything.
            vec![
                (Module::Movement, moved(1, "completed", "500")),
                (Module::Parties, status(2, "restricted")),
            ],
        ),
        (
            Module::Accounts,
            accounts::MIGRATIONS,
            "accounts",
            vec![(Module::Parties, relation("OWNER_OF", shop))],
        ),
        (
            Module::Agents,
            agents::MIGRATIONS,
            "agents",
            vec![
                (Module::Onboarding, refused.clone()),
                (Module::Movement, moved(3, "completed", "500")),
                (Module::Movement, moved(4, "linked", "500")),
                (Module::Parties, status(5, "closed")),
            ],
        ),
        (
            Module::Business,
            business::MIGRATIONS,
            "business",
            vec![
                (Module::Parties, relation("BUSINESS_USER_OF", PERSON)),
                (Module::Parties, status(2, "restricted")),
                (Module::Parties, status(3, "active")),
            ],
        ),
        (
            Module::Merchants,
            merchants::MIGRATIONS,
            "merchants",
            vec![
                (Module::Onboarding, refused),
                (Module::Parties, relation("CASHIER_OF", shop)),
                (Module::Identity, removed),
                (Module::Parties, status(4, "restricted")),
                (Module::Parties, status(5, "closed")),
                (Module::Support, dispute(5, "Opened")),
                (Module::Support, dispute(6, "Decided")),
            ],
        ),
        (
            Module::Savings,
            savings::MIGRATIONS,
            "savings",
            vec![
                (Module::Parties, status(1, "deceased")),
                (Module::Movement, moved(2, "linked", "500")),
                (Module::Support, dispute(3, "Opened")),
                (Module::Support, dispute(4, "Decided")),
            ],
        ),
        (
            Module::Trust,
            trust::MIGRATIONS,
            "trust",
            vec![(Module::Risk, case)],
        ),
    ];
    for (module, migrations, schema, events) in cases {
        let own = start(module, migrations, schema).await;
        for (from, event) in &events {
            assert_eq!(
                own.send(*from, event).await,
                Some(200),
                "{module:?} {event}"
            );
        }
        // The inbox keeps the last number of each subject.
        let mut subjects: Vec<_> = events.iter().map(|(_, e)| e["subject"].as_str()).collect();
        subjects.sort_unstable();
        subjects.dedup();
        assert_eq!(own.noted(), subjects.len().to_string(), "{module:?}");
    }
}

// Verifies: ARC-106, MKT-003, MKT-036.
#[tokio::test(flavor = "multi_thread")]
async fn the_marketplace_takes_no_withdrawal_over_while_consent_does_not_answer() {
    let own = start(Module::Marketplace, marketplace::MIGRATIONS, "market").await;
    let data = json!({"recordId": RECORD, "partyId": PERSON,
        "purpose": "CONSENT_PURPOSE_PARTNER_SHARE",
        "receiver": "ptn_01jv000000e00800000000000k", "reasonCode": "by_person"});
    let withdrawn = event(Module::Consent, 1, "consent.withdrawn", RECORD, &data);
    assert_eq!(own.send(Module::Consent, &withdrawn).await, Some(503));
    assert_eq!(own.noted(), "0");
    assert_eq!(
        own.send(Module::Parties, &status(2, "restricted")).await,
        Some(200)
    );
    assert_eq!(own.noted(), "1");
}

// Verifies: ARC-106, MER-050, SUP-071, LND-087. What an event means for money or for a loan is asked
// of its owner; while the owner does not answer, nothing is believed and the event comes again.
#[tokio::test(flavor = "multi_thread")]
async fn an_event_that_needs_its_owner_is_not_taken_over_without_an_answer() {
    let mut repaid = moved(1, "completed", "500");
    repaid["data"]["movementType"] = "loan_repayment".into();
    let mut sold = moved(1, "completed", "500");
    sold["data"]["movementType"] = "merchant_payment".into();
    let cases: [Case; 3] = [
        (
            Module::Merchants,
            merchants::MIGRATIONS,
            "merchants",
            vec![(Module::Movement, sold)],
        ),
        (
            Module::Support,
            support::MIGRATIONS,
            "support",
            vec![(Module::Movement, moved(1, "failed", "500"))],
        ),
        (
            Module::Lending,
            lending::MIGRATIONS,
            "lending",
            vec![
                (Module::Movement, repaid),
                (Module::Parties, status(2, "deceased")),
            ],
        ),
    ];
    for (module, migrations, schema, events) in cases {
        let own = start(module, migrations, schema).await;
        for (from, event) in &events {
            let answer = own.send(*from, event).await;
            assert_eq!(answer, Some(503), "{module:?} {event}");
        }
        assert_eq!(own.noted(), "0", "{module:?}");
    }
}

// Verifies: ARC-106, PMT-049, PMT-083. With the relationship the direct debits end too.
#[tokio::test(flavor = "multi_thread")]
async fn direct_debits_are_off_for_a_person_who_has_left() {
    let own = start(Module::Payments, payments::MIGRATIONS, "payment").await;
    let off = || {
        own.db
            .ask("SELECT count(*) FROM payment.debit_choice WHERE mode = 'off'")
    };
    let restricted = status(1, "restricted");
    assert_eq!(own.send(Module::Parties, &restricted).await, Some(200));
    assert_eq!(off(), "0");
    for _ in 0..2 {
        let closed = status(2, "closed");
        assert_eq!(own.send(Module::Parties, &closed).await, Some(200));
        assert_eq!(off(), "1");
    }
}

// Verifies: ARC-106, MER-084. Whoever leaves without ending the own shop does not keep one that
// takes money; an application that was never active is left as it is.
#[tokio::test(flavor = "multi_thread")]
async fn a_shop_takes_no_money_after_its_owner_has_left() {
    let active = "'active', 'wal_01jv000000e00800000000000a'";
    let bare = "SET LOCAL session_replication_role = replica";
    for (stored, after) in [
        (active, "suspended party_restricted"),
        ("'applied', NULL", "applied -"),
    ] {
        let own = start(Module::Merchants, merchants::MIGRATIONS, "merchants").await;
        let shop = format!(
            "INSERT INTO merchants.merchant (cause_id, id, party_id, kind, category, \
             category_class, currency, language, identified, decided, fee_plan, timing, \
             timing_after, created_at, state, wallet_id) VALUES (kit.current_cause(), \
             'mer_01jv000000e00800000000000a', '{PERSON}', 'micro', '5411', 'allowed', 'ETB', \
             'en', true, true, 'small', 'standard', 'standard', now(), {stored})"
        );
        own.db
            .psql("postgres", &["BEGIN", CAUSE, bare, &shop, "COMMIT"])
            .unwrap();
        for _ in 0..2 {
            let closed = status(1, "closed");
            assert_eq!(own.send(Module::Parties, &closed).await, Some(200));
            let state = "SELECT state || ' ' || coalesce(reason_code, '-') FROM merchants.merchant";
            assert_eq!(own.db.ask(state), after);
        }
    }
}

// Verifies: ARC-106, SUP-072.
#[tokio::test(flavor = "multi_thread")]
async fn a_missing_token_opens_one_dispute_and_never_without_the_movement() {
    let (db, installation) = prepare(Module::Support, support::MIGRATIONS, "support").await;
    let at = (&*installation.folder, &installation.authority);
    let movement = (
        Module::Movement,
        "wallet.v1.MovementService",
        movement::OPERATIONS,
    );
    let answers = Arc::new(AtomicBool::new(false));
    let known = answers.clone();
    let movement = Neighbour::new(at, movement, move |_, _| {
        if !known.load(Ordering::SeqCst) {
            return json!({"facts": {}});
        }
        json!({"facts": {"movementType": "bill_payment", "state": "MOVEMENT_STATE_COMPLETED",
            "outcome": "MOVEMENT_OUTCOME_KNOWN", "payerPartyId": PERSON,
            "amount": {"currencyCode": "ETB", "minorUnits": "500"},
            "destinationKind": "MOVEMENT_ENDPOINT_KIND_PARTNER",
            "createdAt": "2026-12-01T10:00:00.000Z",
            "finalAt": "2026-12-01T10:00:00.000Z"}})
    })
    .await;
    let conf = installation.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    let address = format!("movement.address = {}\n", movement.address);
    std::fs::write(&conf, before + &address).unwrap();
    let child = installation.start();
    let own = Started {
        db,
        installation,
        schema: "support",
        _child: child,
    };
    let disputes = || {
        own.db
            .ask("SELECT count(*) FROM support.dispute WHERE kind = 'not_delivered'")
    };
    let data = json!({"purchaseId": "p1", "movementId": MOVEMENT, "partyId": PERSON,
        "billerId": "bil_01jv000000e00800000000000m"});
    let kind = "payment.tokenMissing";
    let missing = event(Module::Payments, 1, kind, MOVEMENT, &data);
    // An answer that cannot be read opens nothing, and the event comes again.
    assert_eq!(own.send(Module::Payments, &missing).await, Some(503));
    assert_eq!((disputes().as_str(), own.noted().as_str()), ("0", "0"));
    answers.store(true, Ordering::SeqCst);
    for _ in 0..2 {
        assert_eq!(own.send(Module::Payments, &missing).await, Some(200));
        assert_eq!(disputes(), "1");
    }
    let ready = event(Module::Payments, 2, "payment.tokenReady", MOVEMENT, &data);
    assert_eq!(own.send(Module::Payments, &ready).await, Some(200));
    assert_eq!(disputes(), "1");
}

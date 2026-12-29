// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations that the samples of the interface name, made with the module itself.

use std::sync::Arc;

use connectors::{
    ConnectorAnswerClass as Class, ConnectorApi as _, ConnectorInboundCallback, FileRead,
    ListedFile, Masking, Message, OperationKind, PutTargetRequest, Reading, Registration, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Base64, Caller, Code, Module, PersonalText, Wire};
use serde_json::json;

use crate::calls::{admitted, key, pay, round};
use crate::signer::{outcome, sign_report};
use crate::sim::{Mode, Sim, reply};
use crate::world::{START, World, good, operation, registration};

pub(crate) struct Stage {
    pub(crate) world: World,
    /// The ID of a sample and the ID that stands for it here.
    pub(crate) names: Vec<(String, String)>,
}

/// Counts every change of a row of the module.
const COUNTED: &str = "CREATE SCHEMA counting;
    GRANT USAGE ON SCHEMA counting TO PUBLIC;
    CREATE TABLE counting.effects (n bigint NOT NULL, keys bigint NOT NULL);
    INSERT INTO counting.effects VALUES (0, 0);
    CREATE FUNCTION counting.counted() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
    $f$ BEGIN UPDATE counting.effects SET n = n + 1,
      keys = keys + (TG_TABLE_NAME = 'request')::int; RETURN NULL; END $f$;
    DO $d$ DECLARE t record; BEGIN
      FOR t IN SELECT tablename FROM pg_tables WHERE schemaname = 'connector' LOOP
        EXECUTE format('CREATE TRIGGER counted AFTER INSERT OR UPDATE OR DELETE ON \
          connector.%I FOR EACH ROW EXECUTE FUNCTION counting.counted()', t.tablename);
      END LOOP;
    END $d$;";

impl Stage {
    /// Changed rows and requests that reached a program or its gate.
    pub(crate) fn effects(&self) -> i64 {
        self.counted("n") + self.outside()
    }

    /// The same without the keys of requests.
    pub(crate) fn changed(&self) -> i64 {
        self.counted("n - keys") + self.outside()
    }

    /// Frees every key, for the next check in the same situation.
    pub(crate) fn forget_keys(&self) {
        let free = "ALTER TABLE connector.request DISABLE TRIGGER USER; \
                    DELETE FROM connector.request; \
                    ALTER TABLE connector.request ENABLE TRIGGER USER;";
        let _ = self.world.db.ask(free);
    }

    fn counted(&self, what: &str) -> i64 {
        let found = self
            .world
            .db
            .ask(&format!("SELECT {what} FROM counting.effects"));
        found.trim().parse().unwrap()
    }

    fn outside(&self) -> i64 {
        let programs = self.world.around.programs.lock().unwrap();
        let sims = programs.values().chain([&self.world.around.sim]);
        let outside: usize = sims
            .map(|sim| {
                sim.received.lock().unwrap().len()
                    + sim.enquiries.lock().unwrap().len()
                    + sim.sent_files.lock().unwrap().len()
                    + usize::try_from(*sim.acted.lock().unwrap()).unwrap()
            })
            .sum();
        i64::try_from(outside).unwrap()
    }
}

/// A registration of another connector, with its own type and operations.
fn other(connector: &str, kind: &str, operations: &[(&str, OperationKind)]) -> Registration {
    let mut made = registration(connector);
    kind.clone_into(made.types.first_mut().unwrap());
    made.operations = operations.iter().map(|(n, k)| operation(n, *k)).collect();
    made.rules = connectors::Rules {
        files: if kind == "core_banking" {
            registration(connector).rules.files
        } else {
            Vec::new()
        },
        ..connectors::Rules::default()
    };
    made
}

/// Releases a connector with a program of its own and opens it.
async fn connected(world: &World, made: Registration) {
    let connector = made.connector_id.clone();
    let sim = Arc::new(Sim::new(good(&made)));
    let programs = &world.around.programs;
    programs.lock().unwrap().insert(connector, sim);
    world.open_with(&made).await;
}

/// The connectors that the situation speaks of. `net-a` is always there.
async fn connectors_of(world: &World, given: &str) {
    let mut net = registration("net-a");
    if given == "the operation needs a consent" {
        net.operations[1].consent = true;
    }
    world.open_with(&net).await;
    if given.contains("biller") || given.contains("external system") {
        connected(world, biller("biller", &[])).await;
    }
    if given.contains("slots") {
        let mut made = biller("biller", &[]);
        made.operations.iter_mut().for_each(|o| o.per_minute = 1);
        connected(world, made).await;
    }
    if given.contains("model") {
        connected(world, biller("assistant", &["Answer", "Summarise"])).await;
    }
    if given.contains("file server") || given.contains("target") || given.contains("host") {
        let names = ["DeliverFile", "Deliver", "GetDelivery"];
        let operations = names.map(|n| (n, OperationKind::Effect));
        connected(world, other("files-a", "file_delivery", &operations)).await;
    }
    if given.contains("statement")
        || given.contains("checksum")
        || given.contains("file") && !given.contains("server")
    {
        let operations = [("GetStatement", OperationKind::Reading)];
        connected(world, other("core-a", "core_banking", &operations)).await;
    }
    if given.contains("switch") {
        let names = "IssueCard ActivateCard SetCardState SetControls ReplaceCard StartDetailsView";
        let operations: Vec<_> = names
            .split(' ')
            .map(|n| (n, OperationKind::Effect))
            .collect();
        let mut made = other("switch-a", "card_processor", &operations);
        made.rules.callbacks = registration("switch-a").rules.callbacks;
        connected(world, made).await;
    }
}

/// `bill-a`, which looks up and pays bills.
fn biller(kind: &str, more: &[&str]) -> Registration {
    let named = [
        "ListBillers",
        "ValidateReference",
        "LookUpBill",
        "GetPayment",
    ];
    let mut operations: Vec<_> = named
        .iter()
        .chain(more)
        .map(|n| (*n, OperationKind::Reading))
        .collect();
    operations.push(("PayBill", OperationKind::Value));
    operations.push(("SendNotice", OperationKind::Effect));
    let mut made = other("bill-a", kind, &operations);
    let notice = made.operations.last_mut().unwrap();
    notice.purposes.push("payment".to_owned());
    if kind == "biller" {
        let mut files = registration("bill-a").rules.files;
        "settlement_report".clone_into(&mut files.first_mut().unwrap().kind);
        made.rules.files = files;
    }
    made
}

/// A payment that is sent and ends as the mode says.
async fn sent(world: &World, mode: Mode, names: &mut Vec<(String, String)>) -> String {
    world.around.sim.set(mode);
    let id = pay(world, 1).await;
    round(world).await;
    world.around.sim.set(Mode::Honest);
    // The key of payment 1 stands for the sample key of the request.
    names.push((key(2), key(1)));
    names.push((sample(1), id.clone()));
    let body = world.module.content_hash([crate::calls::BODY].into_iter());
    names.push(("a".repeat(64), body));
    id
}

fn sample(n: u8) -> String {
    key(n)
}

async fn target(world: &World) {
    let module = <op::PutTarget as kit_contract::Declared>::OPERATION.access[0].modules[0];
    let caller = admitted::<op::PutTarget>(module);
    let request = PutTargetRequest::accept(json!({
        "targetRef": "acme-files", "connectorId": "files-a",
        "way": "CONNECTOR_TARGET_WAY_SFTP", "host": "files.example.org", "port": 22,
        "path": "/in", "signInName": "wallet", "hostKeySha256": "a".repeat(64),
        "evidence": "apr_01m8qedc00e008000000000001",
    }))
    .unwrap();
    let mut ctx = world.context();
    let put = world.module.put_target(&mut ctx, &caller, request).await;
    put.map(drop).map_err(|halt| format!("{halt:?}")).unwrap();
}

fn offered(world: &World, name: &str, number: i64, sha: &str) {
    let sim = world.around.sim_of("core-a");
    let listed = ListedFile {
        name: name.to_owned(),
        size: 2048,
        sha256: None,
    };
    let read = FileRead::Read(Box::new(crate::files::chained(number, sha, 3)));
    let mut files = sim.files.lock().unwrap();
    files.retain(|f| f.0.name != name);
    files.push((listed, Some(read)));
}

/// Takes the statement with this number by hand and names its ID.
async fn brought(world: &World, name: &str, number: i64, sign: &str) -> String {
    let sha = sign.repeat(64);
    offered(world, name, number, &sha);
    let ask = Ask::new(
        <op::AddFile as kit_contract::Declared>::OPERATION,
        Caller::Staff,
    )
    .unwrap();
    let staff = crate::world::fresh::<op::AddFile>(&ask);
    let request = connectors::AddFileRequest {
        connector_id: Code::parse("core-a").unwrap(),
        kind: Code::parse("account_statement").unwrap(),
        name: PersonalText::new(name.to_owned()),
        size: 2048,
        sha256: kit_contract::Hash::parse(&sha).unwrap(),
        sealed_parts: vec![Base64::parse(&crate::calls::base64(name)).unwrap()],
        reason_code: Code::parse("no_file_server").unwrap(),
    };
    let mut ctx = world.context();
    let added = world.module.add_file(&mut ctx, &staff, request).await;
    let added = added.map_err(|halt| format!("{halt:?}")).unwrap();
    added.file.id.as_str().to_owned()
}

async fn files(world: &World, given: &str, names: &mut Vec<(String, String)>) {
    let sha = "a".repeat(64);
    match given {
        "a file has arrived" | "the file was processed" => {
            let id = brought(world, "statement-12.xml", 12, "a").await;
            names.push((sample(5), id));
        }
        "statements are expected" | "size or checksum do not agree" => {
            offered(world, "statement-12.xml", 12, &sha);
        }
        "an earlier file is missing" => {
            brought(world, "statement-11.xml", 11, "e").await;
            let mut ctx = world.context();
            world.module.process_files(&mut ctx).await.unwrap();
            offered(world, "statement-14.xml", 14, &sha);
        }
        _ => {}
    }
    if given == "the file was processed" {
        let mut ctx = world.context();
        world.module.process_files(&mut ctx).await.unwrap();
        offered(world, "statement-12.xml", 12, &"c".repeat(64));
    }
}

/// The one number of the minute is used up.
async fn looked_up(world: &World) {
    let caller = admitted::<op::CallDirect>(Module::Accounts);
    let mut request = crate::calls::direct(world, 9, "LookUpBill", crate::calls::BODY);
    request.connector_id = Code::parse("bill-a").unwrap();
    let mut ctx = world.context();
    let done = world.module.call_direct(&mut ctx, &caller, request).await;
    done.map(drop).map_err(|halt| format!("{halt:?}")).unwrap();
}

/// A callback that names no call, waited for long enough: the item that staff decide.
async fn item(world: &World, names: &mut Vec<(String, String)>) {
    world.around.settings.lock().unwrap().match_wait = core::time::Duration::ZERO;
    let request = connectors::DeliverRequest::accept(json!({
        "connectorId": "net-a", "rawHash": "d".repeat(64),
        "callbacks": [{"callbackRef": "9", "name": "PaymentFinished", "type": "payment_network",
            "requestKey": "00000000-0000-4000-9000-000000000077",
            "contentParts": ["{}"]}],
    }))
    .unwrap();
    let caller = admitted::<op::Deliver>(Module::Connectors);
    let mut ctx = world.context();
    let done = world.module.deliver(&mut ctx, &caller, request).await;
    done.map(drop).map_err(|halt| format!("{halt:?}")).unwrap();
    world.advance(1);
    world.module.hand_callbacks(&mut ctx, 10).await.unwrap();
    world.advance(-1);
    let found = world.db.ask(
        "SELECT id || ' ' || subject_ref FROM connector.open_item WHERE kind = 'reference_unknown'",
    );
    let (id, subject) = found.split_once(' ').unwrap();
    names.push((sample(6), id.to_owned()));
    names.push((sample(7), subject.to_owned()));
}

/// The report of the registered build, as the suite of its build signs it.
pub(crate) fn sample_report(n: u8) -> connectors::ConnectorReport {
    let mut made = crate::reports::report(n, START);
    made.id = kit_contract::UuidText::parse(&sample(n)).unwrap();
    made.behaviour_hash = kit_contract::Hash::parse(&"bb".repeat(32)).unwrap();
    sign_report(&mut made, 6);
    made
}

async fn reported(world: &World) {
    let caller = crate::reports::staff::<op::ImportReport>();
    let request = connectors::ImportReportRequest {
        report: sample_report(8),
    };
    let done = change!(world, op::ImportReport, import_report, caller, request);
    done.map(drop).map_err(|e| format!("{e:?}")).unwrap();
}

/// What reaches the program before the request of the sample.
fn scripted(world: &World, given: &str) {
    let bill = world.around.sim_of("bill-a");
    let mut answer = reply(Class::Done, None);
    answer.external_ref = Some("EXT-2".to_owned());
    answer.content = vec![PersonalText::new("{\"amountDue\":\"12000\"}".to_owned())];
    match given {
        "a biller is connected" => *bill.answer.lock().unwrap() = Some(answer),
        "the external system refuses" => {
            let mut refused = reply(Class::Refused, None);
            refused.external_code = Some("AC04".to_owned());
            *bill.answer.lock().unwrap() = Some(refused);
        }
        "the external system is silent" | "the external system is silent after a payment" => {
            bill.set(Mode::Silent);
        }
        "the change lacks a signature" => {
            *world.around.sim.gate_refuses.lock().unwrap() = Some(true);
        }
        "the test with the new credential fails" => {
            *world.around.sim.gate_refuses.lock().unwrap() = Some(false);
        }
        "the host is not permitted" => {
            *world.around.sim_of("files-a").gate_refuses.lock().unwrap() = Some(false);
        }
        _ => {}
    }
    let callback = ConnectorInboundCallback {
        callback_ref: Code::parse("1").unwrap(),
        name: Code::parse("PaymentReceived").unwrap(),
        r#type: Code::parse("payment_network").unwrap(),
        external_message_id: None,
        request_key: None,
        external_ref: None,
        occurred_at: None,
        answer_by: None,
        content_parts: vec![PersonalText::new("{}".to_owned())],
        statement: None,
    };
    let forged = Reading::Refused(connectors::ConnectorRefusalReason::Signature);
    let mut messages = world.around.sim.messages.lock().unwrap();
    messages.push(("c2VhbGVk".to_owned(), Reading::Read(vec![callback])));
    messages.push(("Zm9yZ2Vk".to_owned(), forged));
}

/// The situation of a sample.
pub(crate) async fn staged(given: &str) -> Stage {
    let world = World::new().await;
    connectors_of(&world, given).await;
    let mut names = Vec::new();
    let path = world
        .db
        .ask("SELECT callback_path FROM connector.registration WHERE connector_id = 'net-a'");
    names.push(("q7m2k9x4c1v8b5n3z6a0s2d4f8".to_owned(), path));
    scripted(&world, given);
    if given == "slots and queue are full" {
        looked_up(&world).await;
    }
    files(&world, given, &mut names).await;
    match given {
        "a call is unknown" | "a call with money is unknown" => {
            sent(&world, Mode::Lost, &mut names).await;
            enquiry_answers(&world);
        }
        "the call is done" => {
            let mut answer = reply(Class::Done, None);
            answer.external_ref = Some("EXT-1".to_owned());
            let (instruction, permit) = crate::calls::payment(1, &key(1)).statements();
            let pair = (instruction.as_str(), permit.as_str());
            answer.statement = Some(outcome(
                "net-a",
                pair,
                proofs::SeenResult::Executed,
                "EXT-1",
            ));
            answer.record = Some(Box::new(Masking {
                request_hash: "a".repeat(64),
                answer_hash: "a".repeat(64),
                masked: vec![Message {
                    sent: true,
                    at: "2026-11-30T00:53:20.000Z".to_owned(),
                    sha256: "a".repeat(64),
                    body_parts: vec!["{\"account\":\"....\"}".to_owned()],
                }],
            }));
            *world.around.sim.answer.lock().unwrap() = Some(answer);
            sent(&world, Mode::Honest, &mut names).await;
            *world.around.sim.answer.lock().unwrap() = None;
        }
        "the target is pending" | "the target of the delivery is pending" => target(&world).await,
        "a report exists" => reported(&world).await,
        "the suite can run" => *world.around.report.lock().unwrap() = Some(sample_report(8)),
        "an item is open" => item(&world, &mut names).await,
        "an item that needs two people, approved by one" => {
            sent(&world, Mode::Lost, &mut names).await;
            item(&world, &mut names).await;
        }
        "the connector is paused" => {
            let ask = Ask::new(
                <op::Pause as kit_contract::Declared>::OPERATION,
                Caller::Staff,
            )
            .unwrap();
            let caller = crate::world::fresh::<op::Pause>(&ask);
            let request = connectors::PauseRequest::accept(
                json!({"connectorId": "net-a", "reasonCode": "incident"}),
            )
            .unwrap();
            let done = change!(world, op::Pause, pause, caller, request);
            done.map(drop).map_err(|e| format!("{e:?}")).unwrap();
        }
        _ => {}
    }
    let _ = world.db.ask(COUNTED);
    Stage { world, names }
}

fn enquiry_answers(world: &World) {
    let (instruction, permit) = crate::calls::payment(1, &key(1)).statements();
    let pair = (instruction.as_str(), permit.as_str());
    let mut answer = reply(Class::Done, None);
    answer.external_ref = Some("EXT-1".to_owned());
    answer.statement = Some(outcome(
        "net-a",
        pair,
        proofs::SeenResult::Executed,
        "EXT-1",
    ));
    *world.around.sim.enquiry_answer.lock().unwrap() = Some(answer);
}

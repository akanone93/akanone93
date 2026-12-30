// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Files from outside, refused as a whole or handed over in order, and payment files.

use connectors::{
    AddFileRequest, ConnectorApi as _, ConnectorDecision as Decision, DecideOpenItemRequest,
    FileRead, ListedFile, OperationKind, ReadFile, ReadLine, op,
};
use kit_contract::testing::Ask;
use kit_contract::{
    Admitted, Approval, Base64, Caller, Code, Hash, Module, PersonalText, UuidText,
};

use crate::calls::{base64, built, key, payment, state, store, stored};
use crate::sim::Mode;
use crate::world::{World, good, operation, registration};

const DAY: i64 = 86_400_000;

fn sha(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

/// A statement of `lines` credits of 100 with the number `number`.
fn statement(number: i64, sha256: &str, lines: i64) -> ReadFile {
    let balance = |units| vec![(units, "XAF".to_owned())];
    ReadFile {
        size: 2048,
        sha256: sha256.to_owned(),
        file_number: number,
        previous_number: number - 1,
        line_count: lines,
        total_debit: Vec::new(),
        total_credit: vec![(u64::try_from(lines).unwrap() * 100, "XAF".to_owned())],
        opening: balance(number * 1_000_000),
        closing: balance(number * 1_000_000 + lines * 100),
        calculated: Vec::new(),
        lines: (1..=lines)
            .map(|line| ReadLine {
                line,
                debit: None,
                credit: Some((100, "XAF".to_owned())),
                content: vec![PersonalText::new(format!("{{\"ref\":{line}}}"))],
                statement: None,
            })
            .collect(),
        faults: Vec::new(),
    }
}

/// Numbers that follow on balances.
pub(crate) fn chained(number: i64, sha256: &str, lines: i64) -> ReadFile {
    let mut read = statement(number, sha256, lines);
    let opening = 500 + (number - 1) * 300;
    read.opening = vec![(opening, "XAF".to_owned())];
    read.closing = vec![(opening + lines * 100, "XAF".to_owned())];
    read
}

fn offer(world: &World, name: &str, read: Option<ReadFile>) {
    let listed = ListedFile {
        name: name.to_owned(),
        size: read.as_ref().map_or(2048, |r| r.size),
        sha256: read.as_ref().map(|r| r.sha256.clone()),
    };
    let mut files = world.around.sim.files.lock().unwrap();
    files.retain(|f| f.0.name != name);
    files.push((listed, read.map(|r| FileRead::Read(Box::new(r)))));
}

/// One round of the calendar and of the processing.
async fn run(world: &World) {
    let mut ctx = world.context();
    world.module.fetch_due(&mut ctx, "net-a").await.unwrap();
    world.module.process_files(&mut ctx).await.unwrap();
}

async fn ready() -> World {
    let world = World::new().await;
    world.open("net-a").await;
    world
}

fn states(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(name || ':' || state, ' ' ORDER BY name, state), '') \
         FROM connector.file WHERE name <> ''",
    )
}

fn handed(world: &World) -> usize {
    world
        .around
        .book
        .lines
        .lock()
        .unwrap()
        .iter()
        .map(|p| p.lines.len())
        .sum()
}

async fn decide(world: &World, kind: &str, decision: Decision) -> bool {
    let id = world.db.ask(&format!(
        "SELECT id FROM connector.open_item WHERE kind = '{kind}' AND state = 'open'"
    ));
    let ask = Ask::new(
        <op::DecideOpenItem as kit_contract::Declared>::OPERATION,
        Caller::Staff,
    )
    .unwrap()
    .showing(&[Approval::FourEyes, Approval::Reason]);
    let admitted: Admitted<op::DecideOpenItem> = crate::world::fresh(&ask);
    let request = DecideOpenItemRequest {
        item_id: UuidText::parse(&id).unwrap(),
        decision,
        reason_code: Code::parse("checked").unwrap(),
        call_id: None,
        evidence_ref: None,
        wait_until: None,
    };
    let done = change!(
        world,
        op::DecideOpenItem,
        decide_open_item,
        admitted,
        request
    );
    done.is_ok()
}

// Verifies: CNX-051, CNX-054.
// Example: CNX-051/a.
#[tokio::test]
async fn a_file_is_checked_whole_and_goes_on_after_a_stop() {
    let world = ready().await;
    let mut wrong = chained(1, &sha(1), 700);
    wrong.faults = vec![(612, "amount".to_owned()), (613, "Jane Doe 699".to_owned())];
    offer(&world, "bad.xml", Some(wrong));
    let mut short = chained(1, &sha(2), 3);
    short.line_count = 4;
    offer(&world, "cut.xml", Some(short));
    let mut unbalanced = chained(1, &sha(3), 3);
    unbalanced.closing[0].0 += 1;
    offer(&world, "sum.xml", Some(unbalanced));
    run(&world).await;
    assert_eq!(
        states(&world),
        "bad.xml:refused cut.xml:refused sum.xml:refused"
    );
    assert_eq!(handed(&world), 0);
    // No text of the program reaches a record or an event.
    let faults = world
        .db
        .ask("SELECT faults::text FROM connector.file WHERE name = 'bad.xml'");
    assert!(
        !faults.contains("Jane") && faults.contains("612"),
        "{faults}"
    );

    *world.around.book.takes.lock().unwrap() = Some(1);
    offer(&world, "one.xml", Some(chained(1, &sha(4), 1200)));
    run(&world).await;
    assert_eq!(handed(&world), 500);
    assert!(states(&world).contains("one.xml:processing"));
    *world.around.book.takes.lock().unwrap() = None;
    let (mut a, mut b) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world.module.process_files(&mut a),
        world.module.process_files(&mut b)
    );
    first.unwrap();
    second.unwrap();
    assert!(states(&world).contains("one.xml:processed"));
    let lines = world.around.book.lines.lock().unwrap();
    let mut places: Vec<i64> = lines
        .iter()
        .flat_map(|p| p.lines.iter().map(|l| l.line))
        .collect();
    places.sort_unstable();
    places.dedup();
    assert_eq!(places, (1..=1200).collect::<Vec<_>>());
}

// Verifies: CNX-052, CNX-053.
#[tokio::test]
async fn repeats_changes_and_gaps() {
    let world = ready().await;
    offer(&world, "a.xml", Some(chained(1, &sha(1), 3)));
    run(&world).await;
    run(&world).await;
    assert_eq!(
        (handed(&world), states(&world).as_str()),
        (3, "a.xml:processed")
    );
    // The same number with one line more.
    let mut changed = chained(1, &sha(2), 4);
    // The new fourth line reads as the first one does: it is a further payment.
    changed.lines[3].content = vec![PersonalText::new("{\"ref\":1}".to_owned())];
    offer(&world, "a.xml", Some(changed));
    run(&world).await;
    assert!(states(&world).contains("a.xml:changed"));
    assert_eq!(handed(&world), 3);
    assert!(decide(&world, "file_changed", Decision::Accept).await);
    run(&world).await;
    assert_eq!(handed(&world), 4, "only the new line is handed over");
    // Number 3 arrives before number 2.
    offer(&world, "c.xml", Some(chained(3, &sha(3), 3)));
    run(&world).await;
    assert!(states(&world).contains("c.xml:waiting"));
    let pushed =
        world.by_hand("UPDATE connector.file SET state = 'processing' WHERE name = 'c.xml'");
    assert!(pushed.unwrap_err().contains("earlier file"));
    let back = world.by_hand("UPDATE connector.file SET state = 'received' WHERE name = 'a.xml'");
    assert!(back.unwrap_err().contains("not drawn"));
    assert!(decide(&world, "file_gap", Decision::Skip).await);
    run(&world).await;
    assert!(
        states(&world).contains("c.xml:processed"),
        "{}",
        states(&world)
    );
}

// Verifies: CNX-058, CNX-059.
// Example: CNX-058/a.
#[tokio::test]
async fn hostile_files_are_refused_and_others_read() {
    let world = ready().await;
    for name in ["../up.xml", "a/b.xml", ".hidden", "<script>.xml"] {
        offer(&world, name, Some(chained(1, &sha(9), 1)));
    }
    let mut huge = chained(1, &sha(5), 1);
    huge.size = 1 << 40;
    offer(&world, "huge.xml", Some(huge));
    offer(&world, "endless.zip", None);
    offer(&world, "good.xml", Some(chained(1, &sha(6), 2)));
    run(&world).await;
    assert_eq!(
        states(&world),
        "endless.zip:refused good.xml:processed huge.xml:refused"
    );
    assert_eq!(world.around.alarms.lock().unwrap().len(), 4);
    assert_eq!(handed(&world), 2);
}

// Verifies: CNX-050.
#[tokio::test]
async fn an_expected_file_that_does_not_come_is_missing() {
    let world = ready().await;
    run(&world).await;
    let expected = "SELECT coalesce(string_agg(state, ' '), '') FROM connector.file";
    assert_eq!(world.db.ask(expected), "expected");
    world.advance(61 * 60_000);
    run(&world).await;
    assert_eq!(world.db.ask(expected), "missing");
    let told = "SELECT count(*) FROM connector.open_item WHERE kind = 'file_missing'";
    assert_eq!(world.db.ask(told), "1");
    offer(&world, "late.xml", Some(chained(1, &sha(7), 1)));
    run(&world).await;
    assert_eq!(world.db.ask(expected), "processed");
    world.advance(DAY - 61 * 60_000);
    run(&world).await;
    assert!(world.db.ask(expected).contains("expected"));
}

// Verifies: CNX-052.
#[tokio::test]
async fn a_file_brought_by_hand_is_checked_like_a_fetched_one() {
    let world = ready().await;
    offer(&world, "hand.xml", Some(chained(1, &sha(1), 2)));
    let request = AddFileRequest {
        connector_id: Code::parse("net-a").unwrap(),
        kind: Code::parse("account_statement").unwrap(),
        name: PersonalText::new("hand.xml".to_owned()),
        size: 2048,
        sha256: Hash::parse(&sha(1)).unwrap(),
        sealed_parts: vec![Base64::parse("aGFuZC54bWw=").unwrap()],
        reason_code: Code::parse("no_server").unwrap(),
    };
    let ask = Ask::new(
        <op::AddFile as kit_contract::Declared>::OPERATION,
        Caller::Staff,
    )
    .unwrap();
    let mut ctx = world.context();
    let mut add = async |request: AddFileRequest| {
        let staff: Admitted<op::AddFile> = crate::world::fresh(&ask);
        let done = world.module.add_file(&mut ctx, &staff, request).await;
        done.map(|a| a.file.file_number)
            .map_err(|halt| format!("{halt:?}"))
    };
    // The reader finds another checksum: refused at once, and kept as a fetched one.
    let mut wrong = request.clone();
    wrong.sha256 = Hash::parse(&sha(2)).unwrap();
    assert!(add(wrong.clone()).await.unwrap_err().contains("WLT-1630"));
    assert!(add(wrong).await.unwrap_err().contains("WLT-1630"));
    assert_eq!(states(&world), "hand.xml:refused");
    assert_eq!(add(request.clone()).await, Ok(1));
    assert_eq!(add(request.clone()).await, Ok(1));
    assert_eq!(states(&world), "hand.xml:received hand.xml:refused");
    let mut round = world.context();
    world.module.process_files(&mut round).await.unwrap();
    assert_eq!(states(&world), "hand.xml:processed hand.xml:refused");
    // Number 3 before number 2, and number 1 again with other content.
    for (name, number, content, code) in [
        ("third.xml", 3, 3, "WLT-1632"),
        ("again.xml", 1, 4, "WLT-1631"),
    ] {
        offer(&world, name, Some(chained(number, &sha(content), 2)));
        let mut other = request.clone();
        other.name = PersonalText::new(name.to_owned());
        other.sha256 = Hash::parse(&sha(content)).unwrap();
        other.sealed_parts = vec![Base64::parse(&base64(name)).unwrap()];
        let refused = add(other).await.unwrap_err();
        assert!(refused.contains(code), "{refused}");
    }
}

fn batch() -> connectors::Registration {
    let mut registration = registration("net-a");
    registration
        .operations
        .push(operation("CollectDebit", OperationKind::Value));
    registration.rules.outgoing = vec!["CollectDebit".to_owned()];
    registration
}

async fn pay_in_file(world: &World, n: u8) -> String {
    let key = key(n);
    let payment = payment(n, &key);
    let (instruction, permit) = payment.statements_as("CollectDebit");
    let content = built(Some((&instruction, &permit)));
    world
        .around
        .book
        .built
        .lock()
        .unwrap()
        .push((key.clone(), content));
    let mut request = stored(world, &payment, crate::calls::BODY);
    request.operation = Code::parse("CollectDebit").unwrap();
    store(world, Module::Movement, request).await.unwrap()
}

// Verifies: CNX-055, CNX-056.
#[tokio::test]
async fn a_payment_file_holds_each_request_once() {
    let world = World::new().await;
    *world.around.sim.health.lock().unwrap() = Some(good(&batch()));
    world.open_with(&batch()).await;
    let one = pay_in_file(&world, 1).await;
    let two = pay_in_file(&world, 2).await;
    crate::calls::round(&world).await;
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 0);
    let mut ctx = world.context();
    world.module.send_files(&mut ctx, "net-a").await.unwrap();
    world.module.send_files(&mut ctx, "net-a").await.unwrap();
    let files = world.around.sim.sent_files.lock().unwrap().clone();
    assert_eq!((files.len(), files[0].1.len()), (1, 2));
    assert!(
        files[0]
            .1
            .iter()
            .all(|l| l.instruction.is_some() && l.permit.is_some())
    );
    assert!(
        state(&world, &one).starts_with("accepted"),
        "{}",
        state(&world, &one)
    );
    assert!(state(&world, &two).starts_with("accepted"));
    assert_eq!(states(&world), format!("{}:sent", files[0].0));

    // A lost answer leaves the requests unknown; they are never written again.
    world.around.sim.set(Mode::Lost);
    let three = pay_in_file(&world, 3).await;
    world.module.send_files(&mut ctx, "net-a").await.unwrap();
    world.module.send_files(&mut ctx, "net-a").await.unwrap();
    assert!(state(&world, &three).starts_with("unknown"));
    assert_eq!(world.around.sim.sent_files.lock().unwrap().len(), 2);
    assert_eq!(world.around.sim.payments(), 3);
}

// Verifies: CFG-100.
// The weekend is Friday and Saturday, the holiday moves, and no weekday stands in the code.
#[tokio::test]
async fn files_are_expected_on_the_business_days_of_the_calendar() {
    let world = World::new().await;
    world.open("net-a").await;
    let mut ctx = world.context();
    let day = 86_400_000;
    let expected = || {
        world.db.ask(
            "SELECT coalesce(string_agg(day::text, ' ' ORDER BY day), '-') FROM connector.file",
        )
    };
    let calendar = |holiday: &str| {
        Some(serde_json::json!({"weekend": [5, 6], "holidays": [{"date": holiday}]}))
    };
    // Monday 2026-11-30 is a holiday; then it moves to Tuesday.
    *world.around.calendar.lock().unwrap() = calendar("2026-11-30");
    world.module.fetch_due(&mut ctx, "net-a").await.unwrap();
    assert_eq!(expected(), "-");
    *world.around.calendar.lock().unwrap() = calendar("2026-12-01");
    world.module.fetch_due(&mut ctx, "net-a").await.unwrap();
    assert_eq!(expected(), "2026-11-30");
    // Tuesday to Sunday: the holiday and the weekend bring nothing, Sunday is a working day.
    for _ in 0..6 {
        world.advance(day);
        world.module.fetch_due(&mut ctx, "net-a").await.unwrap();
    }
    assert_eq!(expected(), "2026-11-30 2026-12-02 2026-12-03 2026-12-06");
}

// Verifies: CFG-100.
#[tokio::test]
async fn a_date_without_a_calendar_stops_the_file_time_with_an_item() {
    let world = World::new().await;
    world.open("net-a").await;
    let mut ctx = world.context();
    // No calendar, and one that calls every day a business day.
    for calendar in [
        None,
        Some(serde_json::json!({"weekend": [], "holidays": []})),
        Some(serde_json::json!({"weekend": [6, 7], "holidays": [{"date": "2025-01-01"}]})),
    ] {
        *world.around.calendar.lock().unwrap() = calendar;
        world.module.fetch_due(&mut ctx, "net-a").await.unwrap();
        world.module.send_files(&mut ctx, "net-a").await.unwrap();
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM connector.file"), "0");
    let items = world.db.ask(
        "SELECT string_agg(subject_ref, ' ' ORDER BY subject_ref) FROM connector.open_item \
         WHERE kind = 'calendar_missing'",
    );
    assert_eq!(
        items,
        "account_statement:2026-11-30 payment_file:2026-11-30"
    );
}

// Verifies: CNX-052.
#[tokio::test]
async fn a_changed_line_names_where_its_earlier_value_stands() {
    let world = ready().await;
    offer(&world, "a.xml", Some(chained(1, &sha(1), 3)));
    run(&world).await;
    let mut changed = chained(1, &sha(2), 4);
    changed.lines[1].content = vec![PersonalText::new("{\"ref\":\"other\"}".to_owned())];
    offer(&world, "a.xml", Some(changed));
    run(&world).await;
    assert!(decide(&world, "file_changed", Decision::Accept).await);
    run(&world).await;
    let first = world
        .db
        .ask("SELECT id FROM connector.file WHERE state = 'processed' AND NOT accepted");
    let lines = world.around.book.lines.lock().unwrap();
    let found: Vec<_> = lines[1]
        .lines
        .iter()
        .map(|l| {
            let file = l.earlier_file_id.as_ref().map(|f| f.as_str().to_owned());
            (l.line, file, l.earlier_line)
        })
        .collect();
    // The second line replaces the second one; the fourth is an addition.
    assert_eq!(found, vec![(2, Some(first), Some(2)), (4, None, None)]);
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! General ledger, figures and warehouse, attacked: a code without mapping, sums that do
//! not balance or were changed, a second posting, a day left out, a person in an extract
//! or in a figure, and changes by the role of the module.

use core::fmt::Write as _;
use std::collections::BTreeMap;

use aws_lc_rs::digest;
use kit_contract::Code;
use kit_errors::GeneralError;
use kit_ids::{Instant, PartyId};
use kit_money::{Currency, Money};
use reporting::{
    Alert, DayExport, GetFiguresRequest, GlMapping, GlTotal, ListDeliveriesRequest,
    RepeatDeliveryRequest, ReportDelivery, ReportError, ReportFigure, WarehouseMode, apply, op,
};

use crate::world::{
    BASE, DAY_MILLIS, MAKER, NOW, PARTY, Stop, World, change, fact, general, read, refused,
};

const DAY: &str = "2026-11-29";
const NEXT: &str = "2026-11-30";
/// No step of a pass failed.
const NONE: [&str; 0] = [];

fn hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        write!(text, "{byte:02x}").unwrap();
    }
    text
}

fn export(day: &str, lines: &[(&str, i64, i64)]) -> DayExport {
    let money = |v| Money::new(Currency::parse("USD").unwrap(), v);
    let mut context = digest::Context::new(&digest::SHA256);
    let mut parts = vec![format!("plux.ledger.export.v1|{day}")];
    parts.extend(lines.iter().map(|(a, d, c)| format!("{a}|USD|{d}|{c}")));
    for part in parts {
        context.update(&u64::try_from(part.len()).unwrap().to_be_bytes());
        context.update(part.as_bytes());
    }
    DayExport {
        totals: (lines.iter())
            .map(|(account, debit, credit)| GlTotal {
                account: (*account).to_owned(),
                debit: money(*debit),
                credit: money(*credit),
            })
            .collect(),
        control_sum: hex(context.finish().as_ref()),
    }
}

fn mapping(codes: &[&str]) -> GlMapping {
    let accounts = codes.iter().map(|c| ((*c).to_owned(), format!("GL-{c}")));
    GlMapping {
        version: 1,
        accounts: accounts.collect::<BTreeMap<_, _>>(),
    }
}

fn days(world: &World, list: &[(&str, DayExport)]) {
    let mut closed = world.fakes.closed_days.lock().unwrap();
    let mut exports = world.fakes.exports_of_days.lock().unwrap();
    for (day, export) in list {
        closed.push((*day).to_owned());
        exports.insert((*day).to_owned(), export.clone());
    }
}

async fn pass(world: &World) -> Vec<&'static str> {
    let mut context = world.context();
    let pass = world.module.run_due(&mut context).await.unwrap();
    pass.faults.iter().map(|fault| fault.0).collect()
}

fn count(world: &World, wanted: impl Fn(&Alert) -> bool) -> usize {
    let alerts = world.fakes.alerts.lock().unwrap();
    alerts.iter().filter(|alert| wanted(alert)).count()
}

async fn repeat(world: &World, day: &str, target: &str) -> Result<ReportDelivery, Stop> {
    let admitted = world.staff::<op::RepeatDelivery>(MAKER, &BASE);
    let request = RepeatDeliveryRequest {
        business_date: kit_ids::BusinessDate::parse(day).unwrap(),
        target: Code::parse(target).unwrap(),
    };
    change!(world, repeat_delivery, admitted, request).map(|a| a.delivery)
}

// Verifies: RPT-050, RPT-051.
// Example: RPT-051/a.
#[tokio::test]
async fn a_day_that_cannot_be_mapped_whole_is_not_sent() {
    let world = World::new().await;
    world.settings(|s| s.gl_mapping = Some(mapping(&["1000", "2000"])));
    let unmapped = export(DAY, &[("1000", 5, 0), ("4300", 0, 5)]);
    let unbalanced = export(NEXT, &[("1000", 5, 0), ("2000", 0, 4)]);
    days(&world, &[(DAY, unmapped), (NEXT, unbalanced)]);
    assert_eq!(pass(&world).await, NONE);
    assert_eq!(world.ledger.got.lock().unwrap().len(), 0);
    assert_eq!(count(&world, |a| matches!(a, Alert::GlRefused(_))), 2);
    refused(
        repeat(&world, DAY, "general_ledger").await,
        ReportError::GlMappingIncomplete,
    );
    // Changed after the ledger summed it: balanced, mapped, and still not sent.
    let mut changed = export(NEXT, &[("1000", 5, 0), ("2000", 0, 5)]);
    changed.control_sum = "0".repeat(64);
    world
        .fakes
        .exports_of_days
        .lock()
        .unwrap()
        .insert(NEXT.to_owned(), changed);
    assert_eq!(pass(&world).await, NONE);
    assert_eq!(world.ledger.got.lock().unwrap().len(), 0);
    // With the code mapped the blocked day leaves, and each block was alerted once.
    world.settings(|s| s.gl_mapping = Some(mapping(&["1000", "2000", "4300"])));
    assert_eq!(pass(&world).await, NONE);
    assert_eq!(world.ledger.got.lock().unwrap().len(), 1);
    assert_eq!(count(&world, |a| matches!(a, Alert::GlRefused(_))), 2);
}

// Verifies: RPT-050, RPT-052.
#[tokio::test]
async fn a_day_is_sent_until_its_receipt_and_repeated_with_the_same_file() {
    let world = World::new().await;
    world.settings(|s| s.gl_mapping = Some(mapping(&["1000", "2000"])));
    let lines: &[(&str, i64, i64)] = &[("1000", 5, 0), ("2000", 0, 5)];
    days(
        &world,
        &[(DAY, export(DAY, lines)), (NEXT, export(NEXT, lines))],
    );
    *world.ledger.down.lock().unwrap() = true;
    assert_eq!(pass(&world).await, NONE);
    world.set_clock(NOW + DAY_MILLIS);
    assert_eq!(pass(&world).await, NONE);
    assert_eq!(pass(&world).await, NONE);
    assert_eq!(count(&world, |a| matches!(a, Alert::GlNoReceipt(_))), 2);
    *world.ledger.down.lock().unwrap() = false;
    assert_eq!(pass(&world).await, NONE);
    assert_eq!(pass(&world).await, NONE);
    let delivered = "SELECT count(*) FROM report.kit_outbox";
    assert_eq!(world.count(delivered), 2);
    let shown = repeat(&world, DAY, "general_ledger").await.unwrap();
    assert_eq!(shown.state.as_str(), "queued");
    assert_eq!(pass(&world).await, NONE);
    let got = world.ledger.got.lock().unwrap().clone();
    let of_day: Vec<_> = got.iter().filter(|one| one.0.contains(DAY)).collect();
    assert_eq!(of_day.len(), 5);
    assert!(of_day.iter().all(|one| *one == of_day[0]));
    general(
        repeat(&world, "2026-11-01", "general_ledger").await,
        GeneralError::NotFound,
    );
    let admitted = world.staff::<op::ListDeliveries>(MAKER, &BASE);
    let request = ListDeliveriesRequest {
        page_size: Some(1),
        page_token: None,
    };
    let first = read!(world, list_deliveries, admitted, request).unwrap();
    assert_eq!(first.deliveries[0].business_date.to_string(), NEXT);
    let admitted = world.staff::<op::ListDeliveries>(MAKER, &BASE);
    let request = ListDeliveriesRequest {
        page_size: Some(1),
        page_token: first.next_page_token,
    };
    let second = read!(world, list_deliveries, admitted, request).unwrap();
    assert_eq!(second.deliveries[0].business_date.to_string(), DAY);
    assert_eq!(second.next_page_token, None);
}

// Verifies: RPT-050, RPT-051, RPT-052.
#[tokio::test]
async fn the_database_refuses_unbalanced_lines_and_a_changed_file() {
    let world = World::new().await;
    world.settings(|s| s.gl_mapping = Some(mapping(&["1000", "2000"])));
    let lines: &[(&str, i64, i64)] = &[("1000", 5, 0), ("2000", 0, 5)];
    days(&world, &[(DAY, export(DAY, lines))]);
    assert_eq!(pass(&world).await, NONE);
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.MapDay', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "UPDATE report.gl_delivery SET file = 'x', control_sum = sha256('x')",
        "UPDATE report.gl_delivery SET business_date = '2026-11-28'",
        "DELETE FROM report.gl_delivery",
        "INSERT INTO report.gl_line (business_date, account, currency, debit, credit) \
         VALUES ('2026-11-29', 'GL-9', 'USD', 1, 1)",
        "INSERT INTO report.gl_delivery (business_date, state, source_sum, mapping_version, \
         control_sum, file, line_count) \
         VALUES ('2026-11-30', 'queued', sha256('s'), 1, sha256('x'), 'x', 1)",
    ] {
        let role = "SET LOCAL ROLE report_write";
        world
            .db
            .psql("report", &["BEGIN", cause, role, statement, "COMMIT"])
            .unwrap_err();
    }
}

async fn figures(world: &World, page: &str) -> Vec<ReportFigure> {
    let admitted = world.staff::<op::GetFigures>(MAKER, &["wallet.report.figures"]);
    let request = GetFiguresRequest {
        page: Code::parse(page).unwrap(),
    };
    read!(world, get_figures, admitted, request)
        .unwrap()
        .figures
}

/// `persons` persons with one payment of 100 each.
async fn payments(world: &World, kind: &str, persons: u32) {
    let mut context = world.context();
    for n in 0..persons {
        let mut one = fact("movements", &format!("{kind}{n}"), NEXT, kind, 100);
        let mut id = [0_u8; 16];
        id[..4].copy_from_slice(&n.to_be_bytes());
        id[6] = 0x70;
        id[8] = 0x80;
        id[15] = u8::try_from(kind.len()).unwrap();
        one.party_id = Some(PartyId::from_bytes(id).unwrap());
        apply(&mut context, &one).await.unwrap();
    }
    let now = Instant::from_unix_millis(NOW).unwrap();
    world
        .module
        .covered(&mut context, "movements", now)
        .await
        .unwrap();
}

fn shown(figures: &[ReportFigure], code: &str) -> Vec<(String, String)> {
    let mut found: Vec<_> = (figures.iter())
        .filter(|f| f.code.as_str() == code)
        .map(|f| (f.filter.as_str().to_owned(), f.value.to_string()))
        .collect();
    found.sort();
    found
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = list.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned()));
    own.collect()
}

// Verifies: RPT-053, RPT-054.
// Example: RPT-054/a.
#[tokio::test]
async fn a_group_of_few_persons_is_never_shown() {
    let world = World::new().await;
    payments(&world, "p2p_transfer", 6).await;
    assert_eq!(figures(&world, "payments").await, []);
    assert_eq!(figures(&world, "overview").await, []);
    payments(&world, "merchant_payment", 12).await;
    payments(&world, "bill", 15).await;
    payments(&world, "own_transfer", 20).await;
    let by_type = figures(&world, "payments").await;
    assert_eq!(
        shown(&by_type, "payment_count"),
        pairs(&[("USD.30d.bill", "15"), ("USD.30d.other", "18")])
    );
    let total = figures(&world, "overview").await;
    assert_eq!(shown(&total, "payment_count"), pairs(&[("USD.30d", "33")]));
    assert_eq!(
        shown(&total, "payment_value"),
        pairs(&[("USD.30d", "33.00")])
    );
    assert!(total.iter().all(|f| f.source.as_str() == "movements"));
}

// Verifies: RPT-053.
#[tokio::test]
async fn figures_of_balances_follow_their_account_codes() {
    let world = World::new().await;
    world
        .fill(
            "ledger_balances",
            NEXT,
            &[
                ("a", "2000", 700),
                ("b", "2100", 300),
                ("c", "4000", 90),
                ("d", "5100", 20),
            ],
        )
        .await;
    let found = figures(&world, "overview").await;
    for (code, value) in [
        ("customer_money", "7.00"),
        ("float", "3.00"),
        ("fee_income", "0.90"),
        ("net_revenue", "0.70"),
    ] {
        assert_eq!(shown(&found, code), pairs(&[("USD", value)]), "{code}");
    }
    // Without data a figure is left out, not zero.
    assert_eq!(shown(&found, "open_points"), []);
}

fn files(world: &World) -> Vec<String> {
    let got = world.warehouse.got.lock().unwrap();
    let text = |one: &(String, Vec<u8>)| String::from_utf8(one.1.clone()).unwrap();
    got.iter().map(text).collect()
}

fn lines_of<'a>(files: &'a [String], head: &str) -> Vec<&'a str> {
    let file = files.iter().find(|file| file.starts_with(head)).unwrap();
    file.lines().skip(2).collect()
}

// Verifies: RPT-055, RPT-056, RPT-058.
// Example: RPT-056/a.
#[tokio::test]
async fn the_extract_names_nobody_and_keeps_its_order() {
    let world = World::new().await;
    world.settings(|s| s.warehouse_mode = WarehouseMode::DailyFiles);
    let mut context = world.context();
    let one = fact("movements", "m1", DAY, "p2p_transfer", 100);
    apply(&mut context, &one).await.unwrap();
    days(&world, &[(DAY, export(DAY, &[]))]);
    *world.warehouse.down.lock().unwrap() = true;
    pass(&world).await;
    assert_eq!(world.warehouse.got.lock().unwrap().len(), 1);
    *world.warehouse.down.lock().unwrap() = false;
    pass(&world).await;
    let first = files(&world);
    assert_eq!(
        first[0], first[1],
        "the first file is tried again, no later one before it"
    );
    assert!(
        first
            .iter()
            .all(|file| !file.contains("pty_") && !file.contains("m1"))
    );
    let movements = lines_of(&first[1..], "plux.warehouse.v1|movements|2026-11-29|1|1\n");
    let person = movements[0].split(',').nth(1).unwrap().to_owned();
    assert!(person.starts_with("psn_"));
    assert!(first[1].contains("record,person,business_date,category,currency,amount,entry\n"));

    let party = PartyId::parse(PARTY).unwrap();
    world.module.erased(&mut context, party).await.unwrap();
    // A late event does not bring the person back.
    let late = fact("movements", "m2", NEXT, "p2p_transfer", 5);
    apply(&mut context, &late).await.unwrap();
    assert_eq!(world.count("SELECT count(party_id) FROM report.fact"), 0);
    days(&world, &[(NEXT, export(NEXT, &[]))]);
    world.warehouse.got.lock().unwrap().clear();
    pass(&world).await;
    let next = files(&world);
    let gone = lines_of(&next, "plux.warehouse.v1|deletion_list|2026-11-30|1|1\n");
    assert_eq!(gone, [person.as_str()]);
    assert!(next.iter().all(|file| !file.contains("pty_")));

    let shown = repeat(&world, DAY, "warehouse").await.unwrap();
    assert_eq!(shown.state.as_str(), "queued");
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.Extract', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "INSERT INTO report.warehouse_batch (day, data_set, schema_version, content, sha256, \
         row_count, state) VALUES ('2026-12-01', 'x', 1, 'pty_1', sha256('pty_1'), 1, 'queued')",
        "UPDATE report.warehouse_batch SET content = 'y', sha256 = sha256('y')",
    ] {
        let role = "SET LOCAL ROLE report_write";
        world
            .db
            .psql("report", &["BEGIN", cause, role, statement, "COMMIT"])
            .unwrap_err();
    }
}

/// The sum of each data set and currency over all extracts, and how many records they count.
fn extracted(files: &[String]) -> BTreeMap<(String, String, String), (i64, i64)> {
    let mut sums = BTreeMap::new();
    for file in files {
        let set = file.split('|').nth(1).unwrap().to_owned();
        for line in file.lines().skip(2).filter(|_| set != "deletion_list") {
            let cells: Vec<&str> = line.split(',').collect();
            let key = (set.clone(), cells[2].to_owned(), cells[3].to_owned());
            let one = sums.entry(key).or_insert((0, 0));
            one.0 += cells[5].parse::<i64>().unwrap();
            one.1 += if cells[6] == "counted" { 1 } else { -1 };
        }
    }
    sums.retain(|_, sum| *sum != (0, 0));
    sums
}

// Verifies: RPT-060 (P, F).
#[tokio::test]
async fn what_comes_late_goes_with_the_next_extract_and_the_sum_stays_that_of_the_books() {
    let world = World::new().await;
    world.settings(|s| s.warehouse_mode = WarehouseMode::DailyFiles);
    let mut context = world.context();
    let mut all = Vec::new();
    // A fixed sequence without a pattern: new records, changed ones, ones that go back to an
    // older day or are no longer there, and a receiver that is away for some of the days.
    let mut seed = 7_u64;
    let mut next = |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695);
        (seed >> 33) % below
    };
    for (round, day) in ["2026-11-26", "2026-11-27", "2026-11-28", DAY, NEXT]
        .iter()
        .enumerate()
    {
        let version = u64::try_from(round).unwrap() + 1;
        for _ in 0..25 {
            let set = ["movements", "fees"][usize::try_from(next(2)).unwrap()];
            let kind = ["p2p_transfer", "cash_in"][usize::try_from(next(2)).unwrap()];
            let on = format!("2026-11-{}", 26 + next(version));
            let amount = i64::try_from(next(1000)).unwrap();
            let mut one = fact(set, &format!("r{}", next(30)), &on, kind, amount);
            one.version = i64::try_from(version * 100 + next(90)).unwrap();
            apply(&mut context, &one).await.unwrap();
        }
        let away = format!(
            "UPDATE report.fact SET live = false, version = version + 1 WHERE record_key = 'r{round}'"
        );
        by_hand(&world, &away);
        *world.warehouse.down.lock().unwrap() = round % 2 == 1;
        days(&world, &[(day, export(day, &[]))]);
        pass(&world).await;
        if round % 2 == 0 {
            all = files(&world);
            all.sort();
            all.dedup();
            let own = world.lines(
                "SELECT data_set || ',' || business_date || ',' || category || ',' || \
                 sum(amount) || ',' || count(*) FROM report.fact WHERE live \
                 GROUP BY data_set, business_date, category ORDER BY 1",
            );
            let held = extracted(&all).into_iter();
            let held: Vec<String> = held
                .map(|((set, on, kind), (sum, count))| format!("{set},{on},{kind},{sum},{count}"))
                .collect();
            assert_eq!(held, own, "after {day}");
        }
    }
    let last = "plux.warehouse.v1|movements|2026-11-30|";
    let late = all.iter().find(|file| file.starts_with(last)).unwrap();
    assert!(late.contains(",2026-11-27,") && late.contains(",taken_back\n"));
    assert_eq!(world.count("SELECT count(*) FROM report.extract_line"), 0);
    assert_eq!(
        world.count("SELECT count(*) FROM report.extract_waiting"),
        0
    );
}

// Verifies: RPT-060 (F).
#[tokio::test]
async fn lines_that_were_taken_before_a_crash_are_in_the_next_file_and_name_no_erased_person() {
    let world = World::new().await;
    world.settings(|s| s.warehouse_mode = WarehouseMode::DailyFiles);
    let mut context = world.context();
    let one = fact("movements", "m1", DAY, "p2p_transfer", 100);
    apply(&mut context, &one).await.unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.TakeExtract', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE report_write";
    let take = "SELECT report.take_extract('2026-11-29', 10)";
    let stop = ["BEGIN", cause, role, take, "COMMIT"];
    world.db.psql("report", &stop).unwrap();
    let held = "SELECT count(party_id) FROM report.extract_line";
    assert_eq!(world.count(held), 1);
    // Nobody puts a line or a record in or changes one by hand.
    for statement in [
        "INSERT INTO report.extract_line (data_set, record_key, business_date, category, entry) \
         VALUES ('movements', 'x', '2026-11-29', 'x', 'counted')",
        "UPDATE report.extract_line SET amount = 1",
        "UPDATE report.extracted SET amount = 1",
        "DELETE FROM report.extract_waiting",
    ] {
        let tried = ["BEGIN", cause, role, statement, "COMMIT"];
        world.db.psql("report", &tried).unwrap_err();
    }
    let party = PartyId::parse(PARTY).unwrap();
    world.module.erased(&mut context, party).await.unwrap();
    assert_eq!(world.count(held), 0);
    days(&world, &[(DAY, export(DAY, &[]))]);
    pass(&world).await;
    let sent = files(&world);
    let lines = lines_of(&sent, "plux.warehouse.v1|movements|2026-11-29|1|1\n");
    assert!(lines[0].ends_with(",,2026-11-29,p2p_transfer,USD,100,counted"));
}

// Verifies: RPT-025, RPT-056.
#[tokio::test]
async fn a_file_that_holds_an_erased_person_is_removed() {
    let world = World::new().await;
    let mut context = world.context();
    let one = fact("movements", "m1", NEXT, "p2p_transfer", 100);
    apply(&mut context, &one).await.unwrap();
    let now = Instant::from_unix_millis(NOW).unwrap();
    world
        .module
        .covered(&mut context, "movements", now)
        .await
        .unwrap();
    world.settings(|s| {
        let mut own = s.definitions[0].clone();
        own.code = "by_person".to_owned();
        own.data_set = "movements".to_owned();
        own.period = reporting::ReportPeriod::Day;
        own.columns = ["party_id", "amount"].map(str::to_owned).to_vec();
        own.grouping.clear();
        own.filters.clear();
        own.checks.clear();
        own.kind = reporting::ReportKind::Management;
        own.class = reporting::ReportClass::Confidential;
        own.area = "finance".to_owned();
        s.definitions = vec![own];
    });
    let mut rights = BASE.to_vec();
    rights.push("wallet.report.personal");
    crate::runs::ask(&world, "by_person", &rights)
        .await
        .unwrap();
    world.work().await;
    assert!(!world.fakes.files.lock().unwrap().is_empty());
    // Only the erasure takes a line away, not the role of the module.
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.Erase', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE report_write";
    let delete = "DELETE FROM report.run_line";
    world
        .db
        .psql("report", &["BEGIN", cause, role, delete, "COMMIT"])
        .unwrap_err();
    let party = PartyId::parse(PARTY).unwrap();
    world.module.erased(&mut context, party).await.unwrap();
    assert!(world.fakes.files.lock().unwrap().is_empty());
    assert_eq!(
        world.count("SELECT count(*) FROM report.run WHERE state = 'expired'"),
        1
    );
}

/// A change as the module could write it.
fn by_hand(world: &World, statement: &str) {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.TakeExtract', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE report_write";
    let all = ["BEGIN", cause, role, statement, "COMMIT"];
    world.db.psql("report", &all).unwrap();
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Definitions and read models: what is refused, and events that come twice or late.

use kit_ids::Instant;
use kit_money::{Currency, Money};
use reporting::{
    Applied, Definition, Fact, ReportClass, ReportError, ReportFormat, ReportKind, ReportPeriod,
    age, apply, check, totals,
};

use crate::world::World;

fn definition() -> Definition {
    Definition {
        code: "trial_balance".into(),
        version: 1,
        data_set: "ledger_balances".into(),
        columns: vec!["category".into(), "amount".into()],
        filters: vec!["business_date".into()],
        grouping: vec!["category".into()],
        period: ReportPeriod::Day,
        formats: vec![ReportFormat::Csv],
        templates: Vec::new(),
        class: ReportClass::Confidential,
        owner: "finance".into(),
        area: "finance".into(),
        receivers: Vec::new(),
        kind: ReportKind::Financial,
        checks: Vec::new(),
    }
}

// Verifies: RPT-002.
// Example: RPT-002/a.
#[test]
fn a_definition_that_reaches_too_far_is_refused() {
    assert!(check(&definition()).is_ok());
    let changes: [fn(&mut Definition); 9] = [
        |d| d.class = ReportClass::Open,
        |d| d.columns.push("balance_of_all".into()),
        |d| d.filters.push("party_id".into()),
        |d| d.grouping.push("unknown".into()),
        |d| d.data_set = "pin_secrets".into(),
        |d| d.formats.push(ReportFormat::Xml),
        |d| d.columns.clear(),
        |d| d.columns = vec!["amount".into(); 101],
        |d| d.data_set = "movements".into(),
    ];
    for (place, change) in changes.iter().enumerate() {
        let mut broken = definition();
        change(&mut broken);
        let refused = check(&broken).map(|set| set.code);
        assert_eq!(
            refused,
            Err(ReportError::DefinitionInvalid),
            "change {place}"
        );
    }
}

// Verifies: RPT-004.
#[test]
fn every_field_is_documented() {
    for set in reporting::DATA_SETS {
        for field in set.fields {
            assert!(!field.meaning.is_empty(), "{}.{}", set.code, field.name);
        }
    }
}

// Verifies: RPT-006.
#[test]
fn old_missing_or_future_data_is_not_used_for_money() {
    let now = Instant::from_unix_millis(1_000_000).unwrap();
    let at = |millis| Instant::from_unix_millis(millis).ok();
    let refused = Err(ReportError::DataNotCurrent);
    assert_eq!(age(ReportKind::Financial, at(700_000), now, 300), Ok(300));
    assert_eq!(age(ReportKind::Financial, at(699_000), now, 300), refused);
    assert_eq!(age(ReportKind::Regulatory, None, now, 300), refused);
    assert_eq!(age(ReportKind::Management, at(0), now, 300), Ok(1000));
    assert_eq!(
        age(ReportKind::Management, at(1_001_000), now, 300),
        refused
    );
    assert_eq!(age(ReportKind::Management, None, now, 300), refused);
}

fn movement(key: &str, version: i64, currency: &str, minor_units: i64) -> Fact {
    Fact {
        data_set: "movements",
        record_key: key.into(),
        version,
        business_date: "2026-12-01".into(),
        category: "transfer".into(),
        amount: Some(Money::new(Currency::parse(currency).unwrap(), minor_units)),
        party_id: None,
        detail: None,
    }
}

// Verifies: RPT-007, RPT-014.
// Example: RPT-007/a.
#[tokio::test]
async fn an_event_that_comes_twice_or_late_counts_once() {
    let world = World::new().await;
    let mut context = world.context();
    let steps = [
        (movement("m1", 2, "XAF", 250), Applied::Applied),
        (movement("m1", 2, "XAF", 250), Applied::Old),
        (movement("m1", 1, "XAF", 900), Applied::Old),
        (movement("m1", 2, "XAF", 251), Applied::Conflict),
        (movement("m2", 1, "XAF", 100), Applied::Applied),
        (movement("m3", 1, "USD", 100), Applied::Applied),
    ];
    for (fact, expected) in steps {
        assert_eq!(
            apply(&mut context, &fact).await.unwrap(),
            expected,
            "{fact:?}"
        );
    }
    let found = totals(&mut context, "movements", "2026-12-01", "2026-12-01")
        .await
        .unwrap()
        .unwrap();
    let found: Vec<_> = found
        .iter()
        .map(|t| (t.currency.as_deref(), t.minor_units, t.records))
        .collect();
    assert_eq!(
        found,
        [(Some("USD"), Some(100), 1), (Some("XAF"), Some(350), 2)]
    );
    let unknown = totals(&mut context, "pin_secrets", "2026-12-01", "2026-12-01").await;
    assert_eq!(unknown.unwrap(), None);
}

// Verifies: RPT-007, RPT-009.
#[tokio::test]
async fn the_database_refuses_to_go_back_and_to_write_elsewhere() {
    let world = World::new().await;
    let mut context = world.context();
    apply(&mut context, &movement("m1", 2, "XAF", 250))
        .await
        .unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.ApplyEvent', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "UPDATE report.fact SET version = 1, amount = 0",
        "UPDATE report.fact SET amount = 0",
        "DELETE FROM report.fact",
    ] {
        let run = [
            "BEGIN",
            cause,
            "SET LOCAL ROLE report_write",
            statement,
            "COMMIT",
        ];
        assert!(world.db.psql("postgres", &run).is_err(), "{statement}");
    }
    // No table outside the own schema and the kit can be changed by the role.
    let elsewhere = world.db.ask(
        "SELECT count(*) FROM pg_tables WHERE schemaname NOT IN
             ('report', 'kit', 'pg_catalog', 'information_schema')
         AND has_table_privilege('report_write',
             format('%I.%I', schemaname, tablename), 'INSERT, UPDATE, DELETE')",
    );
    assert_eq!(elsewhere, "0");
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Records and movements are compared in both directions.

use std::time::Duration;

use kit_db::{At, Cause, DbError};
use kit_errors::RecordId;
use kit_flow::{Difference, Finding, MovementView, RecordView, compare, list_for_staff};
use kit_ids::{BusinessDate, Instant, MovementId};
use kit_jobs::Plan;

use crate::harness::migrated;
use crate::modules::Sample;
use crate::sample::START;

const HOUR: Duration = Duration::from_hours(1);
const COMPARE: Plan = Plan::new("savings.Compare");

fn now() -> At {
    At(Instant::from_unix_millis(START).unwrap())
}

fn record(number: u8) -> RecordId {
    RecordId::parse(&format!("sav_01jv000000e00800000000000{number}")).unwrap()
}

fn movement(number: u8) -> MovementId {
    MovementId::parse(&format!("mov_01jv000000e00800000000000{number}")).unwrap()
}

fn held(number: u8, names: u8, open: bool) -> RecordView {
    RecordView {
        record: record(number),
        movement: movement(names),
        open,
    }
}

fn moved(number: u8, of: u8, final_since: Option<At>) -> MovementView {
    MovementView {
        movement: movement(number),
        record: record(of),
        final_since,
    }
}

// Verifies: ARC-103.
#[test]
fn every_kind_of_difference_is_found_from_both_sides() {
    let ago = |time| Some(now().earlier(time));
    let records = [
        held(1, 1, true),
        held(2, 2, true),
        held(3, 3, false),
        held(4, 4, true),
        held(5, 6, false),
        held(7, 7, false),
    ];
    let movements = [
        moved(1, 1, ago(HOUR)),
        moved(2, 2, ago(Duration::from_millis(3_599_999))),
        moved(3, 3, None),
        moved(6, 8, ago(HOUR)),
        moved(7, 7, ago(HOUR)),
        moved(8, 9, ago(HOUR)),
        moved(9, 7, ago(HOUR)),
    ];
    let found = |number, names, difference| Finding {
        record: record(number),
        movement: movement(names),
        difference,
    };
    assert_eq!(
        compare(&records, &movements, now(), HOUR),
        [
            found(1, 1, Difference::OpenAfterFinal { overdue: true }),
            found(2, 2, Difference::OpenAfterFinal { overdue: false }),
            found(3, 3, Difference::ClosedBeforeFinal),
            found(4, 4, Difference::MovementMissing),
            found(5, 6, Difference::NamesAnother),
            found(8, 6, Difference::RecordMissing),
            found(9, 8, Difference::RecordMissing),
            found(7, 9, Difference::NotNamed),
        ]
    );
}

// Verifies: ARC-103.
// Example: ARC-103/a.
#[tokio::test]
async fn an_overdue_record_stands_in_the_list_with_both_ids() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let records = [held(1, 1, true), held(2, 2, true)];
    let movements = [
        moved(1, 1, Some(now().earlier(HOUR * 2))),
        moved(2, 2, Some(now())),
    ];
    let findings = compare(&records, &movements, now(), HOUR);
    assert_eq!(findings.len(), 2);
    let day = BusinessDate::parse("2026-09-21").unwrap();
    let findings = &findings;
    for new in [1, 0] {
        let listed: Result<_, DbError> = ctx
            .transaction_boxed(Cause::job("savings.Compare"), |tx| {
                Box::pin(list_for_staff(tx, Sample, &COMPARE, day, findings))
            })
            .await;
        // An entry that stands there already is not counted again.
        assert_eq!(listed, Ok(new));
    }
    let listed = "SELECT string_agg(concat_ws(' ', name, key, state, reason), ',')
        FROM sample.kit_jobs";
    assert_eq!(
        database.ask(listed),
        format!(
            "savings.Compare {}:{}:2026-09-21 failed open_after_final",
            record(1),
            movement(1)
        )
    );
}

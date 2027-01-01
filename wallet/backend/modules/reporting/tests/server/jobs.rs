// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The pass that does what is due: two instances at once, a notice that fails, and how long
//! the file of a sent return is kept.

use core::time::Duration;

use kit_ids::{BusinessDate, Instant, StaffId};
use reporting::{Alert, Definition, Due, Obligation, Scheduled, delivered};

use crate::world::{CHECKER, DAY_MILLIS, MAKER, NOW, World};

fn scheduled(world: &World) {
    let day = BusinessDate::parse("2026-11-30").unwrap();
    world.settings(|s| {
        let found = delivered().into_iter().find(|d| d.code == "trial_balance");
        s.definitions = vec![Definition {
            receivers: vec![StaffId::parse(MAKER).unwrap()],
            ..found.unwrap()
        }];
        s.scheduled = vec![Scheduled {
            definition_code: "trial_balance".to_owned(),
            from: day,
            to: day,
        }];
        s.calendar = vec![Obligation {
            code: "monthly_return".to_owned(),
            definition_code: "trial_balance".to_owned(),
            due: vec![Due {
                at: Instant::from_unix_millis(NOW + 10 * DAY_MILLIS).unwrap(),
                remind_at: Instant::from_unix_millis(NOW - 1).unwrap(),
            }],
        }];
    });
    let mut rights = world.fakes.rights.lock().unwrap();
    for right in ["wallet.report.view", "wallet.report.confidential"] {
        rights.push((MAKER.to_owned(), right.to_owned()));
    }
}

fn count(world: &World, wanted: impl Fn(&Alert) -> bool) -> usize {
    let alerts = world.fakes.alerts.lock().unwrap();
    alerts.iter().filter(|alert| wanted(alert)).count()
}

// Verifies: RPT-008, RPT-022, RPT-030, RPT-035.
#[tokio::test(flavor = "multi_thread")]
async fn two_instances_at_once_do_each_thing_once() {
    let world = World::new().await;
    scheduled(&world);
    world
        .fill("ledger_balances", "2026-11-30", &[("a", "cash", 5)])
        .await;
    world
        .fakes
        .closed_days
        .lock()
        .unwrap()
        .push("2026-11-30".to_owned());
    let (mut one, mut two) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world.module.run_due(&mut one),
        world.module.run_due(&mut two)
    );
    for pass in [first.unwrap(), second.unwrap()] {
        assert!(pass.faults.is_empty(), "{:?}", pass.faults);
    }
    // A later pass repeats nothing, also when the data was read again meanwhile.
    world
        .fill("ledger_balances", "2026-11-30", &[("a", "cash", 7)])
        .await;
    let later = world.module.run_due(&mut one).await.unwrap();
    assert!(later.ran && later.faults.is_empty(), "{:?}", later.faults);
    assert_eq!(world.count("SELECT count(*) FROM report.run"), 1);
    assert_eq!(world.count("SELECT count(*) FROM report.submission"), 1);
    assert_eq!(world.count("SELECT count(*) FROM report.nightly"), 1);
    assert_eq!(count(&world, |a| matches!(a, Alert::ReportFor(..))), 1);
    assert_eq!(count(&world, |a| matches!(a, Alert::DueSoon(_))), 1);
}

// Verifies: RPT-028.
#[tokio::test]
async fn a_notice_that_was_not_taken_is_given_again_once() {
    let world = World::new().await;
    scheduled(&world);
    world.settings(|s| s.calendar.clear());
    world
        .fill("ledger_balances", "2026-11-30", &[("a", "cash", 5)])
        .await;
    *world.fakes.alerts_failing.lock().unwrap() = 1;
    let mut context = world.context();
    let pass = world.module.run_due(&mut context).await.unwrap();
    assert!(!pass.faults.is_empty());
    assert_eq!(count(&world, |a| matches!(a, Alert::ReportFor(..))), 1);
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(count(&world, |a| matches!(a, Alert::ReportFor(..))), 1);
    assert_eq!(world.count("SELECT count(*) FROM report.notified"), 1);
}

// Verifies: RPT-025, RPT-036.
#[tokio::test]
async fn the_file_of_a_sent_return_stays_for_the_time_of_retention() {
    let world = World::new().await;
    scheduled(&world);
    world.settings(|s| s.scheduled.clear());
    world
        .fill("ledger_balances", "2026-11-30", &[("a", "cash", 5)])
        .await;
    let mut context = world.context();
    world.module.obligations(&mut context).await.unwrap();
    let run = crate::runs::ask(&world, "trial_balance", &crate::world::BASE)
        .await
        .unwrap();
    world.work().await;
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'report.SubmitReport', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let step = |set: &str| {
        let statement = format!("UPDATE report.submission SET {set}");
        world
            .db
            .psql("postgres", &["BEGIN", cause, &statement, "COMMIT"])
    };
    let attach = format!(
        "state = 'prepared', preparer = '{MAKER}', (report_id, sha256) = \
         (SELECT id, sha256 FROM report.run)"
    );
    step(&attach).unwrap();
    step(&format!("state = 'approved', approver = '{CHECKER}'")).unwrap();
    // While it is owed, the database itself refuses to end its file.
    let expire = "UPDATE report.run SET state = 'expired'";
    world
        .db
        .psql("postgres", &["BEGIN", cause, expire, "COMMIT"])
        .unwrap_err();
    step("state = 'sending', sending_since = now()").unwrap();
    step(&format!(
        "state = 'submitted', receipt_ref = 'RC1', \
         submitted_at = timestamptz 'epoch' + {NOW} * interval '1 millisecond'"
    ))
    .unwrap();
    let day = |n: i64| NOW + n * DAY_MILLIS;
    world.set_clock(day(400));
    // Not known how long: kept.
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 0);
    world.settings(|s| s.retention = Some(Duration::from_hours(500 * 24)));
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 0);
    assert!(!world.fakes.files.lock().unwrap().is_empty(), "{run:?}");
    world.set_clock(day(501));
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 1);
    assert!(world.fakes.files.lock().unwrap().is_empty());
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How data comes in: the rebuild and the comparison with the owners, events that may not
//! fill, the delivered definitions and the report of tax residence.

use kit_ids::{BusinessDate, Instant, PartyId};
use kit_money::{Currency, Money};
use reporting::{Alert, Applied, ReportState, Residence, Total, check, delivered, totals};

use crate::runs::{DAY, ask};
use crate::world::{BASE, NOW, PARTY, PARTY_TWO, World, fact};

// Verifies: RPT-003.
#[test]
fn every_delivered_definition_is_there_and_passes_its_check() {
    let definitions = delivered();
    assert_eq!(definitions.len(), 40);
    for definition in &definitions {
        assert!(check(definition).is_ok(), "{}", definition.code);
    }
}

// Verifies: RPT-005, RPT-007, RPT-008.
#[tokio::test]
async fn a_rebuild_follows_the_owner_and_a_difference_alerts() {
    let world = World::new().await;
    let mut context = world.context();
    let balance = fact("ledger_balances", "x", DAY, "cash", 1);
    let refused = world.module.take(&mut context, &balance).await.unwrap();
    assert_eq!(refused, Applied::Refused);
    world
        .fill("movements", DAY, &[("m1", "a", 1), ("m2", "a", 2)])
        .await;
    let day = BusinessDate::parse(DAY).unwrap();
    assert!(
        world
            .module
            .compare(&mut context, "movements", day)
            .await
            .unwrap()
    );
    world.fill("movements", DAY, &[("m1", "a", 5)]).await;
    let found = totals(&mut context, "movements", DAY, DAY)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((found[0].minor_units, found[0].records), (Some(5), 1));
    world.fakes.extra.lock().unwrap().push(Total {
        category: "b".to_owned(),
        currency: None,
        minor_units: None,
        records: 1,
    });
    assert!(
        !world
            .module
            .compare(&mut context, "movements", day)
            .await
            .unwrap()
    );
    let alerts = world.fakes.alerts.lock().unwrap().clone();
    assert_eq!(
        alerts,
        [Alert::DataDiffers {
            data_set: "movements".to_owned(),
            day
        }]
    );
    let later = Instant::from_unix_millis(NOW + 1).unwrap();
    assert!(
        world
            .module
            .covered(&mut context, "movements", later)
            .await
            .is_err()
    );
}

// Verifies: RPT-059.
#[tokio::test]
async fn the_residence_report_lists_who_has_no_or_another_declaration() {
    let world = World::new().await;
    world.settings(|s| s.residence_reports = vec!["residence_year".to_owned()]);
    let balance = Money::new(Currency::parse("USD").unwrap(), 10);
    let of = |party: &str, declared: &[&str], place: &str| Residence {
        party_id: PartyId::parse(party).unwrap(),
        declared: declared.iter().map(|&d| d.to_owned()).collect(),
        place: Some(place.to_owned()),
        balance,
        version: 1,
    };
    *world.fakes.residence.lock().unwrap() =
        vec![of(PARTY, &[], "AA"), of(PARTY_TWO, &["BB"], "AA")];
    let mut context = world.context();
    let day = BusinessDate::parse(DAY).unwrap();
    world
        .module
        .fill(&mut context, "tax_residence", day)
        .await
        .unwrap();
    let mut personal = BASE.to_vec();
    personal.push("wallet.report.personal");
    world
        .fakes
        .areas
        .lock()
        .unwrap()
        .push("regulator".to_owned());
    let run = ask(&world, "residence_year", &personal).await.unwrap();
    world.work().await;
    assert_eq!(
        world.count(
            "SELECT count(*) FROM report.run_line
             WHERE category IN ('missing', 'contradicts') AND party_id IS NOT NULL"
        ),
        2
    );
    assert_eq!(
        world.count("SELECT count(*) FROM report.run WHERE state = 'ready'"),
        1
    );
    let admitted = world.staff::<reporting::op::GetReport>(crate::world::MAKER, &personal);
    let request = reporting::GetReportRequest { report_id: run.id };
    let answer = crate::world::read!(world, get_report, admitted, request).unwrap();
    assert_eq!(answer.report.state, ReportState::Ready);
}

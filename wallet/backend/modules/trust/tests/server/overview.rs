// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The overview of the own security.

use kit_contract::Code;
use tokio::time::Instant;
use trust::{
    Attention, GetSecurityOverviewRequest, GetSecurityOverviewResponse, TrustApi, TrustHint,
    TrustPointCode as Point, op,
};

use crate::calls::put_off;
use crate::world::{OWNER, World, at, key, person, timing};

async fn overview(world: &World, hint: Option<TrustHint>) -> GetSecurityOverviewResponse {
    let admitted = person::<op::GetSecurityOverview>(OWNER, key()).unwrap();
    let request = GetSecurityOverviewRequest {
        system_outdated: hint,
        notifications_off: None,
    };
    let mut ctx = world.context();
    let done = world
        .module
        .get_security_overview(&mut ctx, &admitted, request);
    done.await.unwrap()
}

fn codes(answer: &GetSecurityOverviewResponse) -> Vec<Point> {
    answer.points.iter().map(|p| p.code).collect()
}

fn needed() -> Attention {
    Attention {
        needed: true,
        since: Some(at("2026-12-01T09:15:04.120Z")),
        reference: None,
    }
}

// Verifies: TRS-001. Example: TRS-001/a.
#[tokio::test(flavor = "multi_thread")]
async fn points_come_most_important_first_with_one_action_each() {
    let world = World::new().await;
    world.stub.state().points.insert("pin", Some(needed()));
    world
        .stub
        .state()
        .points
        .insert("new_phone_or_recovery", Some(needed()));
    world.stop().await;
    let answer = overview(&world, Some(TrustHint::Yes)).await;
    assert_eq!(
        codes(&answer),
        [
            Point::OpenReportOrStop,
            Point::NewPhoneOrRecovery,
            Point::Pin,
            Point::StopCode,
            Point::SystemOutdated,
        ]
    );
    assert!(!answer.incomplete && !answer.nothing_needs_attention);
    let pin = answer.points.iter().find(|p| p.code == Point::Pin).unwrap();
    assert_eq!(pin.action, Code::parse("change_pin").unwrap());
    assert!(pin.since.is_some());
}

// Verifies: TRS-001, TRS-002.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_module_leaves_its_point_out_and_never_says_all_is_well() {
    let world = World::new().await;
    world.new_code(OWNER.approving(1)).await.unwrap();
    let all_well = overview(&world, Some(TrustHint::Unknown)).await;
    assert!(all_well.nothing_needs_attention && all_well.points.is_empty());
    world.stub.state().points.insert("pin", None);
    world.stub.state().points.insert("limits", Some(needed()));
    let started = Instant::now();
    let answer = overview(&world, None).await;
    assert!(
        started.elapsed() < timing().point * 4,
        "{:?}",
        started.elapsed()
    );
    assert_eq!(codes(&answer), [Point::Limits]);
    assert!(answer.incomplete && !answer.nothing_needs_attention);
    world.stub.state().points.insert(
        "limits",
        Some(Attention {
            needed: false,
            since: None,
            reference: None,
        }),
    );
    let answer = overview(&world, None).await;
    assert!(answer.points.is_empty() && !answer.nothing_needs_attention);
}

// Verifies: TRS-003.
#[tokio::test(flavor = "multi_thread")]
async fn a_point_is_put_off_for_90_days_and_one_marked_always_stays() {
    let world = World::new().await;
    world.stub.state().points.insert("pin", Some(needed()));
    world.stop().await;
    put_off(&world, OWNER, Point::Pin).await.unwrap();
    for point in [Point::OpenReportOrStop, Point::NewPhoneOrRecovery] {
        assert_eq!(put_off(&world, OWNER, point).await.unwrap_err(), "WLT-0002");
    }
    assert_eq!(
        codes(&overview(&world, None).await),
        [Point::OpenReportOrStop, Point::StopCode]
    );
    let days =
        world.ask("SELECT round(extract(epoch FROM until - now()) / 86400) FROM trust.put_off");
    assert_eq!(days, "90");
    world.force(
        "put_off",
        "UPDATE trust.put_off SET until = now() - interval '1 s'",
    );
    assert!(codes(&overview(&world, None).await).contains(&Point::Pin));
}

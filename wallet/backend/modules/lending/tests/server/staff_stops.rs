// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Work of staff: the number for a contact, a release of the allowance, and a stop at every
//! boundary of each with the repeat under the same key.

use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use kit_contract::testing::Ask;
use kit_contract::{Approval, Body, Caller, UuidText};
use kit_flow::Boundaries;
use serde_json::{Value, json};

use crate::stops::StopAt;
use crate::suite::dispatch;
use crate::world::{Answer, World, code_of, operation};

const LOAN: &str = "lon_01m8qedc00e008000000000001";

/// One call of staff under the key of this number.
pub(crate) async fn staff(world: &World, key: u32, name: &str, request: Value) -> Answer {
    let approvals: &[Approval] =
        if matches!(name, "StopPenalty" | "RecordContact" | "DecideApplication") {
            &[Approval::Permission, Approval::Reason]
        } else {
            &[Approval::FourEyes, Approval::Reason]
        };
    let text = format!("01890000-0000-7000-8000-{key:012x}");
    let ask = match name {
        "CancelLoan" | "RequestHardship" => crate::world::customer(name),
        "AcceptHardshipOption" => crate::world::customer(name).showing(&[Approval::Approve]),
        _ => {
            let ask = Ask::new(operation(name), Caller::Staff).unwrap();
            ask.showing(approvals)
        }
    };
    let call = ask.call().unwrap();
    let call = call.with_key(UuidText::parse(&text).unwrap());
    let done = dispatch(world, &call, name, Body::new(request)).await;
    done.map(Body::into_value)
        .map_err(|halted| code_of(&halted))
}

/// Stops the call at each boundary in turn and repeats it: the database ends as after one run.
pub(crate) async fn everywhere(name: &'static str, given: &str, shape: &str, body: fn() -> Value) {
    let mut whole = None;
    for nth in 0..40_u32 {
        let world = World::staged(given).await;
        if nth == 0 {
            staff(&world, 1, name, body()).await.unwrap();
            world.module.tidy(&mut world.context()).await.unwrap();
            whole = Some(world.db.ask(shape));
            continue;
        }
        let mut watched = world.module.clone();
        watched.watched_by(Boundaries::watched(Arc::new(StopAt(AtomicU32::new(nth)))));
        let stopped = World::with(&world, watched);
        let mut first = tokio::task::JoinSet::new();
        first.spawn(async move { staff(&stopped, 1, name, body()).await });
        let done = first.join_next().await.unwrap();
        let repeat = staff(&world, 1, name, body()).await;
        assert!(repeat.is_ok(), "{name} after stop {nth}: {repeat:?}");
        world.module.tidy(&mut world.context()).await.unwrap();
        assert_eq!(Some(world.db.ask(shape)), whole, "{name}, stop {nth}");
        if done.is_ok() {
            assert!(nth > 1, "{name} has no boundary");
            return;
        }
    }
    panic!("{name} never ran through");
}

fn contact() -> Value {
    json!({"loanId": LOAN, "kindCode": "call", "outcomeCode": "reached", "reasonCode": "arrears"})
}

// Verifies: LND-085, LND-110.
#[tokio::test]
async fn the_number_is_given_only_in_the_window_and_is_not_kept() {
    let world = World::staged("a loan in arrears").await;
    let ask = async |key| staff(&world, key, "RecordContact", contact()).await;
    for (minute, given) in [
        (479, false),
        (480, true),
        (1199, true),
        (1200, false),
        (0, false),
    ] {
        world.outside.get().minute = minute;
        let answer = ask(u32::from(minute) + 1).await.unwrap();
        assert_eq!(answer.get("telephoneNumber").is_some(), given, "{minute}");
    }
    // A repeat at night gives no number, by day it does.
    let night = ask(481).await.unwrap();
    assert!(night.get("telephoneNumber").is_none());
    world.outside.get().minute = 600;
    assert_eq!(ask(481).await.unwrap()["telephoneNumber"], "+000 555 0101");
    let kept = "SELECT count(*) FROM lending.request WHERE answer LIKE '%555 0101%'";
    assert_eq!(world.db.ask(kept), "0");
    world.outside.get().related = Some(true);
    assert_eq!(ask(7000).await, Err("WLT-1966".to_owned()));
}

// Verifies: LND-082.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_in_work_of_staff_and_the_repeat_have_one_effect() {
    let loan = "SELECT (SELECT count(*) FROM lending.request)::text || ' ' \
        || (SELECT penalty_stopped::text || version FROM lending.loan) || ' ' \
        || (SELECT count(*) FROM lending.contact)";
    let stop = || json!({"loanId": LOAN, "reasonCode": "agreed"});
    everywhere("StopPenalty", "a loan in arrears", loan, stop).await;
    everywhere("RecordContact", "a loan in arrears", loan, contact).await;
    let allowance = "SELECT (SELECT count(*) FROM lending.request)::text || ' ' \
        || (SELECT state || released_by || second_by FROM lending.allowance)";
    let release = || {
        json!({"businessDate": "2026-12-01", "reasonCode": "checked",
            "change": {"currencyCode": "XAF", "minorUnits": "100"}})
    };
    everywhere("ReleaseAllowance", "a held allowance", allowance, release).await;
}

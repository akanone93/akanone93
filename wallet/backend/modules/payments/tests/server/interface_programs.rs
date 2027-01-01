// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The stage of the operations of programs: two programs with the key that has signed the
//! orders of the samples, and one payment on which the person decides.

use kit_contract::Wire;
use payments::{AllowProgramRequest, PaymentApi, op};
use serde_json::Value;

use crate::interface::case_uuid;
use crate::programs::{decide, pay};
use crate::world::World;

pub(crate) const PROGRAMS: [&str; 5] = [
    "ListPrograms",
    "ListProgramPayments",
    "AnswerProgramPayment",
    "EndProgram",
    "PayByProgram",
];

/// An order above the amount from which the person decides, signed with the key of the samples.
const ORDER: &str = r#"{"mandateId": "mnd_01m8qedc00e008000000000001", "merchantId": "mer_01m8qedc00e008000000000001", "amount": {"currencyCode": "ETB", "minorUnits": "200000"}, "orderId": "00000000-0000-4000-8000-0000000000e3", "until": "2026-12-01T09:05:00.000Z", "signature": "8ex8jbsRw6jeyK/XpZ/C6AL2EAVoff0JUKkwL3vHsQjsq6p20suxIjqLlb1hQDnIRvi5FRYK7bJkOLuAKgeTXQ=="}"#;

/// The request of the sample with this name.
fn sample(name: &str) -> Value {
    let cases: Vec<Value> = serde_json::from_str(payments::CASES).unwrap();
    let found = cases.into_iter().find(|case| case["name"] == name);
    found.unwrap()["request"].take()
}

async fn allow(world: &World, approval: u32, name: &str) {
    let admitted = world.approved_plus::<op::AllowProgram>(approval, "mandate");
    let request = AllowProgramRequest::accept(sample(name)).unwrap();
    let mut ctx = world.context();
    let allowed = world.module.allow_program(&mut ctx, &admitted, request);
    allowed.await.map_err(|e| format!("{e:?}")).unwrap();
}

/// `(the ID of a sample, the ID of this stage)` of the payment that waits for its answer.
pub(crate) async fn programs(world: &World, operation: &str) -> Vec<(String, String)> {
    allow(world, 801, "a program is allowed").await;
    if operation == "EndProgram" {
        allow(world, 802, "another program is allowed").await;
    }
    if operation != "AnswerProgramPayment" && operation != "ListProgramPayments" {
        return Vec::new();
    }
    let asked = ask(world).await;
    vec![(case_uuid("f1"), asked)]
}

/// The payment of 2,000.00 on which the person decides; its order is signed like those of the
/// samples.
pub(crate) async fn ask(world: &World) -> String {
    let order = serde_json::from_str(ORDER).unwrap();
    let mut asked = pay(world, order).await.unwrap();
    assert!(
        asked["state"].as_str().unwrap().ends_with("WAITING"),
        "{asked}"
    );
    asked["paymentId"].take().as_str().unwrap().to_owned()
}

/// The person has answered the question of the stage.
pub(crate) async fn answered(world: &World, payment: &str) {
    decide(world, payment, false).await.unwrap();
}

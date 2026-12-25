// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Credentials that only the gate holds, and targets that are used only after a test.

use connectors::{
    Alarm, ConnectorApi, ConnectorCredentialAction as Action, ConnectorCredentialState as State,
    ConnectorDetail as Detail, ConnectorTargetWay, PutTargetRequest, RotateCredentialRequest,
    TestTargetRequest, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Code, Module};

use crate::calls::{admitted, direct, key, payment, stored};
use crate::sim::{credential, reply};
use crate::world::{START, World};

const DAY: i64 = 86_400_000;

async fn ready() -> World {
    let world = World::new().await;
    world.open("net-a").await;
    world
}

async fn rotate(world: &World) -> Result<(), String> {
    let ask = Ask::new(
        <op::RotateCredential as kit_contract::Declared>::OPERATION,
        Caller::Staff,
    )
    .unwrap()
    .showing(&[Approval::FourEyes, Approval::Reason]);
    let staff: Admitted<op::RotateCredential> = Admitted::check(&ask.call().unwrap()).unwrap();
    let request = RotateCredentialRequest {
        connector_id: Code::parse("net-a").unwrap(),
        name: Code::parse("client").unwrap(),
        action: Action::Rotate,
        reason_code: Code::parse("expiry").unwrap(),
        change_id: "chg_01m8qedc00e008000000000001".parse().unwrap(),
    };
    let mut ctx = world.context();
    let done = world
        .module
        .rotate_credential(&mut ctx, &staff, request)
        .await;
    done.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: CNX-070, CNX-071, CNX-077.
#[tokio::test]
async fn a_change_is_made_only_by_the_gate() {
    let world = ready().await;
    *world.around.sim.gate_refuses.lock().unwrap() = Some(true);
    let unsigned = rotate(&world).await.unwrap_err();
    assert!(unsigned.contains("1608"), "{unsigned}");
    *world.around.sim.gate_refuses.lock().unwrap() = Some(false);
    assert!(rotate(&world).await.unwrap_err().contains("1615"));
    assert_eq!(
        world.db.ask("SELECT count(*) FROM connector.credential"),
        "0"
    );
    *world.around.sim.gate_refuses.lock().unwrap() = None;
    rotate(&world).await.unwrap();
    let kept = world
        .db
        .ask("SELECT state || ' ' || fingerprint FROM connector.credential");
    assert_eq!(kept, "prepared cd:34");
    // A value in place of a fingerprint is refused by the database.
    let secret = world.by_hand(
        "INSERT INTO connector.credential (connector_id, name, format, fingerprint, state) \
         VALUES ('net-a', 'token', 'header', 'Bearer s3cr3t', 'current')",
    );
    assert!(secret.unwrap_err().contains("check"));
}

// Verifies: CNX-072.
#[tokio::test]
async fn each_step_before_the_end_is_told_once() {
    let world = ready().await;
    let mut held = credential("client", "ab:12", State::Current);
    held.expires_at = kit_ids::Instant::from_unix_millis(START + 30 * DAY).ok();
    *world.around.sim.credentials.lock().unwrap() = vec![held];
    let told = "SELECT coalesce(string_agg(step::text, ' ' ORDER BY step), '') \
                FROM connector.credential_told";
    let mut ctx = world.context();
    for (day, wanted) in [
        (0, "-1 30"),
        (0, "-1 30"),
        (17, "-1 14 30"),
        (29, "-1 1 14 30"),
    ] {
        world
            .clock
            .0
            .store(START + day * DAY, core::sync::atomic::Ordering::SeqCst);
        world
            .module
            .watch_credentials(&mut ctx, "net-a")
            .await
            .unwrap();
        assert_eq!(world.db.ask(told), wanted);
    }
}

// Verifies: CNX-073.
#[tokio::test]
async fn a_refused_credential_closes_at_once_and_is_tried_every_five_minutes() {
    let world = ready().await;
    let refused = reply(
        connectors::ConnectorAnswerClass::NotSent,
        Some(Detail::AuthenticationFailed),
    );
    *world.around.sim.answer.lock().unwrap() = Some(refused);
    let mut ctx = world.context();
    let caller = admitted::<op::CallDirect>(Module::Movement);
    let request = direct(&world, 1, "SendNotice", "{}");
    drop(world.module.call_direct(&mut ctx, &caller, request).await);
    assert_eq!(world.health("net-a"), "closed credential");
    let alarms = world.around.alarms.lock().unwrap().clone();
    assert!(alarms.iter().any(|a| a.1 == Alarm::CredentialRefused));
    world.advance(299_000);
    world.module.check(&mut ctx, "net-a").await.unwrap();
    assert_eq!(world.health("net-a"), "closed credential");
    world.advance(2_000);
    world.module.check(&mut ctx, "net-a").await.unwrap();
    assert_eq!(world.health("net-a"), "degraded -");
}

fn target(host: &str) -> PutTargetRequest {
    PutTargetRequest {
        target_ref: Code::parse("acme-files").unwrap(),
        connector_id: Code::parse("net-a").unwrap(),
        subject: None,
        way: ConnectorTargetWay::Sftp,
        host: kit_contract::PersonalText::new(host.to_owned()),
        port: 22,
        path: None,
        sign_in_name: None,
        host_key_sha256: Some(kit_contract::Hash::parse(&"a".repeat(64)).unwrap()),
        evidence: kit_contract::EntityRef::parse("apr_01m8qedc00e008000000000001").unwrap(),
    }
}

async fn put(world: &World, module: Module, host: &str) -> Result<(), String> {
    let mut ctx = world.context();
    let caller = admitted::<op::PutTarget>(module);
    let done = world
        .module
        .put_target(&mut ctx, &caller, target(host))
        .await;
    done.map(drop).map_err(|halt| format!("{halt:?}"))
}

async fn test(world: &World, module: Module) -> Result<(), String> {
    let mut ctx = world.context();
    let caller = admitted::<op::TestTarget>(module);
    let request = TestTargetRequest {
        target_ref: Code::parse("acme-files").unwrap(),
    };
    let done = world.module.test_target(&mut ctx, &caller, request).await;
    done.map(drop).map_err(|halt| format!("{halt:?}"))
}

// Verifies: CNX-074, CNX-076.
#[tokio::test]
async fn a_target_is_used_only_after_its_test_and_only_by_its_owner() {
    let world = ready().await;
    *world.around.sim.gate_refuses.lock().unwrap() = Some(false);
    let refused = put(&world, Module::Merchants, "files.example.org").await;
    assert!(refused.unwrap_err().contains("1617"));
    *world.around.sim.gate_refuses.lock().unwrap() = None;
    put(&world, Module::Merchants, "files.example.org")
        .await
        .unwrap();
    let stolen = put(&world, Module::Movement, "other.example.org").await;
    assert!(stolen.unwrap_err().contains("1613"));
    assert!(
        test(&world, Module::Movement)
            .await
            .unwrap_err()
            .contains("1619")
    );
    let number = key(1);
    let payment = payment(1, &number);
    let mut delivery = stored(&world, &payment, "{}");
    delivery.operation = Code::parse("DeliverFile").unwrap();
    delivery.target_ref = Some(Code::parse("acme-files").unwrap());
    delivery.purpose = Some(Code::parse("enquiry").unwrap());
    delivery.movement_id = None;
    let early = crate::calls::store(&world, Module::Movement, delivery).await;
    assert!(format!("{early:?}").contains("1619"), "{early:?}");
    test(&world, Module::Merchants).await.unwrap();
    let state = "SELECT state FROM connector.target";
    assert_eq!(world.db.ask(state), "active");
    put(&world, Module::Merchants, "new.example.org")
        .await
        .unwrap();
    assert_eq!(world.db.ask(state), "pending");
    let forced =
        world.by_hand("UPDATE connector.target SET host = 'evil.example.org', state = 'active'");
    assert!(forced.unwrap_err().contains("pending"));
}

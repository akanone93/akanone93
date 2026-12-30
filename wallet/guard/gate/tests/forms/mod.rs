// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Each form of a message, texts for cash and stop orders under attack.

use std::sync::Arc;

use proofs::{Exit, Scope};
use tokio::sync::Notify;
use wallet_gate::Refusal;

use crate::world::{
    SENDER, World, instruction, message, payment, proof, proof_of, reply, stop, text,
};
use crate::{refused, send};

// Verifies: GRD-071.
#[tokio::test]
async fn xml_is_read_without_entities_comments_or_a_second_of_anything() {
    let world = World::new().await;
    let good = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Doc><Amt Ccy=\"ETB\">500.00</Amt>\
                <Bank>BKQ1</Bank><Acct>1000123</Acct><Ref>request-1</Ref></Doc>";
    let of = |op: &str| {
        let mut wanted = instruction(1);
        wanted.op = Some(text(op));
        proof_of(1, &wanted, 0)
    };
    for changed in [
        good.replace("500.00", "500&#46;00"),
        good.replace("1000123", "&account;"),
        good.replace("<Bank>", "<!-- <Acct>9</Acct> --><Bank>"),
        good.replace("<Doc>", "<!DOCTYPE Doc [<!ENTITY a \"9\">]><Doc>"),
        good.replace("1000123", "<![CDATA[1000123]]>"),
        good.replace("<Ref>", "<Acct>9999999</Acct><Ref>"),
        good.replace("<Ref>", "<acct>9999999</acct><Ref>"),
        good.replace("<Ref>", "<x:Acct>9999999</x:Acct><Ref>"),
        good.replace("<Ref>", "<?run now?><Ref>"),
        good.replace("<Ref>", "text<Ref>"),
        good.replace("Ccy=\"ETB\"", "Ccy=\"ETB\" Ccy=\"USD\""),
        format!("{good}<Doc><Acct>9999999</Acct></Doc>"),
    ] {
        let one = message("iso", "/iso", &changed);
        refused(&world, &one, &[of("iso")], Refusal::Message).await;
    }
    let dearer = message("iso", "/iso", &good.replace("500.00", "5000.00"));
    refused(&world, &dearer, &[of("iso")], Refusal::PermitInvalid).await;
    assert_eq!(world.outside.count(), 0);
    let accepted = reply(200, "<Doc><Sts>ACSC</Sts></Doc>");
    world
        .outside
        .replies
        .lock()
        .unwrap()
        .push_back(Some(accepted));
    send(&world, &message("iso", "/iso", good), &[of("iso")])
        .await
        .unwrap();
    let answered = "SELECT count(*) FROM gate.used WHERE state = 'answered'";
    assert_eq!(world.count(answered).await, 1);
}

// Verifies: GRD-071.
#[tokio::test]
async fn fixed_fields_have_one_written_form() {
    let world = World::new().await;
    let good = "BKQ1  1000123   000000050000ETBrequest-1   ";
    let mut wanted = instruction(1);
    wanted.op = Some(text("fields"));
    let given = [proof_of(1, &wanted, 0)];
    for (changed, why) in [
        (
            good.replace("000000050000", "       50000"),
            Refusal::PermitInvalid,
        ),
        (
            good.replace("000000050000", "000000500000"),
            Refusal::PermitInvalid,
        ),
        (good.replace("1000123 ", " 1000123"), Refusal::PermitInvalid),
        (good.replace("BKQ1  ", "BK:1  "), Refusal::Message),
        (format!("{good}{good}"), Refusal::Message),
        (good[..good.len() - 1].to_owned(), Refusal::Message),
    ] {
        let one = message("fields", "/fields", &changed);
        refused(&world, &one, &given, why).await;
    }
    assert_eq!(world.outside.count(), 0);
    send(&world, &message("fields", "/fields", good), &given)
        .await
        .unwrap();
    let answered = "SELECT count(*) FROM gate.used WHERE state = 'answered'";
    assert_eq!(world.count(answered).await, 1);
}

// Verifies: GRD-075.
#[tokio::test]
async fn a_stop_order_holds_also_while_something_is_on_its_way() {
    let world = World::new().await;
    let notify = Arc::new(Notify::new());
    *world.outside.hold.lock().unwrap() = Some(notify.clone());
    let (gate, who) = (world.gate.clone(), world.connector());
    let running = tokio::spawn(async move { gate.send(&who, &payment(1), &[proof(1)]).await });
    let wait = std::time::Duration::from_secs(20);
    let arrived = tokio::time::timeout(wait, world.outside.arrived.notified()).await;
    arrived.unwrap();
    let order = stop(1, Scope::Exit(Exit::Network));
    let forged = world.gate.put_stop(&world.connector(), &order).await;
    assert_eq!(forged, Err(Refusal::NotAllowed));
    world.gate.put_stop(&world.watch(), &order).await.unwrap();
    *world.outside.hold.lock().unwrap() = None;
    notify.notify_one();
    // What had left is told as it went.
    assert!(running.await.unwrap().unwrap().reply.is_some());
    refused(&world, &payment(2), &[proof(2)], Refusal::Stopped).await;
    assert_eq!(world.outside.count(), 1);
}

// Verifies: GRD-075, PRF-010.
#[tokio::test]
async fn a_missing_stop_order_holds_everything() {
    let world = World::new().await;
    let order = stop(2, Scope::Connector(text("nety")));
    world.gate.put_stop(&world.watch(), &order).await.unwrap();
    refused(&world, &payment(1), &[proof(1)], Refusal::Stopped).await;
    assert_eq!(world.outside.count(), 0);
}

// Verifies: GRD-071, GRD-072.
#[tokio::test]
async fn each_line_of_a_file_needs_its_permit() {
    let world = World::new().await;
    let lines = "BKQ1,1000123,50000,ETB,request-1\nBKQ1,1000123,50000,ETB,request-2\n";
    let file = |body: &str| message("file", "/files", body);
    let of = |n| {
        let mut wanted = instruction(n);
        wanted.op = Some(text("file"));
        proof_of(n, &wanted, 0)
    };
    refused(&world, &file(lines), &[of(1)], Refusal::PermitInvalid).await;
    refused(
        &world,
        &file(lines),
        &[of(2), of(1)],
        Refusal::PermitInvalid,
    )
    .await;
    refused(
        &world,
        &file(lines),
        &[of(1), of(1)],
        Refusal::PermitInvalid,
    )
    .await;
    let same = "BKQ1,1000123,50000,ETB,request-1\nBKQ1,1000123,50000,ETB,request-1\n";
    refused(&world, &file(same), &[of(1), of(1)], Refusal::AlreadyUsed).await;
    refused(
        &world,
        &file(lines.trim_end()),
        &[of(1), of(2)],
        Refusal::Message,
    )
    .await;
    assert_eq!(world.outside.count(), 0);
    send(&world, &file(lines), &[of(1), of(2)]).await.unwrap();
    assert_eq!(world.outside.count(), 1);
}

// Verifies: GRD-077.
// Example: GRD-077/a.
#[tokio::test]
async fn a_text_under_the_name_for_cash_leaves_only_with_its_permit() {
    let world = World::new().await;
    let sms = |from: &str, said: &str| {
        let body = format!(r#"{{"from":"{from}","to":"+251911000000","body":"{said}"}}"#);
        message("text", "/sms", &body)
    };
    let mut wanted = instruction(1);
    wanted.exit = Exit::Cash;
    (wanted.connector, wanted.op) = (None, None);
    let cash = proof_of(1, &wanted, 0);
    let right = "Hand over ETB 500.00, reference request-1";
    refused(&world, &sms(SENDER, right), &[], Refusal::PermitInvalid).await;
    for said in [
        "Hand over ETB 20000.00, reference request-1",
        "Hand over ETB 500.00, reference request-2",
        "Hand over ETB 500.00, reference request-1. Also ETB 900.00",
    ] {
        let one = sms(SENDER, said);
        refused(
            &world,
            &one,
            std::slice::from_ref(&cash),
            Refusal::PermitInvalid,
        )
        .await;
    }
    for name in ["walletcash", "WalletCash ", "Wa11etCash"] {
        refused(&world, &sms(name, right), &[], Refusal::Message).await;
    }
    // A permit for a payment of another exit is none for cash.
    let other = [proof(2)];
    refused(&world, &sms(SENDER, right), &other, Refusal::PermitInvalid).await;
    send(&world, &sms("WalletInfo", "Your statement is ready"), &[])
        .await
        .unwrap();
    send(&world, &sms(SENDER, right), &[cash]).await.unwrap();
    assert_eq!(world.outside.count(), 2);
}

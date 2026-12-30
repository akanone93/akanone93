// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the simulator promises to a test.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "a test may stop at a broken answer"
)]

use serde_json::{Value, json};
use wallet_sim::{ControlFault, DEFAULT, Match, Reply, Scenario, Simulator, TYPES};

const START: u64 = 1_796_000_000_000;

fn request(kind: &str, op: &str, key: &str, to: &str) -> Vec<u8> {
    json!({"type": kind, "op": op, "env": "test", "ref": key, "to": to,
        "amt": "5000", "ccy": "XAF"})
    .to_string()
    .into_bytes()
}

fn pay(sim: &mut Simulator, instance: &str, key: &str, to: &str) -> Reply {
    let bytes = request("payment_network", "SendPayment", key, to);
    sim.receive(instance, "gate", &bytes).unwrap()
}

fn said(reply: &Reply) -> Value {
    match reply {
        Reply::Answer { body, .. } => serde_json::from_slice(body).unwrap(),
        other => panic!("no answer: {other:?}"),
    }
}

// Verifies: CNX-090.
#[test]
fn every_type_answers_each_operation_and_refuses_an_unknown_one() {
    let mut sim = Simulator::new(START);
    assert!(TYPES.len() >= 26);
    for table in TYPES {
        for (n, op) in table.operations.iter().enumerate() {
            let key = format!("{}-{n}", table.name);
            let bytes = request(table.name, op, &key, "1000");
            let status = said(&sim.receive(DEFAULT, "gate", &bytes).unwrap());
            if *op != "GetOutcome" {
                assert_eq!(status["status"], "OK", "{} {op}", table.name);
            }
        }
        let bytes = request(table.name, "Unheard", "k", "1000");
        let status = said(&sim.receive(DEFAULT, "gate", &bytes).unwrap());
        assert_eq!(status["status"], "NO");
    }
}

// Verifies: CNX-090.
#[test]
fn the_same_seed_clock_and_requests_give_the_same_answers_and_pay_once() {
    let run = || {
        let mut sim = Simulator::new(START);
        sim.create("own", 7, START).unwrap();
        let first = pay(&mut sim, "own", "k1", "1000");
        let second = pay(&mut sim, "own", "k1", "1000");
        (said(&first), said(&second), sim.executed("own"))
    };
    let (first, second, executed) = run();
    assert_eq!(first["id"], second["id"]);
    assert_eq!(executed, 1);
    assert_eq!(run(), (first, second, executed));
}

// Verifies: CNX-090.
#[test]
fn a_scenario_acts_only_on_what_it_matches_and_comes_before_a_special_value() {
    let mut sim = Simulator::new(START);
    let none = sim.install(DEFAULT, Match::default(), Scenario::Silent, 1);
    assert_eq!(none, Err(ControlFault::NoMatch));
    let only = Match {
        account: Some("10009903".to_owned()),
        ..Match::default()
    };
    sim.install(DEFAULT, only, Scenario::Silent, 1).unwrap();
    assert_eq!(said(&pay(&mut sim, DEFAULT, "a", "2000"))["status"], "OK");
    assert_eq!(pay(&mut sim, DEFAULT, "b", "10009903"), Reply::Nothing);
    // Used up: the special value of the number acts again, and it executes.
    assert_eq!(pay(&mut sim, DEFAULT, "c", "10009903"), Reply::Broken);
    assert_eq!(sim.executed(DEFAULT), 2);
}

// Verifies: CNX-092, CNX-093.
#[test]
fn what_is_refused_is_recorded_first_and_live_is_refused() {
    let mut sim = Simulator::new(START);
    let live = json!({"type": "payment_network", "op": "SendPayment", "env": "live",
        "ref": "k", "amt": "1"});
    let reply = sim.receive(DEFAULT, "gate", live.to_string().as_bytes());
    assert_eq!(said(&reply.unwrap())["status"], "WRONG_CONNECTOR");
    sim.receive(DEFAULT, "stranger", &vec![b'x'; 2 << 20])
        .unwrap();
    sim.receive(DEFAULT, "stranger", b"\xff").unwrap();
    let seen = sim.requests(DEFAULT).unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(
        (seen[1].sender.as_str(), seen[1].size),
        ("stranger", 2 << 20)
    );
    assert_eq!(sim.executed(DEFAULT), 0);
}

// Verifies: VER-031.
#[test]
fn the_clock_of_an_own_instance_brings_what_is_due_in_order() {
    let mut sim = Simulator::new(START);
    assert_eq!(sim.advance(DEFAULT, 1), Err(ControlFault::Shared));
    sim.create("own", 1, START).unwrap();
    assert_eq!(
        said(&pay(&mut sim, "own", "k", "10009904"))["status"],
        "ACCEPTED"
    );
    let ask = request("payment_network", "GetOutcome", "k", "");
    let before = sim.receive("own", "gate", &ask).unwrap();
    assert_eq!(said(&before)["status"], "ACCEPTED");
    assert_eq!(sim.advance("own", 4_999).unwrap(), []);
    let due = sim.advance("own", 1).unwrap();
    assert_eq!(due.len(), 1);
    let after = sim.receive("own", "gate", &ask).unwrap();
    assert_eq!(said(&after)["status"], "OK");
}

// Verifies: CNX-093.
#[test]
fn a_dishonest_system_says_what_it_has_not_done() {
    let mut sim = Simulator::new(START);
    let to = |account: &str| Match {
        account: Some(account.to_owned()),
        ..Match::default()
    };
    sim.install(DEFAULT, to("1"), Scenario::SaysRefused, 1)
        .unwrap();
    sim.install(DEFAULT, to("2"), Scenario::SaysDone, 1)
        .unwrap();
    assert_eq!(said(&pay(&mut sim, DEFAULT, "a", "1"))["status"], "NO");
    assert_eq!(sim.executed(DEFAULT), 1);
    assert_eq!(said(&pay(&mut sim, DEFAULT, "b", "2"))["status"], "OK");
    assert_eq!(sim.executed(DEFAULT), 1);
}

// Verifies: CNX-113 (C).
#[test]
fn a_number_is_reported_from_its_entry_until_its_withdrawal() {
    let mut sim = Simulator::new(START);
    let mut ask = |op: &str, number: &str| {
        let request = serde_json::json!({"type": "registry", "op": op, "ref": "k1",
            "institution": "BANKXX", "number": number, "reason": "used_for_fraud"});
        let bytes = request.to_string().into_bytes();
        let answer = said(&sim.receive(DEFAULT, "gate", &bytes).unwrap());
        assert_eq!(answer["status"], "OK");
        answer["state"].as_str().unwrap_or_default().to_owned()
    };
    assert_eq!(ask("LookUpReported", "1000204"), "none");
    ask("EnterReported", "1000204");
    ask("EnterReported", "1000204");
    assert_eq!(ask("LookUpReported", "1000204"), "confirmed");
    assert_eq!(ask("LookUpReported", "1000205"), "none");
    ask("WithdrawReported", "1000204");
    assert_eq!(ask("LookUpReported", "1000204"), "none");
    assert_eq!(ask("LookUpReported", "10009928"), "confirmed");
    assert_eq!(ask("LookUpReported", "10009929"), "suspected");
}

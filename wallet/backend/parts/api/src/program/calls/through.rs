// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sealed call through the second address, over real connections, to a program that only
//! writes down what reaches it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test fails loudly"
)]

use std::net::{IpAddr, Ipv4Addr};

use api::sealed::AnswerKey;
use aws_lc_rs::hmac;
use gateway_sim::{Acting, Bank, Make, NOW, SimulatedPlatform, at};
use kit_contract::{Assurance, Module};
use kit_edge::routes::{Routes, operations};
use kit_edge::setup::floods;
use kit_request::{EdgePart, Part};

use super::*;

struct Stage {
    bank: Bank,
    door: Door<SimulatedPlatform, gateway_sim::MemoryShared>,
    acting: Acting,
}

impl Stage {
    /// A cell in which the part `service/savings` answers so, or is not there at all.
    async fn new(answer: Option<(u16, &'static str)>) -> Self {
        let (bank, platform) = (Bank::new(), SimulatedPlatform::new());
        let home = bank.setup("api").home;
        let part = Part::home(Module::Savings).unwrap();
        let acting = Acting::start(home, part, answer).await;
        let operations = operations(EdgePart::Api);
        let api = bank.api(&platform, &operations, bank.config(&platform));
        let text = format!("{} {}", part.name(), acting.address);
        let source = acting.source.clone();
        let network = hmac::Key::new(hmac::HMAC_SHA256, &[7; 32]);
        let calls = Calls {
            api,
            onward: Onward {
                home,
                source,
                network,
                routes: Routes::read(EdgePart::Api, "x", &text).unwrap(),
            },
            floods: floods().unwrap(),
            most: 262_144,
        };
        let phone = proofs::PersonKey::new(&bank.phone.public()).unwrap();
        let (print, level) = (phone.thumbprint(), Assurance::Al3);
        bank.shared.keep_level(&print, level, NOW).await;
        let door = Door {
            calls: Arc::new(calls),
            entrance: Entrance::Second,
        };
        Self { bank, door, acting }
    }

    fn sealed(&self, make: &Make) -> (Vec<u8>, AnswerKey) {
        let document = self.bank.document(&self.door.calls.api, &[], NOW);
        self.bank.call(&document, make)
    }

    async fn bring(&self, body: Vec<u8>) -> Reply {
        let arrived = Arrived {
            from: IpAddr::V4(Ipv4Addr::new(203, 0, 113, 9)),
            at: at(NOW),
            method: Method::POST,
            path: "/".to_owned(),
            query: None,
            headers: hyper::HeaderMap::new(),
            body: body.into(),
        };
        self.door.answer(arrived).await
    }
}

const READS: &str = "savings.ListGoals";

// Verifies: PLT-070, PLT-074, PLT-084.
#[tokio::test]
async fn a_call_reaches_the_part_that_acts_and_only_its_phone_reads_the_answer() {
    let stage = Stage::new(Some((200, r#"{"accounts":[]}"#))).await;
    let mut make = stage.bank.make(READS, 1);
    make.key = "00000000-0000-7000-8000-000000000001".to_owned();
    let (body, key) = stage.sealed(&make);
    let answer = stage.bring(body.clone()).await;
    assert_eq!(answer.status, 200);
    let (status, content) = key.open(&answer.body).unwrap();
    assert_eq!(
        (status, content.as_slice()),
        (0, &br#"{"accounts":[]}"#[..])
    );
    let seen = stage.acting.take();
    let [one] = seen.as_slice() else {
        panic!("{} calls", seen.len());
    };
    assert_eq!(one.path, "/wallet.v1.SavingsService/ListGoals");
    assert_eq!(one.body, b"{}");
    assert_eq!(one.header("wallet-key"), Some(make.key.as_str()));
    let pass: serde_json::Value = serde_json::from_str(one.header("wallet-pass").unwrap()).unwrap();
    assert_eq!(pass["op"], READS);
    assert_eq!(one.header("wallet-network").unwrap().len(), 64);
    assert_eq!(one.header("wallet-approval"), None);
    assert_eq!(one.header("wallet-module"), None);
    // The same bytes again are refused, and the part hears nothing of them.
    let again = stage.bring(body).await;
    assert_eq!(again.status, 200);
    assert!(key.open(&again.body).is_none());
    assert!(stage.acting.take().is_empty());
}

#[tokio::test]
async fn a_refusal_of_the_part_and_its_silence_are_never_an_answer() {
    for (answer, code, calls) in [
        (
            Some((403, r#"{"code":"permission_denied"}"#)),
            "NOT_ALLOWED",
            1,
        ),
        (Some((500, "")), "DEADLINE_EXCEEDED", 1),
        (None, "DEPENDENCY_UNAVAILABLE", 0),
    ] {
        let stage = Stage::new(answer).await;
        let (body, key) = stage.sealed(&stage.bank.make(READS, 1));
        let told = stage.bring(body).await;
        let (status, content) = key.open(&told.body).unwrap();
        assert_ne!(status, 0, "{code}");
        let content = String::from_utf8(content).unwrap();
        assert!(content.contains(code), "{content}");
        assert_eq!(stage.acting.take().len(), calls, "{code}");
    }
}

#[tokio::test]
async fn what_is_no_sealed_call_gets_a_refusal_that_says_nothing() {
    let stage = Stage::new(Some((200, "{}"))).await;
    for body in [Vec::new(), b"{}".to_vec(), vec![1; 400]] {
        let answer = stage.bring(body).await;
        assert_eq!(answer.status, 200);
        assert_ne!(answer.body, b"");
    }
    assert!(stage.acting.take().is_empty());
    let door = &stage.door;
    assert_eq!(door.most(&Method::POST, "/any"), Some(262_144));
    assert_eq!(door.most(&Method::GET, "/any"), None);
}

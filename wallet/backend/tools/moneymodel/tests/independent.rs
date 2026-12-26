// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The model shares no code with what it judges, and its search refuses what has no order.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use moneymodel::{Answer, Model, Op, Record, Setup, find_order};

// Verifies: VER-040.
#[test]
#[expect(clippy::disallowed_types, reason = "the test asks cargo")]
fn the_model_depends_on_no_crate_of_the_four_modules() {
    let output = std::process::Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--offline"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(output.status.success());
    let all: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let nodes = all["resolve"]["nodes"].as_array().unwrap();
    let id_of = |name: &str| {
        let packages = all["packages"].as_array().unwrap();
        let found = packages.iter().find(|p| p["name"] == name).unwrap();
        found["id"].as_str().unwrap().to_owned()
    };
    let mut open = vec![id_of("moneymodel")];
    let mut reached = std::collections::BTreeSet::new();
    while let Some(id) = open.pop() {
        if reached.insert(id.clone()) {
            let node = nodes.iter().find(|n| n["id"] == id.as_str()).unwrap();
            for dep in node["dependencies"].as_array().unwrap() {
                open.push(dep.as_str().unwrap().to_owned());
            }
        }
    }
    for name in [
        "ledger",
        "movement",
        "pricing-limits",
        "wallets",
        "kit-money",
    ] {
        assert!(!reached.contains(&id_of(name)), "{name}");
    }
}

fn start() -> Model {
    let mut model = Model::new(Setup {
        owners: vec![0, 1, 2],
        persons: 3,
        start_ms: 0,
        offset_ms: 0,
        quote_ms: 120_000,
        window_ms: 600_000,
        fee: 0,
        daily: 1_000_000,
    });
    model
        .take(
            &Op::Fund {
                wallet: 0,
                units: 100,
            },
            &Answer::Done,
        )
        .unwrap();
    model
}

fn quoted(id: u32, to: usize, answer: Answer, at: (u64, u64)) -> Record {
    let op = Op::Quote {
        id,
        from: 0,
        to,
        units: 100,
        second: false,
    };
    Record {
        op,
        answer,
        began: at.0,
        ended: at.1,
    }
}

fn submitted(key: u32, state: &'static str, reason: Option<&str>, at: (u64, u64)) -> Record {
    let op = Op::Submit {
        quote: key,
        key,
        confirm: false,
        wrong: false,
    };
    let answer = Answer::Moved {
        movement: key,
        state,
        reason: reason.map(str::to_owned),
    };
    Record {
        op,
        answer,
        began: at.0,
        ended: at.1,
    }
}

// Verifies: VER-043.
#[test]
fn a_run_without_an_order_fails() {
    let price = || Answer::Quoted {
        fee: 0,
        tax: 0,
        total: 100,
        duplicate: false,
    };
    let mut records = vec![
        quoted(1, 1, price(), (0, 1)),
        quoted(2, 2, price(), (2, 3)),
        submitted(1, "completed", None, (4, 7)),
        submitted(2, "completed", None, (5, 6)),
    ];
    // The same money cannot leave twice, in either order.
    assert!(!find_order(&start(), &records, 1000).unwrap_err().limit);
    // One of the two loses: the one that began later may have come first.
    records[2] = submitted(1, "refused", Some("WLT-1003"), (4, 7));
    assert_eq!(
        find_order(&start(), &records, 1000).unwrap().balances,
        [0, 0, 100]
    );
    // Not if they did not overlap.
    records[2] = submitted(1, "refused", Some("WLT-1003"), (4, 5));
    records[3] = submitted(2, "completed", None, (6, 7));
    assert!(find_order(&start(), &records, 1000).is_err());
    assert!(find_order(&start(), &records, 1).unwrap_err().limit);
}

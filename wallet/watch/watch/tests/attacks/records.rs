// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Records as the parts really write them, and records that an intruder writes.

use proofs::{Object, Value};
use wallet_verify::{Entry, Fault, start};
use wallet_watch::Settings;

use crate::support::World;

/// Bytes that `kit-record` wrote, made and compared by a test of that crate.
const EXAMPLES: &str = include_str!("../../../../backend/kit/record/tests/examples.jsonl");

/// The chain of a test instance: 32 hexadecimal digits and the module.
pub(crate) fn chain(instance: &str) -> String {
    let number = instance.trim_start_matches('i').parse::<u32>().unwrap();
    format!("{:0>32}.ledger", format!("f{number}"))
}

pub(crate) fn body(
    part: &str,
    chain: &str,
    kind: &str,
    op: &str,
    peer: &str,
    build: &str,
) -> String {
    let mut body = Object::new();
    let trace = "0".repeat(32);
    for (name, value) in [
        ("part", part),
        ("instance", chain),
        ("kind", kind),
        ("op", op),
        ("peer", peer),
        ("build", build),
        ("trace", trace.as_str()),
        ("at", "1000"),
    ] {
        body.put(name, Value::Text(value.into())).unwrap();
    }
    body.write()
}

/// The body with one member set to another value.
fn with(body: &str, name: &str, value: Value) -> String {
    let mut object = Object::read(body.as_bytes(), 65_536).unwrap();
    object.take(name);
    object.put(name, value).unwrap();
    object.write()
}

// Verifies: SAF-001, PRF-012, SCR-120.
#[tokio::test]
async fn what_the_parts_write_is_taken_and_nothing_else() {
    let world = World::new(Settings::default()).await;
    let entries: Vec<Entry> = EXAMPLES
        .lines()
        .map(|line| Entry::read(line.as_bytes()).unwrap())
        .collect();
    assert!(entries.len() > 13, "one of each kind and more");
    let first = Object::read(entries[0].body.as_bytes(), 65_536);
    let Some(Value::Text(chain)) = first.unwrap().take("instance") else {
        panic!("no chain");
    };
    let sent = |e: Vec<Entry>, part: &'static str| {
        let (watch, chain) = (&world.watch, chain.clone());
        async move { watch.records(part, &chain, &e).await }
    };
    // Another part cannot send them as its own.
    assert_eq!(sent(entries.clone(), "guard").await, Err(Fault::Form));
    // A gap and a false hash.
    let gap = vec![entries[0].clone(), entries[2].clone()];
    assert_eq!(sent(gap, "engine").await, Err(Fault::Missing));
    let mut false_hash = entries[1].clone();
    false_hash.prev = start();
    assert_eq!(
        sent(vec![entries[0].clone(), false_hash], "engine").await,
        Err(Fault::Broken)
    );
    // Each forged form of the second record is refused.
    let text = |v: &str| Value::Text(v.to_owned());
    let forged = [
        ("more", text("x")),
        ("kind", text("gift")),
        ("op", text("Abebe Bikila")),
        ("peer", text("a\nb")),
        ("principal", text("Abebe")),
        ("subjects", Value::List(vec!["+251911223344".into()])),
        ("purpose", text("Abebe Bikila")),
        ("result", text("refused\r\n")),
        ("source", text("203.0.113.7")),
        ("instance", text(&self::chain("i9"))),
        ("cause", text(&"c".repeat(32))),
        ("number", text("3")),
    ];
    for (name, value) in forged {
        let one = Entry::after(
            (1, entries[0].hash().unwrap()),
            with(&entries[1].body, name, value),
        )
        .unwrap();
        let both = vec![entries[0].clone(), one];
        assert_eq!(sent(both, "engine").await, Err(Fault::Form), "{name}");
    }
    assert_eq!(
        world.text("SELECT count(*) FROM watch.record").await,
        "0",
        "nothing of a refused batch stays"
    );
    sent(entries.clone(), "engine").await.unwrap();
    // A chain begun again.
    assert_eq!(
        sent(entries[..1].to_vec(), "engine").await,
        Err(Fault::Twice)
    );
    assert_eq!(
        world.text("SELECT DISTINCT kind FROM watch.finding").await,
        "chain_broken"
    );
    let kinds = "SELECT count(DISTINCT kind) FROM watch.record";
    assert_eq!(world.text(kinds).await, "13");
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Orders that must not be obeyed, and what stays stopped after them.

#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    clippy::format_collect,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "a failed step stops the test; test keys are made with the generator of the library; small fixed values"
)]

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};
use kit_ids::CellId;
use proofs::{Common, Draft, Env, LiftProof, Restrict, Restriction, StopAction, UnprovenLift};
use wallet_receiver::{LiftSigned, lift_content};

use super::*;

const CELL: &str = "cel_01m8qedc00e008000000000001";
const OTHER: &str = "cel_01m8qedc00e008000000000002";

fn pair() -> EcdsaKeyPair {
    let random = SystemRandom::new();
    let document = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random).unwrap();
    EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, document.as_ref()).unwrap()
}

fn signed(pair: &EcdsaKeyPair, bytes: &[u8]) -> Vec<u8> {
    pair.sign(&SystemRandom::new(), bytes)
        .unwrap()
        .as_ref()
        .to_vec()
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn word<T: proofs::Word>(text: &str) -> T {
    T::read(text).unwrap()
}

fn home() -> Home {
    Home {
        cell: CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part: Part::Shared("pin"),
    }
}

struct World {
    orders: Orders,
    watch: EcdsaKeyPair,
    staff: [EcdsaKeyPair; 2],
}

fn world(name: &str) -> World {
    let folder = std::env::temp_dir().join(format!("orders-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (watch, staff) = (pair(), [pair(), pair()]);
    let public = hex_of(watch.public_key().as_ref());
    std::fs::write(folder.join("watch"), format!("watch-1 {public}\n")).unwrap();
    let lifters: String = staff
        .iter()
        .zip(["a", "b"])
        .map(|(key, id)| format!("{id} {}\n", hex_of(key.public_key().as_ref())))
        .collect();
    std::fs::write(folder.join("lifters"), lifters).unwrap();
    let orders = Orders::new(home(), &folder);
    orders.heard(0, now().unwrap(), true);
    World {
        orders,
        watch,
        staff,
    }
}

fn statement(key: &EcdsaKeyPair, cell: &str, n: u64, action: StopAction) -> String {
    because(key, cell, n, action, "test")
}

fn because(key: &EcdsaKeyPair, cell: &str, n: u64, action: StopAction, reason: &str) -> String {
    let made = now().unwrap();
    let identity = |part| {
        Home {
            cell: CellId::parse(cell).unwrap(),
            ..home()
        }
        .identity(part)
    };
    let common = Common {
        iss: word(&identity(Part::Shared("watch"))),
        aud: vec![word(&identity(home().part))],
        cell: word(cell),
        env: Env::Test,
        iat: made,
        exp: Instant::from_millis(made.as_millis() + 60_000).unwrap(),
        jti: word("stp_01m8qedc00e008000000000001"),
    };
    let body = Stop {
        n,
        action,
        reason: word(reason),
        until: None,
    };
    let draft = Draft::new(Algorithm::Es256, &word("watch-1"), &common, &body).unwrap();
    let signature = signed(key, draft.bytes());
    draft.sign(&signature).unwrap().as_str().to_owned()
}

fn stop(scope: &str) -> StopAction {
    StopAction::Restrict(Restrict {
        restriction: Restriction::Stop,
        scope: Scope::read(scope).unwrap(),
        level: None,
    })
}

fn order(statement: String) -> Served {
    Served {
        statement,
        lift: None,
    }
}

impl World {
    fn give(&self, served: &Served) -> Option<u64> {
        self.orders.obey(served, now().unwrap())
    }

    fn held(&self, scope: &str) -> Option<bool> {
        self.orders.stopped(&Scope::read(scope).unwrap())
    }

    /// The lift of order 1 as number `n`, signed by these two of the staff.
    fn lift(&self, n: u64, signers: [(&str, usize); 2]) -> Served {
        let scope = Scope::read("key:abc").unwrap();
        let content = lift_content(1, &scope, None, &word(CELL));
        let action = StopAction::Lift(UnprovenLift {
            scope,
            level: None,
            needs: LiftProof::TwoStaff,
        });
        let signers =
            signers.map(|(id, key)| (id.to_owned(), signed(&self.staff[key], content.as_bytes())));
        Served {
            statement: statement(&self.watch, CELL, n, action),
            lift: Some(LiftSigned { of: 1, signers }),
        }
    }
}

// Verifies: PRF-010, PRF-001.
#[test]
fn an_order_of_another_key_cell_or_content_is_not_obeyed() {
    let world = world("forged");
    let forged = order(statement(&pair(), CELL, 1, stop("key:abc")));
    let elsewhere = order(statement(&world.watch, OTHER, 1, stop("key:abc")));
    let mut changed = order(statement(&world.watch, CELL, 1, stop("key:abc")));
    let last = changed.statement.pop().unwrap();
    changed.statement.push(if last == 'A' { 'B' } else { 'A' });
    for served in [forged, elsewhere, changed] {
        assert_eq!(world.give(&served), None);
    }
    assert_eq!(world.held("key:abc"), Some(false));
}

// Verifies: PRF-010.
#[test]
fn a_gap_holds_everything_and_a_number_never_says_another_thing() {
    let world = world("gap");
    let second = order(statement(&world.watch, CELL, 2, stop("key:def")));
    assert_eq!(world.give(&second), Some(2));
    assert_eq!(world.held("key:other"), Some(true));
    assert_eq!(world.orders.stopped_keys(), None);
    let first = order(statement(&world.watch, CELL, 1, stop("key:abc")));
    assert_eq!(world.give(&first), Some(1));
    assert_eq!(world.held("key:other"), Some(false));
    assert_eq!(world.orders.stopped_keys().unwrap(), ["abc", "def"]);
    // An older number with other content.
    let other = order(statement(&world.watch, CELL, 1, stop("key:xyz")));
    assert_eq!(world.give(&other), None);
    assert_eq!(world.held("key:other"), Some(true));
}

// Verifies: SAF-033.
#[test]
fn a_lift_needs_two_good_signatures_of_two_persons() {
    for (name, signers) in [
        ("same", [("a", 0), ("a", 0)]),
        ("one", [("a", 0), ("b", 0)]),
        ("stranger", [("a", 0), ("c", 1)]),
    ] {
        let world = world(name);
        let first = order(statement(&world.watch, CELL, 1, stop("key:abc")));
        world.give(&first);
        assert_eq!(world.give(&world.lift(2, signers)), None, "{name}");
        assert_eq!(world.held("key:abc"), Some(true), "{name}");
    }
    let world = world("two");
    world.give(&order(statement(&world.watch, CELL, 1, stop("key:abc"))));
    assert_eq!(world.give(&world.lift(2, [("a", 0), ("b", 1)])), Some(2));
    assert_eq!(world.held("key:abc"), Some(false));
}

// Verifies: PRF-010.
#[test]
fn before_the_first_answer_of_the_watch_nothing_is_known() {
    let orders = Orders::new(home(), &std::env::temp_dir().join("no-such-folder"));
    assert_eq!(orders.stopped(&Scope::read("key:abc").unwrap()), None);
    assert_eq!(orders.stopped_keys(), None);
    assert!(!orders.watched());
}

const PARTY: &str = "pty_01m8qedc00e008000000000001";

/// Gives the person a stop with each of these reasons, in this order, and says for each
/// operation whether it is refused.
fn under(name: &str, reasons: &[&str]) -> Vec<(&'static Operation, Option<Class>)> {
    let world = world(name);
    let scope = format!("party:{PARTY}");
    for (n, reason) in (1..).zip(reasons) {
        let statement = because(&world.watch, CELL, n, stop(&scope), reason);
        assert_eq!(world.give(&order(statement)), Some(n));
    }
    // Any module shows the rule.
    let all = configuration::OPERATIONS.iter();
    all.map(|one| (one, world.orders.refusal(home(), one, Some(PARTY))))
        .collect()
}

// Verifies: TRS-012.
#[test]
fn under_an_own_stop_a_person_reads_but_does_not_change() {
    for (one, held) in under("own", &["own_stop"]) {
        let reads = one.effect == Effect::Reads;
        assert_eq!(held.is_none(), reads, "{}", one.full_name);
    }
}

// Verifies: IDN-124.
// Example: IDN-124/a.
#[test]
fn under_any_other_stop_of_a_person_reading_is_refused_too() {
    for (name, reasons) in [
        ("fraud", &["fraud"][..]),
        ("unknown", &["own_stop2"]),
        ("own-then-other", &["own_stop", "fraud"]),
        ("other-then-own", &["fraud", "own_stop"]),
    ] {
        for (one, held) in under(name, reasons) {
            assert_eq!(
                held,
                Some(Class::PermissionDenied),
                "{name} {}",
                one.full_name
            );
        }
    }
}

// Verifies: CFG-012, OPS-036.
#[test]
fn on_old_settings_nothing_changes_but_the_start_of_what_stops() {
    let world = world("old-settings");
    assert_eq!(
        world.give(&order(statement(&world.watch, CELL, 1, stop("key:abc")))),
        Some(1)
    );
    world.orders.while_current(Arc::new(|| false));
    let refused = |one: &Operation| world.orders.refusal(home(), one, None);
    for one in configuration::OPERATIONS {
        let reads = one.effect == Effect::Reads;
        assert_eq!(refused(one).is_none(), reads, "{}", one.full_name);
    }
    let changing = configuration::OPERATIONS.iter();
    let changing = changing
        .copied()
        .find(|one| one.effect == Effect::Acts)
        .unwrap();
    for (name, open) in [
        ("ops.OpenCustomer", true),
        ("ops.PrepareAction", true),
        ("ops.ApproveAction", false),
        ("ops.DecideItem", false),
        ("ops.ApproveAdjustment", false),
        ("ops.ApproveBulk", false),
    ] {
        assert!(Module::Operations.purposes().contains(&name), "{name}");
        let one = Operation {
            full_name: name,
            ..changing
        };
        assert_eq!(refused(&one).is_none(), open, "{name}");
    }
}

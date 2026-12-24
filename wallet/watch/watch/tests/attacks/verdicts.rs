// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a verdict rests on: every way to confirm, rows for each cause, reversals and exits.

use proofs::{
    Amount, Channel, Connector, Hash, Instant, Instruction, MovementType, Object, Ordered,
    OutcomeSeen, Permit, PinChannel, ProofClass, Seen, SeenResult, StaffContent, StaffKind, Value,
};
use wallet_verify::Fault;
use wallet_watch::{Sessions, Settings};

use crate::support::{self, TestKey, World, seal, stamp, uuid, w};
use crate::{
    How, PAYEE, PAYER, Phone, available, confirmation, confirmation_on, hex, journal, proof,
    verdict, world,
};

async fn verdicts(world: &World, all: &[u32]) -> Vec<String> {
    let mut out = Vec::new();
    for n in all {
        out.push(verdict(world, *n).await);
    }
    out
}

fn paid(n: u32, sealed: &str) -> Vec<String> {
    let mut statements = journal(n, "p2p_transfer", 1, 2, 700);
    statements.push(proof(n, sealed));
    statements
}

// Verifies: SAF-010, PRF-004, PRF-015, PRF-020.
// Example: PRF-020/a.
#[tokio::test]
async fn a_pin_counts_only_with_the_word_of_the_pin_service_and_an_approved_release() {
    let (world, phone) = world(Settings::default()).await;
    let key = Phone::new();
    world
        .owner
        .execute(
            "INSERT INTO watch.person_key VALUES ($1, $2, 'phone')",
            &[&PAYER, &key.public()],
        )
        .await
        .unwrap();
    let app = |kid, release| How {
        pin: Some((kid, PinChannel::App)),
        signed: true,
        release,
    };
    let content = |quote| confirmation(700, quote).0;
    let good = key.evidence(&content(1), &app("pin", "rel-1"));
    let forged = key.evidence(&content(2), &app("other", "rel-1"));
    let foreign = key.evidence(&content(3), &app("pin", "rel-2"));
    // A PIN beside the approval key is no signature of the phone key.
    let wrong_key = phone.evidence(&content(4), &app("pin", "rel-1"));
    let unsigned = How {
        pin: None,
        signed: false,
        release: "rel-1",
    };
    let nothing = phone.evidence(&content(5), &unsigned);
    // Where the operator delivers no session list, the PIN service and the gateway prove it.
    let ussd = How {
        pin: Some(("pin", PinChannel::Ussd)),
        signed: false,
        release: "rel-1",
    };
    let (typed, _) = confirmation_on(
        700,
        6,
        Channel::Ussd,
        crate::PHONE,
        MovementType::P2pTransfer,
    );
    let typed = key.evidence(&typed, &ussd);
    for (n, sealed) in (1..).zip([good, forged, foreign, wrong_key, nothing, typed]) {
        world.cell_tx("engine", &paid(n, &sealed)).await;
    }
    world.run_tap().await.unwrap();
    assert_eq!(
        verdicts(&world, &[1, 2, 3, 4, 5, 6]).await,
        ["proven", "false", "false", "false", "false", "proven"]
    );
}

// Verifies: SAF-020.
#[tokio::test]
async fn a_cause_that_counts_other_rows_than_arrive_is_found() {
    let (world, _) = world(Settings::default()).await;
    world.run_tap().await.unwrap();
    assert_eq!(world.text("SELECT kind FROM watch.finding").await, "");
    let extra = "INSERT INTO kit.changes (cause_id, relation, added, changed, removed) \
                 VALUES ({c}, 'ledger.journal', 1, 0, 0)";
    world.cell_tx("engine", &[extra.to_owned()]).await;
    world.run_tap().await.unwrap();
    assert_eq!(
        world
            .text("SELECT kind || ' ' || subject FROM watch.finding")
            .await,
        "uncaused_change module:ledger"
    );
}

/// The journal of movement `n` that reverses that of movement `of`.
fn reverse(n: u32, of: u32, amount: u64) -> Vec<String> {
    let mut all = journal(n, "reversal", 2, 1, amount);
    all[1] = format!(
        "INSERT INTO ledger.journal VALUES ('{}', '{}', '{}', {{c}})",
        uuid(2000 + n),
        uuid(1000 + n),
        uuid(2000 + of)
    );
    all
}

/// The ID `mov_…` of movement `n`, for numbers below 32.
fn mov(n: u32) -> String {
    let number = u128::from_str_radix(&uuid(1000 + n).replace('-', ""), 16).unwrap();
    let letters = b"0123456789abcdefghjkmnpqrstvwxyz";
    let id: String = (0..26)
        .rev()
        .map(|i| char::from(letters[usize::try_from((number >> (i * 5)) & 31).unwrap()]))
        .collect();
    format!("mov_{id}")
}

fn signed_reversal(n: u32, of: u32, two: [&str; 2]) -> String {
    let mut complete = Object::new();
    for (name, value) in [
        ("movement", mov(n)),
        ("original", mov(of)),
        ("amount", "700".into()),
        ("currency", "ETB".into()),
        ("v", "1".into()),
    ] {
        complete.put(name, Value::Text(value)).unwrap();
    }
    let content = StaffContent {
        kind: StaffKind::Reversal,
        op: w("movement.Reverse"),
        reference: w(&mov(n)),
        digest: Hash::of(complete.write().as_bytes()),
        effect: proofs::Effect::Neutral,
        amount: Some(Amount::new(700).unwrap()),
        currency: Some(w("ETB")),
        to: None,
        not_before: Instant::from_millis(1).unwrap(),
        expires: Instant::from_millis(4_000_000_000_000).unwrap(),
    }
    .write()
    .unwrap();
    let mut all = Object::new();
    for (name, value) in [
        ("content", content.clone()),
        ("first", two[0].to_owned()),
        (
            "first_signature",
            hex(&support::signature(two[0], content.as_bytes())),
        ),
        ("second", two[1].to_owned()),
        (
            "second_signature",
            hex(&support::signature(two[1], content.as_bytes())),
        ),
    ] {
        all.put(name, Value::Text(value)).unwrap();
    }
    proof(n, &hex(&seal(all.write().as_bytes())))
}

// Verifies: SAF-010, MOV-042, PRF-008.
#[tokio::test]
async fn a_reversal_is_proven_only_as_the_mirror_signed_by_two_and_once() {
    let (world, phone) = world(Settings::default()).await;
    for n in [1, 2, 3] {
        let (content, _) = confirmation(700, n);
        world
            .cell_tx("engine", &paid(n, &phone.sealed(&content)))
            .await;
    }
    let mut good = reverse(4, 1, 700);
    good.push(signed_reversal(4, 1, ["stf_a", "stf_b"]));
    let mut again = reverse(5, 1, 700);
    again.push(signed_reversal(5, 1, ["stf_a", "stf_b"]));
    let mut alone = reverse(6, 2, 700);
    alone.push(signed_reversal(6, 2, ["stf_a", "stf_a"]));
    let mut more = reverse(7, 3, 900);
    more.push(signed_reversal(7, 3, ["stf_a", "stf_b"]));
    for tx in [good, again, alone, more] {
        world.cell_tx("engine", &tx).await;
    }
    world.run_tap().await.unwrap();
    assert_eq!(
        verdicts(&world, &[4, 5, 6, 7]).await,
        ["proven", "false", "false", "false"]
    );
}

const BANK: &str = "bank:CBET:1000123456";

struct Sent {
    instruction: String,
    permit: String,
}

/// The instruction of the engine and the permit of the guard for movement `n`.
fn order(n: u32, to: &str) -> Sent {
    let at = |ms| Instant::from_millis(ms).unwrap();
    let times = (at(1000), at(86_401_000));
    let body = Instruction {
        movement: Ordered::Movement(w(&mov(n))),
        act: w("bank_transfer_out"),
        exit: proofs::Exit::Bank,
        connector: Some(w("cbe")),
        op: Some(w("transfer")),
        request_key: w("key-1"),
        amount: Amount::new(700).unwrap(),
        currency: w("ETB"),
        from: w("lac_00000000000000000000000001"),
        to: w(to),
        payer: w(PAYER),
        class: ProofClass::Person,
        not_after: times.1,
    };
    let jti = format!("itr_000000000000000000000000{n:02}");
    let instruction = stamp("engine")
        .sign(&TestKey::new("engine", 5), &jti, times, &body)
        .unwrap();
    let permit = Permit {
        instruction: Hash::of(instruction.as_bytes()),
        request_key: body.request_key.clone(),
        connector: body.connector.clone(),
        op: body.op.clone(),
        amount: body.amount,
        currency: body.currency.clone(),
        to_hash: Hash::of(to.as_bytes()),
    };
    let jti = format!("prm_000000000000000000000000{n:02}");
    let permit = stamp("guard")
        .sign(&TestKey::new("guard", 6), &jti, times, &permit)
        .unwrap();
    Sent {
        instruction,
        permit,
    }
}

fn executed(permit: &str, instruction: &str, reference: &str) -> String {
    let body = Connector {
        connector: w("cbe"),
        external_ref: w(reference),
        raw_hash: Hash::of(b"raw"),
        seen: Seen::Outcome(OutcomeSeen {
            instruction: Hash::of(instruction.as_bytes()),
            permit: Hash::of(permit.as_bytes()),
            result: SeenResult::Executed,
            network_time: Instant::from_millis(1000).unwrap(),
        }),
    };
    let at = |ms| Instant::from_millis(ms).unwrap();
    let times = (at(1000), at(86_401_000));
    stamp("connector")
        .sign(&TestKey::new("connector", 3), reference, times, &body)
        .unwrap()
}

// Verifies: SAF-010, SAF-013.
#[tokio::test]
async fn money_that_leaves_needs_the_person_the_permit_and_the_word_of_the_connector() {
    let (world, phone) = world(Settings::default()).await;
    let clearing = format!(
        "INSERT INTO ledger.account VALUES ('{}', NULL, 'ETB', {{c}})",
        uuid(4)
    );
    world.cell_tx("engine", &[clearing]).await;
    for n in [1, 2] {
        let (content, _) =
            confirmation_on(700, n, Channel::App, BANK, MovementType::BankTransferOut);
        let mut out = journal(n, "bank_transfer_out", 1, 4, 700);
        out[0] = out[0].replace(&format!("'{PAYEE}'"), "''");
        out.push(proof(n, &phone.sealed(&content)));
        world.cell_tx("engine", &out).await;
    }
    world.run_tap().await.unwrap();
    assert_eq!(verdicts(&world, &[1, 2]).await, ["waiting", "waiting"]);
    let now = Instant::from_millis(2000).unwrap();
    let good = order(1, BANK);
    // The guard permits another destination than the person has confirmed.
    let other = order(2, "bank:CBET:9999999999");
    for (n, o) in [(1, &good), (2, &other)] {
        let (instruction, permit) = (o.instruction.clone(), o.permit.clone());
        world
            .watch
            .permit(n, instruction, permit, now)
            .await
            .unwrap();
    }
    assert_eq!(verdict(&world, 1).await, "waiting");
    for (o, reference) in [(&good, "r1"), (&other, "r2")] {
        let statement = executed(&o.permit, &o.instruction, reference);
        world.watch.outcome(statement, now).await.unwrap();
    }
    assert_eq!(verdicts(&world, &[1, 2]).await, ["proven", "false"]);
    let unknown = executed("nobody", "nothing", "r3");
    world.watch.outcome(unknown, now).await.unwrap();
    assert!(
        world
            .text("SELECT kind || ' ' || subject FROM watch.finding")
            .await
            .contains("outside_without_permit connector:cbe")
    );
    // The connector and the exit that nobody entered for it: every exit is stopped.
    let stops = world.text("SELECT scope FROM watch.stop_order").await;
    assert!(
        stops.contains("connector:cbe")
            && stops.contains("exit:bank")
            && stops.contains("exit:cash")
    );
}

// Verifies: SAF-018, SAF-015.
#[tokio::test]
async fn a_confirmation_from_ussd_needs_the_session_of_the_operator_and_heavy_hours_wait() {
    let (world, _) = world(Settings::default()).await;
    let key = Phone::new();
    let ussd = How {
        pin: Some(("pin", PinChannel::Ussd)),
        signed: false,
        release: "rel-1",
    };
    let typed = |quote| {
        let (content, _) = confirmation_on(
            700,
            quote,
            Channel::Ussd,
            crate::PHONE,
            MovementType::P2pTransfer,
        );
        key.evidence(&content, &ussd)
    };
    let delivered = "UPDATE watch.setting SET value = 1 WHERE name = 'ussd_delivered'";
    world.owner.batch_execute(delivered).await.unwrap();
    world.cell_tx("engine", &paid(1, &typed(1))).await;
    world.run_tap().await.unwrap();
    assert_eq!(verdict(&world, 1).await, "waiting");
    let list = async |sessions: &[&str], signer: &str| {
        use std::fmt::Write as _;
        let mut content = format!("sessions {} 2000", support::CELL);
        for session in sessions {
            write!(content, "\n{session}").unwrap();
        }
        let signature = support::signature(signer, content.as_bytes());
        let list = Sessions {
            sessions,
            complete_ms: 2000,
            signature: &signature,
        };
        world.watch.operator_sessions(&list, &support::Signed).await
    };
    assert_eq!(
        list(&["device-1"], "engine/i1").await,
        Err(Fault::Signature)
    );
    list(&["device-1"], "operator/ussd").await.unwrap();
    assert_eq!(verdict(&world, 1).await, "proven");
    // No profile is signed: money from a line waits before it can leave the receiver.
    assert_eq!(available(&world, 2).await, "0");
    assert_eq!(available(&world, 1).await, "0");
    let settle = "UPDATE watch.setting SET value = 0 WHERE name = 'ussd_settle_ms'";
    world.owner.batch_execute(settle).await.unwrap();
    assert_eq!(available(&world, 2).await, "700");
    // A session that the complete list does not hold is invented.
    world
        .owner
        .batch_execute("DELETE FROM watch.ussd_session")
        .await
        .unwrap();
    world.cell_tx("engine", &paid(2, &typed(2))).await;
    world.run_tap().await.unwrap();
    assert_eq!(verdict(&world, 2).await, "false");
}

// Verifies: SAF-025.
#[tokio::test]
async fn a_store_that_would_let_go_earlier_gets_nothing_and_gives_no_cover() {
    let world = World::with_lock(Settings::default(), 86_400_000).await;
    world
        .cell_tx("engine", &journal(1, "p2p_transfer", 1, 2, 5))
        .await;
    assert_eq!(world.run_tap().await, Err(Fault::Store));
    assert_eq!(world.text("SELECT count(*) FROM watch.movement").await, "0");
    assert_eq!(world.watch.cover().await, Err(Fault::Missing));
}

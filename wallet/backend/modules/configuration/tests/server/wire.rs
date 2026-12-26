// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The snapshot as a part gets it over the wire.

use std::sync::Arc;
use std::time::Duration;

use configuration::{
    ConfigApi, ConfigSnapshot, ConfigSwitchState, LoadError, Reader, WatchSnapshotsRequest,
    WatchSnapshotsResponse, op,
};
use kit_contract::{Base64, Caller};

use crate::release::{PAST, approve};
use crate::signing::{activate, checked, refused};
use crate::staff::trust_with;
use crate::{Rules, clock, pack};

fn part(environment: &str) -> Reader {
    Reader::empty(
        pack(),
        Arc::new(Rules("")),
        clock(),
        trust_with(environment, Duration::ZERO),
    )
}

fn of(snapshots: &[ConfigSnapshot]) -> WatchSnapshotsResponse {
    WatchSnapshotsResponse {
        snapshots: snapshots.to_vec(),
        switches: Vec::new(),
    }
}

async fn answer() -> Vec<ConfigSnapshot> {
    let (mut world, _, module, _, release) = checked("features", crate::signing::FEATURES).await;
    approve(&world, "second");
    activate(&mut world, &module, release, PAST).await;
    module.activate_due(&mut world.ctx).await.unwrap();
    let allowed = kit_contract::testing::admitted::<op::WatchSnapshots>(Caller::System).unwrap();
    let request = WatchSnapshotsRequest { after_number: 0 };
    module
        .watch_snapshots(&mut world.ctx, &allowed, request)
        .await
        .unwrap()
        .snapshots
}

// Verifies: CFG-047, CFG-111, CFG-112.
// Example: CFG-047/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_part_checks_every_release_of_an_answer_itself() {
    let found = answer().await;
    assert_eq!(found.iter().map(|s| s.number).collect::<Vec<_>>(), [1, 2]);

    let reader = part("test");
    assert!(matches!(reader.follow(&of(&[])), Err(LoadError::Missing)));
    assert!(!reader.ready());
    assert!(reader.follow(&of(&found[..1])).unwrap());
    assert!(!reader.ready(), "more may follow");
    assert!(!reader.follow(&of(&[])).unwrap());
    assert!(reader.ready());

    // One value changed, the signatures as they were.
    let mut forged = found[1..].to_vec();
    let changed = forged[0].evidence.last().unwrap().members[0].clone();
    let document = forged[0]
        .documents
        .iter_mut()
        .find(|d| d.name == changed.name && d.kind == changed.kind)
        .unwrap();
    document.content = Base64::parse("e30=").unwrap();
    refused(reader.follow(&of(&forged)), "signatures");
    // A document that the release names and the answer leaves out.
    let mut short = found[1..].to_vec();
    short[0].documents.clear();
    refused(reader.follow(&of(&short)), "content");
    assert_eq!(reader.snapshot().number, 1);

    assert!(reader.follow(&of(&found[1..])).unwrap());
    // An older snapshot, and the newest under a higher number.
    refused(reader.follow(&of(&found[..1])), "number");
    let mut again = found[..1].to_vec();
    again[0].number = 3;
    refused(reader.follow(&of(&again)), "old_version");
    assert_eq!(reader.snapshot().number, 2);
    assert!(!reader.follow(&of(&[])).unwrap());

    // The signatures name the environment, so those of another one do not hold.
    refused(part("live").follow(&of(&found)), "signatures");
    // A gap: the second release alone.
    refused(part("test").follow(&of(&found[1..])), "number");
}

// Verifies: CFG-044, CFG-047.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_over_the_wire_is_believed_and_an_unsigned_clearing_is_not() {
    let found = answer().await;
    let reader = part("test");
    let switch = |stopped, number| ConfigSwitchState {
        feature: kit_contract::Code::parse("pay").unwrap(),
        stopped,
        number,
        asked_at: None,
        asker_id: None,
        signatures: Vec::new(),
    };
    let with = |one, snapshots: &[ConfigSnapshot]| WatchSnapshotsResponse {
        switches: vec![one],
        ..of(snapshots)
    };
    reader.follow(&with(switch(true, 2), &found)).unwrap();
    assert!(reader.switched_off("pay"));
    // Cleared without signatures, under the same number or an older one.
    for number in [2, 1] {
        refused(reader.follow(&with(switch(false, number), &[])), "switch");
        assert!(reader.switched_off("pay"));
    }
    reader.follow(&of(&[])).unwrap();
    assert!(reader.switched_off("pay"), "a switch left out stays");
}

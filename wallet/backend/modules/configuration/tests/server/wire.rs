// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The snapshot as a part gets it over the wire.

use std::sync::Arc;
use std::time::Duration;

use configuration::{ConfigApi, ConfigSnapshot, LoadError, Reader, WatchSnapshotsRequest, op};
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
    assert!(matches!(reader.follow(&[]), Err(LoadError::Missing)));
    assert!(!reader.ready());
    assert!(reader.follow(&found[..1]).unwrap());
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
    refused(reader.follow(&forged), "signatures");
    // A document that the release names and the answer leaves out.
    let mut short = found[1..].to_vec();
    short[0].documents.clear();
    refused(reader.follow(&short), "content");
    assert_eq!(reader.snapshot().number, 1);

    assert!(reader.follow(&found[1..]).unwrap());
    // An older snapshot, and the newest under a higher number.
    refused(reader.follow(&found[..1]), "number");
    let mut again = found[..1].to_vec();
    again[0].number = 3;
    refused(reader.follow(&again), "old_version");
    assert_eq!(reader.snapshot().number, 2);
    assert!(!reader.follow(&[]).unwrap());

    // The signatures name the environment, so those of another one do not hold.
    refused(part("live").follow(&found), "signatures");
    // A gap: the second release alone.
    refused(part("test").follow(&found[1..]), "number");
}

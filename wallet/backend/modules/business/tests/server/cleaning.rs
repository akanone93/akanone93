// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What can no longer be repeated goes; what can be repeated still has one effect.

use crate::asking::refused;
use crate::files::{THREE, company, sheet, upload};
use crate::software::public_key;
use crate::world::World;

/// Moves every upload this far into the past.
fn age(world: &World, hours: u32) {
    world.seed(&format!(
        "ALTER TABLE business.upload DISABLE TRIGGER USER;
         UPDATE business.upload SET touched_at = transaction_timestamp()
            - interval '{hours} hours';
         ALTER TABLE business.upload ENABLE TRIGGER USER;"
    ));
}

async fn work(world: &World) {
    let mut context = world.context();
    world.module.run_due(&mut context).await.unwrap();
}

const UPLOADS: &str = "SELECT count(*) FROM business.upload";

// Verifies: BUS-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_cleared_upload_repeated_is_still_the_same_file() {
    let (world, _) = company().await;
    let sent = upload(&sheet(THREE), None);
    let first = world.does("UploadFile", 1, sent.clone()).await.unwrap();
    work(&world).await;
    assert_eq!(world.one(UPLOADS), "1", "it has only just ended");
    age(&world, 1);
    work(&world).await;
    assert_eq!(world.one(UPLOADS), "0");
    assert_eq!(world.one("SELECT count(*) FROM business.upload_part"), "0");
    let again = world.does("UploadFile", 1, sent).await.unwrap();
    assert_eq!(again, first);
    let other = upload(&sheet("a,A,999,XAF,r\n"), None);
    refused(world.does("UploadFile", 1, other).await, "WLT-0007");
    assert_eq!(world.one("SELECT count(*) FROM business.file"), "1");
}

// Verifies: BUS-030.
#[tokio::test(flavor = "multi_thread")]
async fn an_unfinished_upload_goes_after_the_time_of_an_approval() {
    let (world, _) = company().await;
    let text = sheet(THREE);
    let (first, _) = text.as_bytes().split_at(10);
    let started = world.does("UploadFile", 1, upload(&text, Some((0, first))));
    started.await.unwrap();
    age(&world, 23);
    work(&world).await;
    assert_eq!(world.one(UPLOADS), "1");
    age(&world, 25);
    work(&world).await;
    assert_eq!(world.one(UPLOADS), "0");
}

// Verifies: BUS-100.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_of_software_cannot_be_repeated_after_the_cleaning() {
    let world = World::pair().await;
    world.software(1, "A").await;
    let key = public_key("A");
    let take = |shift: i32| {
        format!(
            "SELECT 'by:' || coalesce(business.take_call('{key}', '192.0.2.7',
             date_trunc('hour', transaction_timestamp()) + make_interval(secs => {shift}),
             'k', 100000), 'nobody')"
        )
    };
    // The newest call that still passes stays, and a repeat of it is refused by its row.
    let at = world.one(
        "SELECT business.utc(date_trunc('milliseconds', clock_timestamp())
         - interval '890 seconds')",
    );
    let recent = format!(
        "SELECT 'by:' || coalesce(business.take_call('{key}', '192.0.2.7', '{at}', 'k',
         100000), 'nobody')"
    );
    assert!(world.as_module(&recent).unwrap().contains("by:pty_"));
    work(&world).await;
    assert!(world.as_module(&recent).unwrap().contains("by:nobody"));
    // A call old enough to go is refused by its time, whatever skew is named.
    world.seed(
        "ALTER TABLE business.software_call DISABLE TRIGGER USER;
         INSERT INTO business.software_call (fingerprint, signed_at, request_key, cause_id)
         SELECT key_fingerprint, date_trunc('hour', transaction_timestamp())
             - interval '2 hours', 'k', gen_random_uuid() FROM business.technical_user;
         ALTER TABLE business.software_call ENABLE TRIGGER USER;",
    );
    let calls = "SELECT count(*) FROM business.software_call";
    assert_eq!(world.one(calls), "2");
    work(&world).await;
    assert_eq!(world.one(calls), "1");
    assert!(world.as_module(&take(-7200)).unwrap().contains("by:nobody"));
}

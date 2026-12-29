// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A file of the most lines that the default allows, through the module with stand-ins that
//! answer at once (QLT-010). The times are printed, not judged: the machine of a test says
//! nothing about the one that serves.

use std::fmt::Write as _;
use std::time::Instant;

use business::BusinessLineState;
use serde_json::json;

use crate::files::{approves, company, sheet, upload};
use crate::world::id;
use kit_contract::testing::OTHER_PERSON;

const LINES: u32 = 10_000;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "load: cargo test -- --ignored load"]
#[expect(
    clippy::print_stdout,
    clippy::disallowed_methods,
    reason = "the times of this machine are the result"
)]
async fn load_a_file_of_ten_thousand_lines() {
    let (world, vault) = company().await;
    let mut lines = String::new();
    for line in 0..LINES {
        writeln!(lines, "a,A,{},XAF,r", 100 + line).unwrap();
    }
    let text = sheet(&lines);
    let timed = |what: &str, since: Instant| println!("{what}: {:?}", since.elapsed());

    let since = Instant::now();
    let mut file = String::new();
    for (position, bytes) in (0..).zip(text.as_bytes().chunks(30_000)) {
        let sent = upload(&text, Some((position, bytes)));
        let done = world.does("UploadFile", 1, sent).await.unwrap();
        done["fileId"]
            .as_str()
            .unwrap_or_default()
            .clone_into(&mut file);
    }
    timed("upload", since);

    let since = Instant::now();
    let checked = json!({ "fileId": file });
    world.does("CheckFile", 2, checked).await.unwrap();
    timed("check", since);
    assert_eq!(
        world.one("SELECT number FROM business.file"),
        LINES.to_string()
    );

    let since = Instant::now();
    let sent = world.submit(3, &file).await.unwrap();
    timed("submit", since);

    let order = sent["orderId"].as_str().unwrap().to_owned();
    approves(&world, OTHER_PERSON, 4, &order).await;
    let since = Instant::now();
    approves(&world, &id("pty", "h"), 5, &order).await;
    timed("last approval and send", since);
    assert_eq!(vault.said().containers.len(), 1);

    let mut context = world.context();
    let since = Instant::now();
    for row in 2..LINES + 2 {
        let movement = format!("mov_{row:026}");
        let state = BusinessLineState::Completed;
        world
            .module
            .line_reported(&mut context, &file, row, state, &movement, None)
            .await
            .unwrap();
        if row % 2_000 == 1 {
            timed("results so far", since);
        }
    }
    timed("all results", since);
    assert_eq!(world.one("SELECT state FROM business.file"), "finished");
    assert_eq!(world.one("SELECT result FROM business.orders"), "completed");
}

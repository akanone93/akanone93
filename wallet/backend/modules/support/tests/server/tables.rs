// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database itself refuses, asked as the role of the module.

use crate::world::{PERSON, World, cnv, cnv_uuid};

// Verifies: SUP-013, SUP-015, SUP-004.
#[tokio::test]
async fn the_database_refuses_what_the_rules_do_not_allow() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    let id = cnv_uuid(&cnv('1'));
    world.photo(1).await.unwrap();
    let cases = [
        (
            "INSERT INTO support.conversation (id) VALUES (gen_random_uuid())".to_owned(),
            "permission denied",
        ),
        (
            format!("UPDATE support.conversation SET state = 'closed' WHERE id = '{id}'"),
            "does not go from waiting_staff to closed",
        ),
        (
            format!("UPDATE support.conversation SET owner = 'x' WHERE id = '{id}'"),
            "stay",
        ),
        (
            "UPDATE support.message SET author = 'staff'".to_owned(),
            "permission denied",
        ),
        (
            "UPDATE support.attachment SET scan = 'clean', scanned_sha256 = sha256('x')".to_owned(),
            "attachment_check",
        ),
        (
            "DELETE FROM support.part".to_owned(),
            "only a refused file is deleted",
        ),
        (
            "INSERT INTO support.search_miss (language, day, query) VALUES ('en', now(), 'a 1')"
                .to_owned(),
            "search_miss_query_check",
        ),
    ];
    for (statement, why) in cases {
        let found = world.refusal(&statement);
        assert!(found.contains(why), "{statement}: {found}");
    }
}

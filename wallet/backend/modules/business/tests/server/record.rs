// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The record of actions and what needs attention.

use business::BusinessSignIn;
use kit_contract::Wire as _;
use kit_contract::testing::{OTHER_PERSON, PERSON};
use serde_json::{Value, json};

use crate::files::{sheet, upload};
use crate::world::{World, id};

fn codes(account: &Value) -> Vec<String> {
    let all = account["attention"].as_array().cloned().unwrap_or_default();
    all.iter()
        .map(|one| one["code"].as_str().unwrap().to_owned())
        .collect()
}

fn signed_in(at: &str, country: &str) -> BusinessSignIn {
    let seen = json!({ "at": at, "countryCode": country, "deviceKind": "phone" });
    BusinessSignIn::accept(seen).unwrap()
}

fn entries(audit: &Value) -> Vec<(String, String, bool)> {
    let all = audit["entries"].as_array().cloned().unwrap_or_default();
    let word = |one: &Value, key: &str| one[key].as_str().unwrap_or_default().to_owned();
    all.iter()
        .map(|one| {
            let content = one["contentHash"].is_string() && one["at"].is_string();
            (word(one, "actor"), word(one, "action"), content)
        })
        .collect()
}

// Verifies: BUS-114.
#[tokio::test(flavor = "multi_thread")]
async fn actions_of_users_and_of_software_are_recorded_and_stay() {
    let (world, _) = crate::files::company().await;
    let rights = crate::world::ALL_RIGHTS.replace('\n', "");
    world.seed(&format!("UPDATE business.member SET rights = '{rights}';"));
    let party = world.software(1, "A").await;
    world.api_pays(&party, 10, 100).await.unwrap();
    world.seed(&format!(
        "UPDATE business.member SET rights = '{}';",
        crate::files::RIGHTS
    ));
    let sent = upload(&sheet("a,A,100,XAF,r\n"), None);
    world.does("UploadFile", 11, sent).await.unwrap();
    let audit = world.does("GetAudit", 12, json!({})).await.unwrap();
    let kept = entries(&audit);
    let has = |actor: &str, action: &str| {
        kept.iter()
            .any(|(who, what, content)| who == actor && what == action && *content)
    };
    assert!(has(&party, "op.api_create_payment"), "{kept:?}");
    assert!(has(PERSON, "file.uploaded"), "{kept:?}");
    assert!(has(PERSON, "op.create_technical_user"), "{kept:?}");
    for statement in [
        "UPDATE business.audit SET actor = 'system'",
        "DELETE FROM business.audit",
    ] {
        let refused = world.as_module(statement).unwrap_err();
        assert!(refused.contains("42501"), "{refused}");
        let refused = world.db.psql("postgres", &[statement]).unwrap_err();
        assert!(refused.contains("WC0"), "{refused}");
    }
}

// Verifies: BUS-116, BUS-017, BUS-025.
#[tokio::test(flavor = "multi_thread")]
async fn what_needs_attention_is_named_most_important_first() {
    let world = World::pair().await;
    // Two users, and two approvals besides the creator are asked: nobody can have them.
    world.seed(&format!(
        "UPDATE business.member SET review_asked_at = transaction_timestamp()
         WHERE party_id = '{OTHER_PERSON}';
         INSERT INTO business.technical_user (id, account_id, party_id, key_fingerprint, rights,
             allowed_addresses, state, created_at, last_used_at, cause_id)
         VALUES (gen_random_uuid(), '{}', '{}', '{}', '[]', '{{192.0.2.1}}', 'active',
             transaction_timestamp() - interval '2 years', transaction_timestamp(),
             gen_random_uuid());",
        id("biz", "a"),
        id("pty", "s"),
        "cd".repeat(32)
    ));
    let now = world.one("SELECT business.utc(clock_timestamp())");
    let old = "2020-01-01T00:00:00.000Z";
    world.others.said().engine.sign_ins = vec![signed_in(&now, "CM"), signed_in(old, "GA")];
    let shown = world.does("GetAccount", 1, json!({})).await.unwrap();
    let named = [
        "requirement.too_few",
        "supplier.paid_alone",
        "signin.new_country",
        "review.due",
        "key.stale",
    ];
    assert_eq!(codes(&shown), named, "{shown}");
    assert!(shown.get("score").is_none());
    let travelled = &shown["attention"][2];
    assert_eq!(travelled["values"], json!([PERSON, OTHER_PERSON]));
    // Only old sign-ins: unused. A known country is not new.
    world.others.said().engine.sign_ins = vec![signed_in(old, "GA")];
    let shown = world.does("GetAccount", 2, json!({})).await.unwrap();
    assert!(
        codes(&shown).contains(&"signin.unused".to_owned()),
        "{shown}"
    );
    world.others.said().engine.sign_ins = vec![signed_in(&now, "GA"), signed_in(old, "GA")];
    let shown = world.does("GetAccount", 3, json!({})).await.unwrap();
    assert!(
        !codes(&shown).iter().any(|c| c.starts_with("signin.")),
        "{shown}"
    );
    // Nobody answers about sign-ins: the account is shown without those codes.
    world.others.said().engine.silent = true;
    let shown = world.does("GetAccount", 4, json!({})).await.unwrap();
    assert_eq!(codes(&shown).len(), 4, "{shown}");
    // A user who does not administer learns none of it.
    world.seed(&format!(
        "UPDATE business.member SET administer = false WHERE party_id = '{PERSON}';"
    ));
    let shown = world.does("GetAccount", 5, json!({})).await.unwrap();
    assert!(codes(&shown).is_empty(), "{shown}");
}

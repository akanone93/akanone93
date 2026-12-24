// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The record, the cell, trials, listing and withdrawing.

use configuration::{
    ConfigApi, ConfigState, ConfigTrialKind, ListVersionsRequest, LoadError, MIGRATIONS,
    PutTrialRequest, Reader, ValidateRequest, ValidateResponse, WithdrawRequest, op,
};
use kit_contract::{Code, Hash, Refusal};
use kit_db::Cause;
use kit_db::unused_files;

use crate::{Failed, Rules, World, admitted, base64, draft, pack, serving};

fn count(world: &World, question: &str) -> String {
    world.db.ask(question)
}

async fn validate(
    world: &mut World,
    module: &configuration::Configuration,
    release: kit_ids::ConfigVersionId,
) -> ValidateResponse {
    let request = ValidateRequest {
        release_id: release,
    };
    let done: Result<_, Failed> = world
        .ctx
        .transaction(Cause::operation("config.Validate"), async |tx| {
            let allowed = admitted::<op::Validate>();
            let answer = module.validate(tx, &allowed, request.clone());
            answer.await.map_err(Failed::Refused)
        })
        .await;
    done.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn every_query_fits_the_database_and_every_file_is_used() {
    let world = World::new().await;
    let all = configuration::QUERIES.concat();
    let checked = kit_db::check_queries(&mut world.db.context("staff", "stf_1"), &all).await;
    assert_eq!(checked, Ok(Vec::new()));
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let unused = unused_files(folder, "queries", &all).unwrap();
    assert_eq!(unused, Vec::<String>::new());
    assert!(MIGRATIONS.len() >= 2);
}

// Verifies: CFG-006.
#[tokio::test(flavor = "multi_thread")]
async fn every_change_is_recorded_and_active_releases_form_a_chain() {
    let (world, _, _) = serving().await;
    let recorded = count(
        &world,
        "SELECT count(*) FROM config.audit WHERE object LIKE 'release %' AND action = 'active' \
         AND principal = 'stf_1' AND reason = 'r' AND length(content_hash) = 32",
    );
    assert_eq!(recorded, "1");
    let chained = count(
        &world,
        "SELECT length(chain_hash) FROM config.release WHERE snapshot_number = 1",
    );
    assert_eq!(chained, "32");
    for statement in [
        "INSERT INTO config.audit (principal, object, action, content_hash) VALUES ('a', 'b', 'c', '')",
        "UPDATE config.audit SET reason = 'other'",
        "DELETE FROM config.audit",
        "UPDATE config.release SET chain_hash = sha256('x') WHERE snapshot_number = 1",
    ] {
        world.run(true, statement).unwrap_err();
    }
    world.run(false, "DELETE FROM config.audit").unwrap_err();
}

// Verifies: CFG-007.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_belongs_to_its_cell_and_no_other() {
    let (mut world, _, _) = serving().await;
    let other = "INSERT INTO config.release (id, title, reason, created_by, institution) VALUES \
        (gen_random_uuid(), 't', 'r', 'stf_01m8qedc00e008000000000019', 'ins_00000000000000000000000002')";
    world.run(true, other).unwrap_err();
    world.run(false, other).unwrap_err();
    world.run(true, "INSERT INTO config.cell (institution, environment) VALUES ('ins_00000000000000000000000002', 'live')").unwrap_err();
    // The database of another cell, restored here.
    world
        .db
        .psql(
            "postgres",
            &[
                "ALTER TABLE config.cell DISABLE TRIGGER USER",
                "UPDATE config.cell SET environment = 'live'",
            ],
        )
        .unwrap();
    let started = Reader::start(
        &mut world.ctx,
        pack(),
        std::sync::Arc::new(Rules("")),
        crate::clock(),
        crate::staff::trust(),
    )
    .await;
    assert!(matches!(
        started,
        Err(LoadError::Invalid {
            check: "package",
            ..
        })
    ));
}

// Verifies: CFG-034.
// Example: CFG-034/a.
#[tokio::test(flavor = "multi_thread")]
async fn in_live_an_unconfirmed_value_keeps_the_release_a_draft() {
    for (environment, state) in [("test", ConfigState::Checked), ("live", ConfigState::Draft)] {
        let (mut world, _, module) = crate::serving_in(environment).await;
        let request = draft("products", "a", r#"{"code":"a","names":{"en":"A"}}"#);
        let put = world.put(&module, request).await.unwrap();
        let answer = validate(&mut world, &module, put.release.id).await;
        assert_eq!(answer.release.state, state, "{environment}");
        let listed = answer.findings.iter().any(|f| {
            f.path
                .as_ref()
                .is_some_and(|p| p.as_str() == "pack.limits.level1.dayMax")
        });
        assert_eq!(listed, environment == "live");
    }
}

// Verifies: CFG-031.
// Example: CFG-031/a.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_trial_of_this_content_nothing_becomes_checked() {
    let (world, _, _) = serving().await;
    world.run(false, "INSERT INTO config.release (id, title, reason, created_by) VALUES ('00000000-0000-7000-8000-000000000002', 'fees', 'r', 'stf_01m8qedc00e008000000000019')").unwrap();
    let put = |content: &str| {
        format!(
            "INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (gen_random_uuid(), '00000000-0000-7000-8000-000000000002', 'fees', 'f', 1, convert_to('{content}', 'UTF8'), 'stf_01m8qedc00e008000000000019', 'r')"
        )
    };
    let checked = "UPDATE config.release SET state = 'checked' WHERE title = 'fees'";
    world.run(true, &put(r#"{"a":1}"#)).unwrap();
    world.run(true, checked).unwrap_err();
    world.run(true, "INSERT INTO config.trial (kind, content_hash, run, result) SELECT kind, content_hash, 'trial', 'ok' FROM config.member WHERE kind = 'fees'").unwrap();
    world.run(true, &put(r#"{"a":2}"#)).unwrap();
    world.run(true, checked).unwrap_err();
    world.run(true, &put(r#"{"a":1}"#)).unwrap();
    world.run(true, checked).unwrap();
}

// Verifies: CFG-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_trial_is_taken_only_from_the_owner_and_once() {
    let (mut world, _, module) = serving().await;
    for (kind, taken) in [
        ("fees", false),
        ("risk_rules", false),
        ("features", true),
        ("features", true),
    ] {
        let request = PutTrialRequest {
            kind: Code::parse(kind).unwrap(),
            content_hash: Hash::parse(&"a".repeat(64)).unwrap(),
            run: ConfigTrialKind::Trial,
            result: base64("ok"),
        };
        let done: Result<_, Failed> = world
            .ctx
            .transaction(Cause::operation("config.PutTrial"), async |tx| {
                let allowed =
                    kit_contract::testing::admitted::<op::PutTrial>(kit_contract::Caller::System)
                        .unwrap();
                let answer = module.put_trial(tx, &allowed, request.clone());
                answer.await.map_err(Failed::Refused)
            })
            .await;
        match done {
            Ok(_) => assert!(taken, "{kind}"),
            Err(Failed::Refused(Refusal::Passed(_))) => assert!(!taken),
            Err(other) => panic!("{other:?}"),
        }
    }
    assert_eq!(count(&world, "SELECT count(*) FROM config.trial"), "1");
}

// Verifies: CFG-017, CFG-006.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_withdrawals_one_takes_effect_and_the_list_shows_it() {
    let (mut world, _, module) = serving().await;
    for name in ["a", "b"] {
        let content = format!(r#"{{"code":"{name}","names":{{"en":"A"}}}}"#);
        world
            .put(&module, draft("products", name, &content))
            .await
            .unwrap();
    }
    let page = |size, token| ListVersionsRequest {
        kind: Some(Code::parse("products").unwrap()),
        name: None,
        state: Some(ConfigState::Draft),
        page_size: Some(size),
        page_token: token,
    };
    let allowed = admitted::<op::ListVersions>();
    let first = module
        .list_versions(&mut world.ctx, &allowed, page(1, None))
        .await
        .unwrap();
    assert_eq!((first.versions.len(), first.releases.len()), (1, 1));
    let second = module
        .list_versions(&mut world.ctx, &allowed, page(1, first.next_page_token))
        .await
        .unwrap();
    assert_ne!(first.versions[0].id, second.versions[0].id);

    let release = first.releases[0].clone();
    let request = WithdrawRequest {
        release_id: release.id,
        etag: release.etag,
    };
    let mut other = world.db.context("staff", "stf_01m8qedc00e008000000000019");
    let allowed = admitted::<op::Withdraw>();
    let (one, two) = tokio::join!(
        module.withdraw(&mut world.ctx, &allowed, request.clone()),
        module.withdraw(&mut other, &allowed, request.clone()),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    let lost = format!("{:?}", one.err().or(two.err()));
    assert!(lost.contains("CHANGED_MEANWHILE"), "{lost}");
    let again = module
        .list_versions(&mut world.ctx, &allowed_list(), page(10, None))
        .await
        .unwrap();
    assert_eq!(again.versions.len(), 1);
    let kept = ListVersionsRequest {
        state: Some(ConfigState::Withdrawn),
        ..page(10, None)
    };
    let gone = module
        .list_versions(&mut world.ctx, &allowed_list(), kept)
        .await
        .unwrap();
    assert_eq!(gone.releases[0].state, ConfigState::Withdrawn);
    let late = WithdrawRequest {
        release_id: release.id,
        etag: gone.releases[0].etag.clone(),
    };
    let refused = module.withdraw(&mut world.ctx, &allowed, late).await;
    assert!(
        format!("{refused:?}").contains("VERSION_STATE"),
        "{refused:?}"
    );
}

fn allowed_list() -> kit_contract::Admitted<op::ListVersions> {
    admitted::<op::ListVersions>()
}

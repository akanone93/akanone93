// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Scheduling and activation of releases.

use std::sync::Arc;

use configuration::{
    ActivateRequest, ActivateResponse, ConfigApi, ConfigState, Configuration, Reader, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Halt, PersonalText};
use kit_db::Context;
use kit_ids::ConfigVersionId;

use crate::{Rules, World, admitted, draft, pack, serving};

pub(crate) const PAST: &str = "2026-02-01T00:00:00.000Z";
pub(crate) const FUTURE: &str = "2099-01-01T00:00:00.000Z";

pub(crate) async fn put(
    world: &mut World,
    module: &Configuration,
    title: &str,
    kind: &str,
    name: &str,
    content: &str,
) -> ConfigVersionId {
    let mut request = draft(kind, name, content);
    request.title = Some(PersonalText::new(title.to_owned()));
    world.put(module, request).await.unwrap().release.id
}

/// Approves a release as the owner of the database, past every check of the module.
pub(crate) fn approve(world: &World, title: &str) {
    let of = format!("title = '{title}'");
    world
        .run(
            false,
            &format!("UPDATE config.release SET state = 'checked' WHERE {of} AND state = 'draft'"),
        )
        .unwrap();
    world.approve(title, crate::SIGNER_1).unwrap();
    world.approve(title, crate::SIGNER_2).unwrap();
    world
        .run(
            false,
            &format!("UPDATE config.release SET state = 'approved' WHERE {of}"),
        )
        .unwrap();
}

fn tag(world: &World, title: &str) -> String {
    world.db.ask(&format!(
        "SELECT 'v' || etag FROM config.release WHERE title = '{title}'"
    ))
}

fn state(world: &World, title: &str) -> String {
    world.db.ask(&format!(
        "SELECT state FROM config.release WHERE title = '{title}'"
    ))
}

async fn activate(
    module: &Configuration,
    ctx: &mut Context,
    allowed: &Admitted<op::Activate>,
    release: ConfigVersionId,
    etag: &str,
    at: &str,
) -> Result<ActivateResponse, Halt<configuration::ConfigError>> {
    let request = ActivateRequest {
        release_id: release,
        etag: kit_contract::Token::parse(etag).unwrap(),
        effective_at: kit_ids::Instant::parse(at).unwrap(),
    };
    module.activate(ctx, allowed, request).await
}

fn refused<T: std::fmt::Debug>(result: T, code: &str) {
    let text = format!("{result:?}");
    assert!(text.contains(code), "{code}: {text}");
}

const PRODUCT: &str = r#"{"code":"a","names":{"en":"A"}}"#;

// Verifies: CFG-017, CFG-040.
// Example: CFG-017/a.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_activations_one_takes_effect_and_a_signer_alone_starts_none() {
    let (mut world, _, module) = serving().await;
    let release = put(&mut world, &module, "second", "products", "a", PRODUCT).await;
    let allowed = admitted::<op::Activate>();
    let early = tag(&world, "second");
    let refusal = activate(&module, &mut world.ctx, &allowed, release, &early, FUTURE).await;
    refused(refusal, "VERSION_STATE");
    approve(&world, "second");
    let etag = tag(&world, "second");
    let signer = Ask::new(op::Activate::OPERATION, Caller::Staff)
        .unwrap()
        .holding("wallet.config.approve");
    let signer = Admitted::<op::Activate>::check(&signer.call().unwrap()).unwrap();
    let refusal = activate(&module, &mut world.ctx, &signer, release, &etag, FUTURE).await;
    refused(refusal, "NOT_ALLOWED");
    let mut other = world.db.context("staff", "stf_01m8qedc00e008000000000019");
    let (one, two) = tokio::join!(
        activate(&module, &mut world.ctx, &allowed, release, &etag, FUTURE),
        activate(&module, &mut other, &allowed, release, &etag, FUTURE),
    );
    assert_ne!(one.is_ok(), two.is_ok());
    refused(one.err().or(two.err()), "CHANGED_MEANWHILE");
    assert_eq!(state(&world, "second"), "scheduled");
    // Nothing is active before its time.
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 0);
    assert_eq!(state(&world, "second"), "scheduled");
}

// Verifies: CFG-011, CFG-013, CFG-018.
// Example: CFG-013/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_due_while_stopped_is_active_before_the_first_request() {
    let (mut world, reader, module) = serving().await;
    let release = put(&mut world, &module, "second", "products", "a", PRODUCT).await;
    approve(&world, "second");
    let etag = tag(&world, "second");
    let allowed = admitted::<op::Activate>();
    activate(&module, &mut world.ctx, &allowed, release, &etag, PAST)
        .await
        .unwrap();
    let held = reader.snapshot();
    // The program starts again.
    let again = Arc::new(Reader::empty(
        pack(),
        Arc::new(Rules("")),
        crate::clock(),
        crate::staff::trust(),
    ));
    assert!(!again.ready());
    let restarted = crate::module(Arc::clone(&again));
    restarted.start_up(&mut world.ctx).await.unwrap();
    assert_eq!(again.snapshot().number, 2);
    assert!(again.ready());
    assert_eq!(held.number, 1);
    assert_eq!(state(&world, "second"), "active");
    let told = world
        .db
        .ask("SELECT count(*) FROM config.kit_outbox WHERE kind = 'config.versionActivated.v1'");
    assert_eq!(told, "1");
    assert_eq!(restarted.activate_due(&mut world.ctx).await.unwrap(), 0);
}

// Verifies: CFG-012.
// Example: CFG-012/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_has_not_seen_the_newest_snapshot_is_not_ready() {
    let (mut world, _, _) = serving().await;
    let clock = crate::clock();
    let rules = Arc::new(Rules(""));
    let reader = Reader::start(
        &mut world.ctx,
        pack(),
        rules,
        clock.clone(),
        crate::staff::trust(),
    )
    .await
    .unwrap();
    let at = |time: &str| clock.set(kit_ids::Instant::parse(time).unwrap());
    assert!(reader.ready());
    at("2026-01-01T00:00:10.001Z");
    assert!(!reader.ready());
    reader.refresh(&mut world.ctx).await.unwrap();
    assert!(reader.ready());
    at("2025-12-31T23:59:59.000Z");
    assert!(!reader.ready());
}

// Verifies: CFG-010, CFG-014.
// Example: CFG-010/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_release_that_fails_at_its_time_returns_whole_to_draft() {
    let (mut world, reader, module) = serving().await;
    let release = put(&mut world, &module, "second", "products", "a", PRODUCT).await;
    let mut more = draft(
        "features",
        "default",
        r#"{"features":{"b":{"on":true,"owner":"ops","setting":true,"requires":["c"]}}}"#,
    );
    more.release_id = Some(release);
    let etag = tag(&world, "second");
    more.etag = Some(kit_contract::Token::parse(&etag).unwrap());
    world.put(&module, more).await.unwrap();
    approve(&world, "second");
    let etag = tag(&world, "second");
    let allowed = admitted::<op::Activate>();
    activate(&module, &mut world.ctx, &allowed, release, &etag, PAST)
        .await
        .unwrap();
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 0);
    assert_eq!(state(&world, "second"), "draft");
    assert!(!reader.refresh(&mut world.ctx).await.unwrap());
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM config.release WHERE snapshot_number IS NOT NULL"),
        "1"
    );
    let told = world
        .db
        .ask("SELECT count(*) FROM config.kit_outbox WHERE kind = 'config.activationFailed.v1'");
    assert_eq!(told, "1");
}

// Verifies: CFG-015.
// Example: CFG-015/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_replaced_base_and_a_second_schedule_are_refused() {
    let (mut world, _, module) = serving().await;
    let one = put(&mut world, &module, "one", "products", "a", PRODUCT).await;
    let two = put(&mut world, &module, "two", "products", "a", PRODUCT).await;
    approve(&world, "one");
    approve(&world, "two");
    let allowed = admitted::<op::Activate>();
    let etag = tag(&world, "one");
    activate(&module, &mut world.ctx, &allowed, one, &etag, PAST)
        .await
        .unwrap();
    let etag = tag(&world, "two");
    let refusal = activate(&module, &mut world.ctx, &allowed, two, &etag, FUTURE).await;
    refused(refusal, "ALREADY_SCHEDULED");
    // By hand it is refused as well.
    world
        .run(false, "UPDATE config.release SET state = 'scheduled', effective_at = now() WHERE title = 'two'")
        .unwrap_err();
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 1);
    let refusal = activate(&module, &mut world.ctx, &allowed, two, &etag, FUTURE).await;
    refused(refusal, "BASE_OUTDATED");
    assert_eq!(state(&world, "one"), "active");
    let listed = module
        .list_versions(
            &mut world.ctx,
            &admitted::<op::ListVersions>(),
            configuration::ListVersionsRequest {
                kind: Some(kit_contract::Code::parse("products").unwrap()),
                name: None,
                state: Some(ConfigState::Active),
                page_size: None,
                page_token: None,
            },
        )
        .await
        .unwrap();
    assert!(
        listed
            .releases
            .iter()
            .any(|r| r.effective_at.is_some() && r.snapshot_number == Some(2))
    );
}

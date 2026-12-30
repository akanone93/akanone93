// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Export, import, comparison, promotion and going back.

use std::sync::Arc;
use std::time::Duration;

use configuration::{
    CompareFilesRequest, ConfigApi, ConfigDifferenceSide, ConfigFile, Configuration, ExportRequest,
    ExportResponse, ImportRequest, LoadError, PromoteRequest, Reader, RollbackRequest, op,
};
use kit_contract::{Base64, Caller, Declared, PersonalText};
use kit_ids::ConfigVersionId;

use crate::release::{PAST, approve, put};
use crate::staff::{Mode, Staff, trust_with};
use crate::{Rules, World, admitted, base64, clock, module_with, pack, serving, serving_in};

const PRODUCT: &str = r#"{"code":"a","names":{"en":"A"}}"#;

fn system<O: Declared>() -> kit_contract::Admitted<O> {
    kit_contract::testing::admitted::<O>(Caller::Staff).unwrap()
}

/// Makes the release `title` active by hand.
async fn act(world: &mut World, module: &Configuration, title: &str) {
    approve(world, title);
    world
        .run(false, &format!("UPDATE config.release SET state = 'scheduled', effective_at = '{PAST}' WHERE title = '{title}'"))
        .unwrap();
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 1);
    module.collect(&mut world.ctx).await.unwrap();
}

async fn export(
    world: &mut World,
    module: &Configuration,
    release: Option<ConfigVersionId>,
) -> ExportResponse {
    let request = ExportRequest {
        release_id: release,
        kinds: Vec::new(),
    };
    module
        .export(&mut world.ctx, &system::<op::Export>(), request)
        .await
        .unwrap()
}

async fn promote(world: &mut World, module: &Configuration, package: Base64) -> String {
    let request = PromoteRequest {
        package,
        reason: PersonalText::new("go".to_owned()),
    };
    let done = module
        .promote(&mut world.ctx, &admitted::<op::Promote>(), request)
        .await;
    match done {
        Ok(answer) => format!(
            "Ok {:?} {:?}",
            answer.release.state, answer.release.source_environment
        ),
        Err(refused) => format!("{refused:?}"),
    }
}

// Verifies: CFG-050, CFG-051.
// Example: CFG-051/a.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_signed_package_of_this_institution_enters_live() {
    let (mut test, _, module) = serving().await;
    let release = put(&mut test, &module, "second", "products", "a", PRODUCT).await;
    act(&mut test, &module, "second").await;
    let package = export(&mut test, &module, Some(release))
        .await
        .package
        .unwrap();
    let (mut live, part, _) = serving_in("live").await;
    // The pack of the tests has no confirmed value, so the live checks run with one that has.
    let confirmed = crate::confirmed();
    let reader = Reader::empty(
        confirmed,
        Arc::new(Rules("")),
        clock(),
        trust_with("live", Duration::ZERO),
    );
    let into = module_with(Arc::new(reader), Staff::new());
    let unconfirmed = Reader::empty(
        crate::pack(),
        Arc::new(Rules("")),
        clock(),
        trust_with("live", Duration::ZERO),
    );
    let unconfirmed = module_with(Arc::new(unconfirmed), Staff::new());
    let answer = promote(&mut live, &unconfirmed, package.clone()).await;
    assert!(answer.contains("WLT-1552"), "{answer}");
    let text = String::from_utf8(decode(package.as_str())).unwrap();
    for (from, to) in [
        (r#"\"en\":\"A\""#, r#"\"en\":\"B\""#),
        ("\"seal\":\"", "\"seal\":\"0"),
    ] {
        assert!(text.contains(from), "{from}");
        let changed = encode(text.replacen(from, to, 1).as_bytes());
        let answer = promote(&mut live, &into, changed).await;
        assert!(answer.contains("PACKAGE_INVALID"), "{answer}");
    }
    // That it was active in `test` is signed, and the seal alone does not carry it.
    let without = |package: &mut serde_json::Value| {
        package.as_object_mut().unwrap().remove("activation");
    };
    let one = |package: &mut serde_json::Value| {
        let signatures = package["activation"]["signatures"].as_array_mut().unwrap();
        signatures.truncate(1);
    };
    let another = |package: &mut serde_json::Value| package["activation"]["number"] = 7.into();
    let changes: [&dyn Fn(&mut serde_json::Value); 3] = [&without, &one, &another];
    for change in changes {
        let answer = promote(&mut live, &into, resealed(&text, change)).await;
        assert!(answer.contains("PACKAGE_INVALID"), "{answer}");
    }
    let answer = promote(&mut test, &module, package.clone()).await;
    assert!(answer.contains("PACKAGE_INVALID"), "into test: {answer}");
    assert_eq!(live.db.ask("SELECT count(*) FROM config.release"), "1");
    let answer = promote(&mut live, &into, package).await;
    assert!(answer.starts_with("Ok Checked"), "{answer}");
    let id = "(SELECT id FROM config.release WHERE source_environment = 'test')";
    assert_eq!(live.db.ask("SELECT count(*) FROM config.approval a JOIN config.release r ON r.id = a.release_id WHERE r.source_environment = 'test'"), "0");
    let edit = format!(
        "INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (uuidv7(), {id}, 'products', 'b', 1, '{{}}', 'stf_01m8qedc00e008000000000019', 'r')"
    );
    live.run(
        false,
        &format!("UPDATE config.release SET state = 'draft' WHERE id = {id}"),
    )
    .unwrap();
    assert!(live.run(true, &edit).unwrap_err().contains("not edited"));
    into.collect(&mut live.ctx).await.unwrap();
    assert_eq!(
        live.db.ask("SELECT count(*) FROM config.activation_change"),
        "0"
    );
    // Signatures given in `test` over this very release do not make it act in `live`.
    live.environment = "test";
    live.activate("");
    let refused = part.refresh(&mut live.ctx).await;
    assert!(
        matches!(
            refused,
            Err(LoadError::Unsigned {
                why: "signatures",
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(part.snapshot().number, 1);
}

/// The package after a change, sealed again as an intruder would.
fn resealed(text: &str, change: &dyn Fn(&mut serde_json::Value)) -> Base64 {
    let mut package: serde_json::Value = serde_json::from_str(text).unwrap();
    package.as_object_mut().unwrap().remove("seal");
    change(&mut package);
    let canonical = configuration::json::canonical(&package);
    let hash = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, canonical.as_bytes());
    let seal: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    package["seal"] = seal.into();
    encode(configuration::json::canonical(&package).as_bytes())
}

// Verifies: CFG-051.
#[tokio::test(flavor = "multi_thread")]
async fn no_package_leaves_before_its_activation_is_signed() {
    let (mut world, reader, _) = serving().await;
    let staff = Staff::new();
    let module = module_with(reader, Arc::clone(&staff));
    let release = put(&mut world, &module, "second", "products", "a", PRODUCT).await;
    approve(&world, "second");
    world
        .run(false, &format!("UPDATE config.release SET state = 'scheduled', effective_at = '{PAST}' WHERE title = 'second'"))
        .unwrap();
    module.activate_due(&mut world.ctx).await.unwrap();
    staff.set(Mode::Wait);
    module.collect(&mut world.ctx).await.unwrap();
    assert!(
        export(&mut world, &module, Some(release))
            .await
            .package
            .is_none()
    );
    staff.set(Mode::Ended);
    module.collect(&mut world.ctx).await.unwrap();
    staff.set(Mode::Sign(vec![(crate::SIGNER_1.to_owned(), b'1')]));
    module.collect(&mut world.ctx).await.unwrap();
    assert!(
        export(&mut world, &module, Some(release))
            .await
            .package
            .is_none()
    );
    let both =
        [crate::SIGNER_1, crate::SIGNER_2].map(|s| (s.to_owned(), s.bytes().last().unwrap()));
    staff.set(Mode::Sign(both.to_vec()));
    module.collect(&mut world.ctx).await.unwrap();
    assert!(
        export(&mut world, &module, Some(release))
            .await
            .package
            .is_some()
    );
}

pub(crate) fn decode(text: &str) -> Vec<u8> {
    const SIGNS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut bits, mut held, mut out) = (0_u32, 0_u32, Vec::new());
    for sign in text.chars().filter(|c| *c != '=') {
        bits = (bits << 6) | u32::try_from(SIGNS.find(sign).unwrap()).unwrap();
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push(u8::try_from((bits >> held) & 255).unwrap());
        }
    }
    out
}

fn encode(bytes: &[u8]) -> Base64 {
    let mut text = String::from_utf8(bytes.to_vec()).unwrap();
    while !text.len().is_multiple_of(3) {
        text.push(' ');
    }
    base64(&text)
}

// Verifies: CFG-054, CFG-055.
#[tokio::test(flavor = "multi_thread")]
async fn files_go_out_and_come_back_the_same_as_drafts() {
    let (mut world, _, module) = serving().await;
    put(&mut world, &module, "second", "products", "a", PRODUCT).await;
    act(&mut world, &module, "second").await;
    let out = export(&mut world, &module, None).await;
    assert_eq!(out.files.len(), 2);
    let mut files: Vec<ConfigFile> = out.files.clone();
    files.retain(|f| f.path.as_str() == "products.a");
    let request = ImportRequest {
        files: files.clone(),
        reason: PersonalText::new("back".to_owned()),
    };
    let allowed = admitted::<op::Import>();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let done: Result<_, crate::Failed> = world
            .ctx
            .transaction(kit_db::Cause::operation("config.Import"), async |tx| {
                let answer = module.import(tx, &allowed, request.clone());
                answer.await.map_err(crate::Failed::Refused)
            })
            .await;
        let answer = done.unwrap();
        assert_eq!(answer.release.state, configuration::ConfigState::Draft);
        ids.push(answer.release.id);
    }
    assert_eq!(ids[0], ids[1], "a repeat makes nothing twice");
    let again = export(&mut world, &module, Some(ids[0])).await;
    assert_eq!(again.files, files);
    let mut given = out.files;
    given.retain(|f| f.path.as_str() == "products.a");
    given[0].content = base64(r#"{"code":"a","names":{"en":"C"}}"#);
    let request = CompareFilesRequest { files: given };
    let found = module
        .compare_files(&mut world.ctx, &system::<op::CompareFiles>(), request)
        .await
        .unwrap();
    let sides: Vec<_> = found
        .differences
        .iter()
        .map(|d| (d.kind.as_str(), d.side))
        .collect();
    assert_eq!(
        sides,
        [
            ("products", ConfigDifferenceSide::Changed),
            ("institution", ConfigDifferenceSide::OnlyActive)
        ]
    );
}

// Verifies: CFG-052, PRL-053.
// Example: CFG-052/a.
#[tokio::test(flavor = "multi_thread")]
async fn going_back_makes_a_new_release_that_acts_after_its_signatures() {
    let (mut world, _, _) = serving().await;
    let reader = Arc::new(
        Reader::start(
            &mut world.ctx,
            pack(),
            Arc::new(Rules("")),
            clock(),
            trust_with("test", Duration::ZERO),
        )
        .await
        .unwrap(),
    );
    let module = module_with(Arc::clone(&reader), Staff::new());
    let good = put(&mut world, &module, "good", "products", "a", PRODUCT).await;
    act(&mut world, &module, "good").await;
    let base = world.db.ask("SELECT encode(uuid_send(v.id), 'hex') FROM config.document_version v JOIN config.release r ON r.id = v.release_id WHERE r.title = 'good'");
    let mut wrong = crate::draft("products", "a", r#"{"code":"a","names":{"en":"Wrong"}}"#);
    wrong.title = Some(PersonalText::new("wrong".to_owned()));
    let base = u128::from_str_radix(&base, 16).unwrap().to_be_bytes();
    wrong.base_version = Some(ConfigVersionId::from_bytes(base).unwrap());
    world.put(&module, wrong).await.unwrap();
    act(&mut world, &module, "wrong").await;
    let request = RollbackRequest {
        release_id: good,
        reason: PersonalText::new("wrong".to_owned()),
    };
    let allowed = admitted::<op::Rollback>();
    let first = module
        .rollback(&mut world.ctx, &allowed, request.clone())
        .await
        .unwrap();
    let repeat = module
        .rollback(&mut world.ctx, &allowed, request)
        .await
        .unwrap();
    assert_eq!(first.release.id, repeat.release.id);
    assert_eq!(module.collect(&mut world.ctx).await.unwrap(), 1);
    assert_eq!(module.activate_due(&mut world.ctx).await.unwrap(), 1);
    assert!(reader.refresh(&mut world.ctx).await.unwrap());
    let snapshot = reader.snapshot();
    let key = ("products".to_owned(), "a".to_owned());
    assert_eq!(snapshot.number, 4);
    assert_eq!(snapshot.documents[&key]["names"]["en"], "A");
}

// Verifies: CFG-076.
#[tokio::test(flavor = "multi_thread")]
async fn an_app_below_the_minimum_changes_nothing() {
    let (mut test, reader, module) = serving().await;
    assert!(reader.require_app(None).is_ok(), "no minimum is set");
    let institution =
        r#"{"legalName":"A","languages":["en"],"values":{"config.minAppVersion":"2.10.0"}}"#;
    let active = "SELECT id FROM config.document_version LIMIT 1";
    let base = u128::from_str_radix(&test.db.ask(active).replace('-', ""), 16).unwrap();
    let mut request = crate::draft("institution", "default", institution);
    request.title = Some(PersonalText::new("second".to_owned()));
    request.base_version = Some(ConfigVersionId::from_bytes(base.to_be_bytes()).unwrap());
    test.put(&module, request).await.unwrap();
    act(&mut test, &module, "second").await;
    reader.refresh(&mut test.ctx).await.unwrap();
    for enough in ["2.10.0", "2.10.1", "3.0.0"] {
        assert!(reader.require_app(Some(enough)).is_ok(), "{enough}");
    }
    for old in [None, Some("2.9.9"), Some("2.9"), Some("new"), Some("")] {
        let refused = reader.require_app(old);
        assert!(
            matches!(refused, Err(configuration::ConfigError::AppUpdateRequired)),
            "{old:?}: {refused:?}"
        );
    }
}

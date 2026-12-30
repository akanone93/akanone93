// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The silent run before signing, the value for one person and the differences of a newer pack.

use std::sync::Arc;

use configuration::values::{Chosen, Pack, PersonValues, Unanswered};
use configuration::{ConfigApi, ConfigLevel, GetEffectiveRequest, Reader, ValidateRequest, op};
use kit_contract::Code;
use kit_db::Cause;
use kit_ids::PartyId;
use serde_json::Value;

use crate::release::put;
use crate::signing::submit;
use crate::staff::{Staff, trust};
use crate::transfer::decode;
use crate::{Failed, PACK, Rules, admitted, clock, module_with, pack, serving};

const PARTY: &str = "pty_01jv000000e00800000000000a";

// Verifies: CFG-031.
#[tokio::test(flavor = "multi_thread")]
async fn rules_are_not_signed_before_their_silent_run() {
    let (mut world, _, module) = serving().await;
    let release = "(SELECT id FROM config.release WHERE title = 'second')";
    let trial = |run: &str, content: &str| {
        format!(
            "INSERT INTO config.trial (kind, content_hash, run, result) \
             VALUES ('risk_rules', sha256('{content}'), '{run}', 'r')"
        )
    };
    world
        .run(false, &format!("INSERT INTO config.release (id, title, reason, created_by) VALUES (uuidv7(), 'second', 'r', 'stf_01m8qedc00e008000000000019'); \
             INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (uuidv7(), {release}, 'risk_rules', 'default', 1, '{{}}', 'stf_01m8qedc00e008000000000019', 'r'); \
             {}; UPDATE config.release SET state = 'checked' WHERE id = {release}", trial("trial", "{}")))
        .unwrap();
    let id = world
        .db
        .ask("SELECT encode(uuid_send(id), 'hex') FROM config.release WHERE title = 'second'");
    let bytes = u128::from_str_radix(&id, 16).unwrap().to_be_bytes();
    let id = kit_ids::ConfigVersionId::from_bytes(bytes).unwrap();
    let answer = submit(&mut world, &module, id).await;
    assert!(answer.contains("WLT-1702"), "{answer}");
    // A silent run of other content is not the silent run of this one.
    world.run(false, &trial("silent", "[]")).unwrap();
    let answer = submit(&mut world, &module, id).await;
    assert!(answer.contains("WLT-1702"), "{answer}");
    assert_eq!(
        world
            .db
            .ask("SELECT count(change_id) FROM config.release WHERE title = 'second'"),
        "0"
    );
    world.run(false, &trial("silent", "{}")).unwrap();
    let answer = submit(&mut world, &module, id).await;
    assert!(answer.starts_with("Ok"), "{answer}");
}

/// What one person has chosen.
struct Own(Option<i64>);

impl PersonValues for Own {
    fn value<'a>(&'a self, _: PartyId, _: &'a str, _: Option<&'a str>) -> Chosen<'a> {
        let found = match self.0 {
            Some(-1) => Err(Unanswered),
            chosen => Ok(chosen.map(Value::from)),
        };
        Box::pin(std::future::ready(found))
    }
}

// Verifies: CFG-020, CFG-021, CFG-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_narrows_and_never_widens_a_value() {
    let (mut world, reader, module) = serving().await;
    let request = |key: &str| GetEffectiveRequest {
        key: Code::parse(key).unwrap(),
        product_code: None,
        party_id: Some(PartyId::parse(PARTY).unwrap()),
    };
    let allowed = admitted::<op::GetEffective>();
    let key = "limits.level1.dayMax";
    let without = module
        .get_effective(&mut world.ctx, &allowed, request(key))
        .await;
    assert!(
        format!("{without:?}").contains("FEATURE_DISABLED"),
        "{without:?}"
    );
    let unknown = module_with(Arc::clone(&reader), Staff::new())
        .with_persons(Arc::new(Own(None)))
        .get_effective(&mut world.ctx, &allowed, request("limits.level1.nothing"))
        .await;
    assert!(format!("{unknown:?}").contains("WLT-1568"), "{unknown:?}");
    let cases = [
        (Some(30_000), "30000", ConfigLevel::Customer, 3),
        (Some(45_000), "40000", ConfigLevel::Institution, 3),
        (None, "40000", ConfigLevel::Institution, 2),
    ];
    for (own, value, origin, bounds) in cases {
        let module =
            module_with(Arc::clone(&reader), Staff::new()).with_persons(Arc::new(Own(own)));
        let found = module
            .get_effective(&mut world.ctx, &allowed, request(key))
            .await
            .unwrap();
        assert_eq!(decode(found.value.as_str()), value.as_bytes(), "{own:?}");
        assert_eq!((found.origin, found.bounds.len()), (origin, bounds));
    }
    for (own, code) in [(Some(-1), "WLT-0010"), (Some(-2), "STOPPED_FOR_SAFETY")] {
        let module =
            module_with(Arc::clone(&reader), Staff::new()).with_persons(Arc::new(Own(own)));
        let refused = module
            .get_effective(&mut world.ctx, &allowed, request(key))
            .await;
        assert!(format!("{refused:?}").contains(code), "{refused:?}");
    }
}

// Verifies: CFG-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_pack_shows_what_it_changes_and_no_longer_allows() {
    let (mut world, _, module) = serving().await;
    assert_eq!(module.pack_changes().len(), 0);
    let newer = PACK
        .replace("t.1", "t.2")
        .replace(r#""value":"50000""#, r#""value":"35000""#);
    let newer = Pack::read(newer.as_bytes()).unwrap();
    let reader = Reader::start(&mut world.ctx, newer, Arc::new(Rules("")), clock(), trust())
        .await
        .unwrap()
        .with_previous(&pack());
    let module = module_with(Arc::new(reader), Staff::new());
    let changes = module.pack_changes();
    let [change] = changes.as_slice() else {
        panic!("{}", changes.len());
    };
    assert_eq!(change.key, "limits.level1.dayMax");
    assert_eq!(change.not_allowed, ["institution.default"]);
    let release = put(
        &mut world,
        &module,
        "second",
        "residency",
        "default",
        r#"{"places":{}}"#,
    )
    .await;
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
    let findings = done.unwrap().findings;
    let codes: Vec<_> = findings.iter().map(|f| f.code.as_str()).collect();
    assert!(codes.contains(&"pack_differs"), "{codes:?}");
    assert!(codes.contains(&"pack_disallows"), "{codes:?}");
}

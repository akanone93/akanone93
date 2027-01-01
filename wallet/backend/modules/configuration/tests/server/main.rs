// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Versions, approvals, activation and the snapshot in memory, against PostgreSQL.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    reason = "small fixed numbers, and an overflow stops the test; the values are small and fixed"
)]
#![allow(
    clippy::similar_names,
    clippy::format_collect,
    clippy::duration_suboptimal_units,
    reason = "the names follow the terms of the documents; short test texts are built; durations are written as the documents give them"
)]
#![allow(
    clippy::needless_pass_by_value,
    clippy::single_match_else,
    reason = "helpers take their fixtures whole; the two cases are read side by side"
)]

use std::sync::Arc;

mod institution;
mod life;
mod missing;
mod owner;
mod release;
mod released;
mod signing;
mod staff;
mod switch;
mod transfer;
mod wire;

use configuration::checks::Documents;
use configuration::sign::{Content, Subject};
use configuration::values::Pack;
use configuration::{
    Compile, ConfigApi, ConfigEffect, ConfigError, ConfigState, Configuration, GetVersionRequest,
    LoadError, MIGRATIONS, PutDraftRequest, PutDraftResponse, Reader, Rulebook, ValidateRequest,
    op,
};
use kit_contract::{Admitted, Base64, Caller, Code, Declared, PersonalText, Refusal, testing};
use kit_db::{Cause, Context};
use kit_ids::{ConfigVersionId, FixedClock, SeededRandom};
use kit_money::Instant;
use kit_testdb::TestDb;

const PACK: &str = r#"{"packVersion":"t.1","groups":{"limits":[
 {"key":"limits.level1.dayMax","unit":"count","evidence":"defined","source":{"title":"t","section":"s"},"readOn":"2026-12-01","value":"50000","direction":"max"}]}}"#;
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const CELL: &str = "INSERT INTO config.cell (institution, environment) \
    VALUES ('ins_01m8qedc00e008000000000001', 'test')";
const AUTHOR: &str = "stf_01m8qedc00e008000000000019";
const SIGNER_1: &str = "stf_01m8qedc00e008000000000011";
const SIGNER_2: &str = "stf_01m8qedc00e008000000000012";

struct Rules(&'static str);

impl Compile for Rules {
    fn compile(&self, documents: &Documents) -> Result<Rulebook, String> {
        let broken = documents.contains_key(&("products".to_owned(), self.0.to_owned()));
        if broken {
            Err(self.0.to_owned())
        } else {
            Ok(Rulebook::new())
        }
    }
}

fn admitted<O: Declared>() -> Admitted<O> {
    testing::admitted::<O>(Caller::Staff).unwrap()
}

/// The standard Base64 of a text whose length is a multiple of three after padding with spaces.
fn base64(text: &str) -> Base64 {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(bytes.len().div_ceil(3) * 3, b' ');
    let signs: String = bytes
        .chunks(3)
        .flat_map(|c| {
            let n = u32::from_be_bytes([0, c[0], c[1], c[2]]);
            [18, 12, 6, 0].map(|s| char::from(SIGNS[((n >> s) & 63) as usize]))
        })
        .collect();
    Base64::parse(&signs).unwrap()
}

fn draft(kind: &str, name: &str, content: &str) -> PutDraftRequest {
    PutDraftRequest {
        version_id: None,
        etag: None,
        release_id: None,
        kind: Code::parse(kind).unwrap(),
        name: Code::parse(name).unwrap(),
        schema_version: 1,
        content: base64(content),
        base_version: None,
        title: None,
        reason: PersonalText::new("a reason".to_owned()),
    }
}

struct World {
    db: TestDb,
    ctx: Context,
    environment: &'static str,
}

impl World {
    async fn new() -> Self {
        Self::in_environment("test").await
    }

    async fn in_environment(environment: &'static str) -> Self {
        let db = TestDb::new(MIGRATIONS).await;
        let ctx = db.context("staff", "stf_01m8qedc00e008000000000019");
        let cell = CELL.replace("'test'", &format!("'{environment}'"));
        db.psql("postgres", &["BEGIN", CAUSE, &cell, "COMMIT"])
            .unwrap();
        Self {
            db,
            ctx,
            environment,
        }
    }

    /// One transaction as the module, or as the owner of the database.
    fn run(&self, role: bool, statements: &str) -> Result<String, String> {
        let (user, set) = if role {
            ("staff", "SET LOCAL ROLE config_write")
        } else {
            ("postgres", "SELECT 1")
        };
        self.db
            .psql(user, &["BEGIN", CAUSE, set, statements, "COMMIT"])
    }

    /// Two other persons approve, and the release becomes active.
    fn activate(&self, release: &str) {
        let id = format!("(SELECT id FROM config.release WHERE title = '{release}')");
        self.run(
            false,
            &format!(
                "UPDATE config.release SET state = 'checked' WHERE id = {id} AND state = 'draft'"
            ),
        )
        .unwrap();
        for signer in [SIGNER_1, SIGNER_2] {
            self.approve(release, signer).unwrap();
        }
        for state in ["approved", "scheduled", "active"] {
            self.run(false, &format!("UPDATE config.release SET state = '{state}', effective_at = now() WHERE id = {id}")).unwrap();
        }
    }

    /// Opens a change for a release by hand, if it has none, and signs it as this person.
    fn approve(&self, release: &str, signer: &str) -> Result<String, String> {
        let of = format!("title = '{release}'");
        self.run(false, &format!("UPDATE config.release SET effect = 'loosens', change_id = coalesce(change_id, uuidv7()), not_before = '{NOW}' WHERE {of} AND change_id IS NULL"))?;
        let found = self.db.ask(&format!(
            "SELECT encode(uuid_send(id), 'hex') || ' ' || encode(config.digest(id), 'hex') || ' ' || \
             to_char(not_before AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"') || ' ' || effect \
             FROM config.release WHERE {of}"
        ));
        let mut parts = found.split(' ');
        let id = u128::from_str_radix(parts.next().unwrap(), 16).unwrap();
        let content = Content {
            release: ConfigVersionId::from_bytes(id.to_be_bytes())
                .unwrap()
                .to_string(),
            digest: parts.next().unwrap().to_owned(),
            not_before: kit_ids::Instant::parse(parts.next().unwrap()).unwrap(),
            effect: match parts.next().unwrap() {
                "tightens" => ConfigEffect::Tightens,
                "neutral" => ConfigEffect::Neutral,
                _ => ConfigEffect::Loosens,
            },
        };
        let signed = staff::sign(
            &Subject::Release(content),
            self.environment,
            signer,
            signer.bytes().last().unwrap(),
        );
        let bytes: String = signed.bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.run(false, &format!("INSERT INTO config.approval (release_id, change_id, digest, signer, key_id, signature, signed_at) SELECT id, change_id, config.digest(id), '{signer}', 'key1', '\\x{bytes}', '{NOW}' FROM config.release WHERE {of}"))
    }

    async fn put(
        &mut self,
        module: &Configuration,
        request: PutDraftRequest,
    ) -> Result<PutDraftResponse, Refusal<ConfigError>> {
        let cause = Cause::operation("config.PutDraft");
        let done: Result<_, Failed> = self
            .ctx
            .transaction(cause, async |tx| {
                let allowed = admitted::<op::PutDraft>();
                let answer = module.put_draft(tx, &allowed, request.clone());
                answer.await.map_err(Failed::Refused)
            })
            .await;
        done.map_err(|failed| match failed {
            Failed::Refused(refusal) => refusal,
            Failed::Database(error) => panic!("{error}"),
        })
    }
}

#[derive(Debug)]
enum Failed {
    Refused(Refusal<ConfigError>),
    Database(kit_db::DbError),
}

impl From<kit_db::DbError> for Failed {
    fn from(error: kit_db::DbError) -> Self {
        Self::Database(error)
    }
}

const NOW: &str = "2026-01-01T00:00:00.000Z";

fn clock() -> Arc<FixedClock> {
    Arc::new(FixedClock::new(Instant::parse(NOW).unwrap()))
}

fn module(reader: Arc<Reader>) -> Configuration {
    module_with(reader, staff::Staff::new())
}

fn module_with(reader: Arc<Reader>, staff: Arc<staff::Staff>) -> Configuration {
    static SEED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seed = SEED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    Configuration::new(reader, clock(), Arc::new(SeededRandom::new(seed)), staff)
}

fn pack() -> Pack {
    Pack::read(PACK.as_bytes()).unwrap()
}

/// The same pack with its value confirmed by a person.
fn confirmed() -> Pack {
    let text = PACK.replace(
        r#""direction":"max""#,
        r#""direction":"max","verifiedBy":"legal","verifiedOn":"2026-01-01""#,
    );
    Pack::read(text.as_bytes()).unwrap()
}

const INSTITUTION: &str =
    r#"{"legalName":"A","languages":["en"],"values":{"limits.level1.dayMax":40000}}"#;

/// A database whose first release is active, with the module over it.
async fn serving() -> (World, Arc<Reader>, Configuration) {
    serving_in("test").await
}

async fn serving_in(environment: &'static str) -> (World, Arc<Reader>, Configuration) {
    serving_with(environment, pack()).await
}

async fn serving_with(
    environment: &'static str,
    pack: configuration::values::Pack,
) -> (World, Arc<Reader>, Configuration) {
    let world = World::in_environment(environment).await;
    world
        .run(false, "INSERT INTO config.release (id, title, reason, created_by) VALUES ('00000000-0000-7000-8000-000000000001', 'first', 'r', 'stf_01m8qedc00e008000000000019')")
        .unwrap();
    world
        .run(false, &format!("INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (uuidv7(), '00000000-0000-7000-8000-000000000001', 'institution', 'default', 1, convert_to('{INSTITUTION}', 'UTF8'), 'stf_01m8qedc00e008000000000019', 'r')"))
        .unwrap();
    world.activate("first");
    let mut ctx = world.db.context("staff", "stf_01m8qedc00e008000000000019");
    let reader = Arc::new(
        Reader::start(
            &mut ctx,
            pack,
            Arc::new(Rules("broken")),
            clock(),
            staff::trust_with(environment, std::time::Duration::ZERO),
        )
        .await
        .unwrap(),
    );
    let module = module(Arc::clone(&reader));
    (world, reader, module)
}

// Verifies: CFG-112.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_snapshot_nothing_serves() {
    let mut world = World::new().await;
    let started = Reader::start(
        &mut world.ctx,
        pack(),
        Arc::new(Rules("")),
        clock(),
        staff::trust(),
    )
    .await;
    assert!(matches!(started, Err(LoadError::Missing)));
}

// Verifies: CFG-002, CFG-004, CFG-005, CFG-021.
// Example: CFG-004/a, CFG-021/a.
#[tokio::test(flavor = "multi_thread")]
async fn drafts_are_checked_stored_and_never_changed() {
    let (mut world, _, module) = serving().await;
    // Put together at run time, so that no file holds a text that looks like a key.
    let key = ["sk", "live", &"Abcdefgh12345678".repeat(2)].join("_");
    let secret = format!(r#"{{"places":{{"{key}":[]}}}}"#);
    let refused = world
        .put(&module, draft("residency", "default", &secret))
        .await;
    assert!(matches!(
        refused,
        Err(Refusal::Module(ConfigError::SecretInDocument))
    ));
    let high = r#"{"legalName":"A","languages":["en"],"values":{"limits.level1.dayMax":60000}}"#;
    let refused = world
        .put(&module, draft("institution", "default", high))
        .await;
    let Err(Refusal::Module(ConfigError::BoundViolated { value, bound })) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!((value.as_str(), bound.as_str()), ("60_000", "50_000"));
    let unknown = world
        .put(
            &module,
            draft("residency", "default", r#"{"places":{},"x":1}"#),
        )
        .await;
    assert!(matches!(
        unknown,
        Err(Refusal::Module(ConfigError::DocumentInvalid { .. }))
    ));
    assert_eq!(world.db.ask("SELECT count(*) FROM config.release"), "1");
    assert_eq!(world.db.ask("SELECT count(*) FROM config.document_version WHERE position('sk_live'::bytea IN content) > 0"), "0");

    let first = world
        .put(
            &module,
            draft("residency", "default", r#"{ "places": {"abc": []} }"#),
        )
        .await
        .unwrap();
    let mut change = draft("residency", "default", r#"{"places":{"a":["b"]}}"#);
    change.version_id = Some(first.version.id);
    let without_tag = world.put(&module, change.clone()).await;
    assert!(matches!(without_tag, Err(Refusal::Passed(_))));
    change.etag = Some(first.release.etag.clone());
    let second = world.put(&module, change).await.unwrap();
    assert_eq!((first.version.number, second.version.number), (1, 2));
    assert_eq!(second.release.version_ids, [second.version.id]);

    let request = GetVersionRequest {
        id: first.version.id,
    };
    let read = module
        .get_version(&mut world.ctx, &admitted::<op::GetVersion>(), request)
        .await
        .unwrap();
    assert_eq!(
        read.document.unwrap().content,
        base64(r#"{"places":{"abc":[]}}"#)
    );
    assert_eq!(
        world.db.ask(
            "SELECT count(*) FROM config.document_version WHERE content_hash <> sha256(content)"
        ),
        "0"
    );
    for change in [
        "UPDATE config.document_version SET content = '{}'",
        "DELETE FROM config.document_version",
    ] {
        assert!(
            world
                .run(true, change)
                .unwrap_err()
                .contains("permission denied")
        );
        assert!(world.run(false, change).is_err(), "the owner: {change}");
    }
}

// Verifies: CFG-002, CFG-040, CFG-017.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_cannot_approve_and_an_author_cannot() {
    let (mut world, _, module) = serving().await;
    let mut request = draft("residency", "default", r#"{"places":{}}"#);
    request.title = Some(PersonalText::new("second".to_owned()));
    let put = world.put(&module, request).await.unwrap();
    let id = "(SELECT id FROM config.release WHERE title = 'second')";
    let by_module = |statement: &str| world.run(true, statement).unwrap_err();
    by_module(&format!(
        "INSERT INTO config.approval (release_id, digest, signer) VALUES ({id}, config.digest({id}), '{SIGNER_1}')"
    ));
    world
        .run(
            true,
            &format!("UPDATE config.release SET state = 'checked' WHERE id = {id}"),
        )
        .unwrap();
    for state in ["approved", "scheduled", "active"] {
        let refused = world.run(
            true,
            &format!("UPDATE config.release SET state = '{state}' WHERE id = {id}"),
        );
        assert!(refused.is_err(), "{state}");
    }
    // Content cannot join a release that is checked.
    let late = world.run(true, &format!("INSERT INTO config.document_version (id, release_id, kind, name, schema_version, content, created_by, reason) VALUES (gen_random_uuid(), {id}, 'residency', 'other', 1, '{{}}', '{SIGNER_1}', 'r')"));
    assert!(late.unwrap_err().contains("no draft"));
    let author = put.version.created_by.to_string();
    assert!(
        world
            .approve("second", &author)
            .unwrap_err()
            .contains("author")
    );
    world.approve("second", SIGNER_1).unwrap();
    let alone = world.run(
        false,
        &format!("UPDATE config.release SET state = 'approved' WHERE id = {id}"),
    );
    assert!(alone.unwrap_err().contains("two approvals"));
    world.approve("second", SIGNER_2).unwrap();
    for state in ["approved", "scheduled"] {
        world.run(false, &format!("UPDATE config.release SET state = '{state}', effective_at = now() WHERE id = {id}")).unwrap();
    }
    // Two activations at once: one takes effect.
    let activate = "UPDATE config.release SET state = 'active' WHERE title = 'second' AND state = 'scheduled' RETURNING 'won'";
    let results = std::thread::scope(|scope| {
        let both = [(); 2].map(|()| scope.spawn(|| world.run(false, activate)));
        both.map(|one| one.join().unwrap())
    });
    let won = results
        .iter()
        .filter(|r| r.as_ref().is_ok_and(|t| t.contains("won")))
        .count();
    assert_eq!(won, 1, "{results:?}");
    assert_eq!(
        world
            .db
            .ask("SELECT max(snapshot_number) FROM config.release"),
        "2"
    );
}

// Verifies: CFG-030, CFG-110, CFG-111.
#[tokio::test(flavor = "multi_thread")]
async fn validation_marks_checked_and_the_reader_takes_only_usable_snapshots() {
    let (mut world, reader, module) = serving().await;
    let mut request = draft(
        "products",
        "broken",
        r#"{"code":"broken","names":{"en":"B"}}"#,
    );
    request.title = Some(PersonalText::new("second".to_owned()));
    let put = world.put(&module, request).await.unwrap();
    let validate = ValidateRequest {
        release_id: put.release.id,
    };
    let done: Result<_, Failed> = world
        .ctx
        .transaction(Cause::operation("config.Validate"), async |tx| {
            let allowed = admitted::<op::Validate>();
            let answer = module.validate(tx, &allowed, validate.clone());
            answer.await.map_err(Failed::Refused)
        })
        .await;
    let answer = done.unwrap();
    assert_eq!(answer.release.state, ConfigState::Checked);
    assert_eq!(answer.products.len(), 1);
    // The pack value has not been confirmed by a person, so it is only to be looked at.
    let warnings: Vec<_> = answer.findings.iter().map(|f| f.code.as_str()).collect();
    assert_eq!(warnings, ["unverified"]);

    let held = reader.snapshot();
    assert!(!reader.refresh(&mut world.ctx).await.unwrap());
    world.activate("second");
    // The snapshot holds a document that this program cannot use.
    let refused = reader.refresh(&mut world.ctx).await;
    assert!(
        matches!(refused, Err(LoadError::Invalid { .. })),
        "{refused:?}"
    );
    assert_eq!(reader.snapshot().number, 1);
    assert_eq!(held.number, 1);
    let other = Reader::start(
        &mut world.ctx,
        pack(),
        Arc::new(Rules("")),
        clock(),
        staff::trust(),
    )
    .await
    .unwrap();
    assert_eq!(other.snapshot().number, 2);
    let day = other
        .effective("limits.level1.dayMax", None, "2027-01-01")
        .unwrap();
    assert_eq!(day.value, configuration::values::Setting::Number(40_000));
}

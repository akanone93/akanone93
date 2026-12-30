// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `identity` asks of the programs outside, against the real program `people` with the
//! real watch, and against a program that is away.

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::format_collect,
    reason = "a failed step stops the test; the test reads its surroundings and starts programs"
)]

#[path = "../../people/tests/harness/mod.rs"]
mod harness;
#[path = "../src/remote.rs"]
mod remote;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Command;
use std::sync::Arc;

use harness::{CAUSE, Installation, NOW, home};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Module, PersonalText, Reading, Token, Value, Wire};
use kit_ids::{PartyId, SystemClock, SystemRandom};
use kit_program::applied::APPLIED_MIGRATION;
use kit_program::tls::{CertificateSource, FolderSource};
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION, Part};
use kit_testdb::TestDb;
use parties::keys::LocalKeys;
use parties::{ChangePhoneRequest, CreateRequest, Parties, PartyApi, PhoneProofs, op};
use remote::{Addresses, Peers};
use zeroize::Zeroizing;

/// The program `people`, built beside this one.
fn people() -> &'static str {
    let done = Command::new(env!("CARGO"))
        .args(["build", "--quiet", "--offline", "-p", "people-part"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .unwrap();
    assert!(done.success());
    let path: PathBuf = Path::new(env!("CARGO_BIN_EXE_identity")).with_file_name("people");
    path.into_os_string().into_string().unwrap().leak()
}

/// A person, made as the program itself would with the keys of its files.
async fn stored(db: &TestDb) -> String {
    let database = db.open("people", kit_testdb::LIMITS);
    let (clock, random) = (Arc::new(SystemClock), Arc::new(SystemRandom));
    let masters = BTreeMap::from([(1, Zeroizing::new([9; 32]))]);
    let keys = LocalKeys::new(masters, clock.clone(), random.clone(), 60, 60);
    let (keys, settings) = (Arc::new(keys), parties::Settings::default());
    let outbox = Arc::new(parties::EventOutbox);
    let parties = Parties::new(clock, random, keys, &[7; 32], settings, outbox);
    let access = op::Create::OPERATION.access.iter();
    let system = access.into_iter().find(|a| a.caller == Caller::System);
    let call = Ask::by(op::Create::OPERATION, system.unwrap())
        .from_module(Module::Onboarding)
        .call()
        .unwrap();
    let admitted = Admitted::<op::Create>::check(&call).unwrap();
    let body = Value::from_iter([
        ("kind", Value::from("PARTY_KIND_PERSON")),
        ("dateOfBirth", Value::from("1990-01-01")),
        (
            "names",
            Value::from(vec![Value::from_iter([
                ("script", "PARTY_NAME_SCRIPT_LATIN"),
                ("given", "Given"),
                ("family", "Family"),
            ])]),
        ),
    ]);
    let mut ctx = kit_testdb::context(&database, "person");
    ctx.transaction(kit_db::Cause::operation("party.Test"), async |tx| {
        let request = CreateRequest::decode(body.clone(), Reading::REQUEST).unwrap();
        let made = parties.create(tx, &admitted, request).await;

        Ok::<_, kit_db::DbError>(made.map(|made| made.party_id.to_string()).ok())
    })
    .await
    .unwrap()
    .unwrap()
}

/// Stands for the check of the proof of a number.
struct Proven;

impl PhoneProofs for Proven {
    fn proves<'a>(
        &'a self,
        _: PartyId,
        _: &'a str,
        _: &'a Token,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(std::future::ready(true))
    }
}

/// The number of a person, entered as `parties` does it for a module.
async fn enter_number(db: &TestDb, party: &str, number: &str) {
    let database = db.open("people", kit_testdb::LIMITS);
    let (clock, random) = (Arc::new(SystemClock), Arc::new(SystemRandom));
    let masters = BTreeMap::from([(1, Zeroizing::new([9; 32]))]);
    let keys = LocalKeys::new(masters, clock.clone(), random.clone(), 60, 60);
    let settings = parties::Settings::default();
    let keys = Arc::new(keys);
    let outbox = Arc::new(parties::EventOutbox);
    let parties = Parties::new(clock, random, keys, &[7; 32], settings, outbox);
    let parties = parties.with_proofs(Arc::new(Proven));
    let access = op::ChangePhone::OPERATION.access.iter();
    let system = access.into_iter().find(|a| a.caller == Caller::System);
    let call = Ask::by(op::ChangePhone::OPERATION, system.unwrap())
        .from_module(Module::Identity)
        .call()
        .unwrap();
    let admitted = Admitted::<op::ChangePhone>::check(&call).unwrap();
    let body = Value::from_iter([
        ("partyId", party),
        ("newNumber", number),
        ("proof", "test-proof"),
    ]);
    let mut ctx = kit_testdb::context(&database, "person");
    ctx.transaction(kit_db::Cause::operation("party.Test"), async |tx| {
        let request = ChangePhoneRequest::decode(body.clone(), Reading::REQUEST).unwrap();
        let done = parties.change_phone(tx, &admitted, request).await;
        Ok::<_, kit_db::DbError>(done.map(drop).ok())
    })
    .await
    .unwrap()
    .unwrap();
    // A change waits an hour at least, so the test verifies the contact itself, as test data.
    let entered = "INSERT INTO party.contact (id, party_id, type, value, value_hash, state, \
        method, verified_at, is_primary, cause_id) SELECT id, party_id, 'phone', new_value, \
        new_hash, 'verified', 'otp', now(), true, kit.current_cause() FROM party.phone_change";
    let active = "UPDATE party.party SET state = 'active'";
    db.psql("postgres", &["BEGIN", CAUSE, entered, active, "COMMIT"])
        .unwrap();
}

// Verifies: ARC-004, ARC-036, IDN-014, PTY-018.
#[tokio::test(flavor = "multi_thread")]
async fn the_party_of_a_number_comes_from_people_and_from_nobody_else() {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let own = [parties::MIGRATIONS, consent::MIGRATIONS].concat();
    let db = TestDb::new(&kit.into_iter().chain(own).collect::<Vec<_>>()).await;
    for schema in ["party", "consent"] {
        let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
        db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
            .unwrap();
    }
    let installation = Installation::new(&db, Module::Parties, people());
    // Each purpose gets the named members of the answer and no other.
    let rules: String = [
        ("party.FindByValue", "identity.StartSignIn", "matches"),
        ("party.GetMasked", "identity.GetCodeOwner", "party"),
    ]
    .map(|(operation, purpose, members)| format!("{operation} identity {purpose} 1000 {members}\n"))
    .concat();
    let purposes = installation.folder.join("keys/purposes");
    std::fs::write(purposes, format!("instances 1\n{rules}")).unwrap();

    let identity = Part::home(Module::Identity).unwrap();
    let certificate = installation
        .authority
        .issue(&[&home(identity).identity(identity)], NOW);
    let folder = installation.folder.join("identity-client");
    let source: Arc<dyn CertificateSource> = Arc::new(FolderSource::new(
        installation.authority.folder(&folder, &certificate),
    ));
    let peers = |people| {
        let addresses = Addresses {
            people,
            ..Addresses::default()
        };
        Peers::new(&source, home(identity), addresses)
    };
    let number = PersonalText::new("+99900000001".to_owned());
    let person = PartyId::parse("pty_01jv000000e00800000000000j").unwrap();

    // Away, or with no address: no answer, and so no person, state or name.
    for away in [None, Some(harness::free_port())] {
        let peers = peers(away);
        assert_eq!(peers.person_of(&number).await, None);
        assert_eq!(peers.pin_state(person).await, None);
        assert_eq!(peers.end_key("abc").await, None);
        assert!(peers.masked_name(person).await.is_none());
    }

    let _watch = watch::start(&db, &installation);
    let _child = installation.start();
    let peers = peers(Some(installation.listen));
    let made = PartyId::parse(&stored(&db).await).unwrap();
    // A number that nobody has.
    assert_eq!(peers.person_of(&number).await, None);
    assert!(peers.masked_name(made).await.is_some());
    // `parties` refuses the change to a call without a person, so the number is entered as the
    // program itself would, and the refusal is shown.
    assert_eq!(peers.change_phone(made, &number, "test-1").await, None);
    enter_number(&db, &made.to_string(), "+99900000001").await;
    assert_eq!(peers.person_of(&number).await, Some(made));
}

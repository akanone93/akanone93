// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The lists of the owners: what a part takes into its copies, and that a person, a person of
//! the staff and a person who acts for a company then pass from the door to a module.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use kit_contract::{Code, EntityRef, Operation};
use kit_flow::Boundaries;
use kit_ids::{PartyId, SystemRandom};
use kit_program::ground::{Ground, Persons, RightsSource};
use kit_program::lists::{Alerted, Copies, PublishFault, Publisher, take_lists};
use kit_record::Journal;
use kit_request::{ListFault, ListItem, ListKeys, ListOwner, list_bytes, signed_bytes};
use kit_testdb::{LIMITS, TestDb};
use proofs::{
    Algorithm, Channel, Common, Draft, Env, Key, Keys, Object, Role, Session, SignInWay,
    StaffSession, Value, Word as _,
};

use crate::attack::{Cell, SERVER, Sent, now, run};
use crate::passes::{Signer, World, b64, thumbprint, word};
use crate::permits::Vouchers;

const COMPANY: &str = "pty_01jv000000e00800000000000j";
const STAFF: &str = "stf_01jv000000e00800000000000b";

/// The owners with their keys, and the folder into which their lists arrive.
struct Owners {
    identity: Signer,
    staff: Signer,
    staff_token: Signer,
    browser: Signer,
    folder: PathBuf,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn list(world: &World, signer: &Signer, owner: &str, n: u32, at: i64, items: &[String]) -> Vec<u8> {
    let at = proofs::Instant::from_millis(u64::try_from(at).unwrap()).unwrap();
    let mut object = Object::new();
    let texts = [
        ("at", at.write()),
        ("cell", world.cell.to_string()),
        ("env", "test".to_owned()),
        ("n", n.to_string()),
        ("owner", owner.to_owned()),
    ];
    for (name, value) in texts {
        object.put(name, Value::Text(value)).unwrap();
    }
    if !items.is_empty() {
        object.put("items", Value::List(items.to_vec())).unwrap();
    }
    let signature = b64(&signer.sign(&list_bytes(&object.write())));
    object.put("sig", Value::Text(signature)).unwrap();
    object.write().into_bytes()
}

impl Owners {
    fn new(cell: &Cell) -> Self {
        let folder = cell.folder.join("lists");
        drop(std::fs::remove_dir_all(&folder));
        for owner in ["identity", "staff"] {
            std::fs::create_dir_all(folder.join(owner)).unwrap();
        }
        Self {
            identity: Signer::new(),
            staff: Signer::new(),
            staff_token: Signer::new(),
            browser: Signer::new(),
            folder,
        }
    }

    fn copies(&self) -> Copies {
        Copies {
            folder: self.folder.clone(),
            keys: ListKeys {
                identity: Some(self.identity.public()),
                staff: Some(self.staff.public()),
            },
        }
    }

    fn put(&self, owner: &str, file: u32, bytes: &[u8]) {
        std::fs::write(self.folder.join(owner).join(file.to_string()), bytes).unwrap();
    }

    fn tell(&self, world: &World, owner: &str, n: u32, at: i64, items: &[String]) {
        let signer = if owner == "identity" {
            &self.identity
        } else {
            &self.staff
        };
        self.put(owner, n, &list(world, signer, owner, n, at, items));
    }

    /// The first list of each owner: the keys of tokens. No list holds a key of a person.
    fn first(&self, world: &World, at: i64) {
        let of = |name: &str, token: &Signer| [format!("token;{name};{}", hex(&token.public()))];
        let persons = of("token-1", &world.token_key);
        self.tell(world, "identity", 1, at, &persons);
        let staff = of("staff-1", &self.staff_token);
        self.tell(world, "staff", 1, at, &staff);
    }
}

/// `party.CheckRight` for one company.
struct Rights;

impl RightsSource for Rights {
    fn rights<'a>(
        &'a self,
        _: PartyId,
        whom: &'a EntityRef,
        _: &'static Operation,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Code>>> + Send + 'a>> {
        let known = EntityRef::parse(COMPANY).is_ok_and(|company| company == *whom);
        Box::pin(async move { known.then(Vec::new) })
    }
}

fn persons(world: &World) -> Persons {
    Persons {
        setup: world.setup("service/messages"),
        keys: Keys::new(Vec::<Key>::new()).unwrap(),
        rights: Some(Arc::new(Rights)),
    }
}

/// The ground of the job, on the database of the program.
fn job(db: &TestDb, stop: Arc<crate::attack::Stop>) -> Ground<Vouchers> {
    Ground {
        module: Vouchers,
        database: db.open("message", LIMITS),
        journal: Journal::new("service", [7; 16], kit_db::Digest::new([9; 32])).unwrap(),
        boundaries: kit_flow::Boundaries::watched(stop),
        persons: None,
    }
}

async fn take(cell: &Cell, owners: &Owners, alerted: &mut Alerted) {
    let ground = job(&cell.db, Arc::default());
    let home = cell.home(SERVER);
    take_lists(&ground, home, &owners.copies(), &SystemRandom, alerted).await;
}

fn numbers(cell: &Cell) -> String {
    cell.db.ask(
        "SELECT coalesce(string_agg(owner || ':' || n, ',' ORDER BY owner), '') \
         FROM permits.kit_copy_list",
    )
}

/// The pass of a company user or of a person of the staff, for the change of the test.
fn pass_of(cell: &Cell, owners: &Owners, staff: bool, whom: &str, nonce: u8) -> String {
    let world = &cell.world;
    let setup = world.setup("service/messages");
    let key = if staff { &owners.browser } else { &world.phone };
    let iat = proofs::Instant::from_millis(u64::try_from(now()).unwrap()).unwrap();
    let audience = format!("spiffe://{}.test/service/messages", world.cell);
    let issuer = if staff {
        &setup.staff_issuer
    } else {
        &setup.identity_issuer
    };
    let common = Common {
        iss: word(issuer),
        aud: vec![word(&audience)],
        cell: word(&world.cell.to_string()),
        env: Env::Test,
        iat,
        exp: proofs::Instant::from_millis(iat.as_millis() + 300_000).unwrap(),
        jti: word("token-jti-2"),
    };
    let token = if staff {
        let body = StaffSession {
            subject: word(STAFF),
            session: word(&world.session.to_string()),
            key: thumbprint(&key.public()),
        };
        let name = word("staff-1");
        let draft = Draft::new::<StaffSession>(Algorithm::Es256, &name, &common, &body).unwrap();
        let signature = owners.staff_token.sign(draft.bytes());
        draft.sign(&signature).unwrap().as_str().to_owned()
    } else {
        let body = Session {
            subject: word(&world.party.to_string()),
            session: word(&world.session.to_string()),
            role: Role::Business,
            acting_for: Some(word(whom)),
            bound_to: word(&b64(thumbprint(&key.public()).as_bytes())),
            channel: Channel::App,
            way: SignInWay::Pin,
            at: iat,
        };
        let draft =
            Draft::new::<Session>(Algorithm::Es256, &word("token-1"), &common, &body).unwrap();
        let signature = world.token_key.sign(draft.bytes());
        draft.sign(&signature).unwrap().as_str().to_owned()
    };
    let content = b64(proofs::Hash::of(crate::attack::BODY.as_bytes()).as_bytes());
    let (iat, nonce) = (iat.write(), b64(&[nonce; 16]));
    let op = "message.SetPreferences";
    let signed = signed_bytes(&token, op, &content, &iat, &nonce).unwrap();
    let signature = b64(&key.sign(&signed));
    let public = b64(&key.public());
    format!(
        r#"{{"bh":"{content}","iat":"{iat}","key":"{public}","nonce":"{nonce}","op":"{op}","sig":"{signature}","token":"{token}"}}"#
    )
}

/// The status of one change under a key of its own.
async fn change(cell: &Cell, to: &kit_program::client::Target, pass: &str, key: u32) -> u16 {
    let sent = Sent {
        key,
        ..Sent::add(pass)
    };
    cell.send_stale(to, sent).await.unwrap().0
}

fn fresh_lists(cell: &Cell) {
    run(&cell.db, "UPDATE permits.kit_copy_list SET as_of = now()");
}

// Verifies: ARC-087, IDN-054, STF-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_staff_and_a_company_user_pass_from_the_door_to_the_module() {
    let cell = Cell::empty("lists-pass").await;
    let owners = Owners::new(&cell);
    let server = cell.program(1, persons(&cell.world)).await;
    let mut alerted = Alerted::default();
    let person = cell.pass(|_| {});
    assert_eq!(change(&cell, &server, &person, 1).await, 401, "no list");
    owners.first(&cell.world, now());
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(numbers(&cell), "identity:1,staff:1");
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 2).await, 200);
    let staff = pass_of(&cell, &owners, true, "", 100);
    assert_eq!(change(&cell, &server, &staff, 3).await, 200);
    let company = pass_of(&cell, &owners, false, COMPANY, 101);
    assert_eq!(change(&cell, &server, &company, 4).await, 200);
    let foreign = "pty_01jv000000e00800000000000g";
    let foreign = pass_of(&cell, &owners, false, foreign, 102);
    assert_eq!(change(&cell, &server, &foreign, 5).await, 403);
    // A second program of another age: its lists are older than their limit.
    let other = Cell::empty("lists-old").await;
    let elsewhere = Owners::new(&other);
    let late = other.program(2, persons(&other.world)).await;
    elsewhere.first(&other.world, now() - 6_000);
    take(&other, &elsewhere, &mut Alerted::default()).await;
    assert_eq!(change(&other, &late, &other.pass(|_| {}), 1).await, 401);
    // Ends: the person and back, then the key, then the session.
    let person = format!("person;{}", cell.world.party);
    owners.tell(&cell.world, "identity", 2, now(), &[person]);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 6).await, 401);
    let back = format!("person_back;{}", cell.world.party);
    owners.tell(&cell.world, "identity", 3, now(), &[back]);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 7).await, 200);
    let print = b64(thumbprint(&cell.world.phone.public()).as_bytes());
    let ended = format!("thumbprint;{print}");
    owners.tell(&cell.world, "identity", 4, now(), &[ended]);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 8).await, 401);
    // The end is in the database: a program that starts again knows it.
    let again = cell.program(3, persons(&cell.world)).await;
    fresh_lists(&cell);
    assert_eq!(change(&cell, &again, &cell.pass(|_| {}), 9).await, 401);
    // Another phone of the same person passes: only the ended key is refused.
    assert_eq!(
        cell.db
            .ask("SELECT count(*) FROM permits.kit_copy_thumbprints"),
        "1"
    );
    fresh_lists(&cell);
    let staff = pass_of(&cell, &owners, true, "", 103);
    assert_eq!(change(&cell, &server, &staff, 10).await, 200);
    let session = format!("session;{}", cell.world.session);
    owners.tell(&cell.world, "staff", 2, now(), &[session]);
    take(&cell, &owners, &mut alerted).await;
    let staff = pass_of(&cell, &owners, true, "", 104);
    assert_eq!(change(&cell, &server, &staff, 11).await, 401);
}

// Verifies: ARC-087, IDN-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_that_is_wrong_changes_nothing_and_alerts_once() {
    let cell = Cell::empty("lists-wrong").await;
    let owners = Owners::new(&cell);
    let world = &cell.world;
    let mut alerted = Alerted::default();
    owners.first(world, now());
    take(&cell, &owners, &mut alerted).await;
    let signals = || cell.records("signal").parse::<u32>().unwrap();
    assert_eq!(signals(), 0);
    let end = vec![format!("session;{}", world.session)];
    let person = vec![format!("person;{}", world.party)];
    let other = World::other_cell();
    let elsewhere = {
        let mut moved = World::new();
        moved.cell = other;
        moved
    };
    let next = |signer: &Signer, owner: &str, n, at, items: &[String]| {
        list(world, signer, owner, n, at, items)
    };
    let wrong = [
        (
            "another signer",
            "identity",
            next(&owners.staff, "identity", 2, now(), &end),
        ),
        (
            "another owner",
            "identity",
            next(&owners.identity, "staff", 2, now(), &end),
        ),
        (
            "another cell",
            "identity",
            list(&elsewhere, &owners.identity, "identity", 2, now(), &end),
        ),
        (
            "older",
            "identity",
            next(&owners.identity, "identity", 1, now(), &end),
        ),
        (
            "goes back",
            "identity",
            next(&owners.identity, "identity", 2, now() - 60_000, &end),
        ),
        (
            "ahead",
            "identity",
            next(&owners.identity, "identity", 2, now() + 60_000, &end),
        ),
        (
            "unknown item",
            "identity",
            next(&owners.identity, "identity", 2, now(), &["all".to_owned()]),
        ),
        (
            "persons by staff",
            "staff",
            next(&owners.staff, "staff", 2, now(), &person),
        ),
    ];
    for (case, owner, bytes) in &wrong {
        let before = signals();
        owners.put(owner, 2, bytes);
        let mut told = Alerted::default();
        take(&cell, &owners, &mut told).await;
        take(&cell, &owners, &mut told).await;
        assert_eq!(numbers(&cell), "identity:1,staff:1", "{case}");
        // What the database refuses alerts by its failure, not by a record of the list.
        let wanted = u32::from(*case != "persons by staff");
        assert_eq!(signals() - before, wanted, "{case}");
        std::fs::remove_file(owners.folder.join(owner).join("2")).unwrap();
    }
    // A gap: nothing is taken until the missing list is there.
    let before = signals();
    let at = now();
    owners.tell(world, "identity", 3, at, &end);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(
        (numbers(&cell).as_str(), signals() - before),
        ("identity:1,staff:1", 1)
    );
    owners.tell(world, "identity", 2, at, &[]);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(numbers(&cell), "identity:3,staff:1");
    // No role of a program writes the copies by itself.
    for statement in [
        "UPDATE permits.kit_copy_list SET n = 1",
        "UPDATE permits.kit_copy_tokens SET ended = false",
        "DELETE FROM permits.kit_copy_ended",
    ] {
        let found = cell
            .db
            .psql("message", &["SET ROLE permits_write", statement]);
        assert!(found.is_err(), "{statement}");
    }
}

// Verifies: ARC-087, IDN-054.
// Example: ARC-087/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_gap_is_fetched_and_an_old_list_or_a_missing_key_refuses() {
    let cell = Cell::empty("lists-gap").await;
    let owners = Owners::new(&cell);
    let world = &cell.world;
    let server = cell.program(1, persons(world)).await;
    let mut alerted = Alerted::default();
    owners.first(world, now());
    take(&cell, &owners, &mut alerted).await;
    let stale = "UPDATE permits.kit_copy_list SET as_of = now() - interval '11 minutes'";
    run(&cell.db, stale);
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 1).await, 401);
    fresh_lists(&cell);
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 2).await, 200);
    let print = b64(thumbprint(&world.phone.public()).as_bytes());
    let end = [format!("thumbprint;{print}")];
    let at = now();
    owners.tell(world, "identity", 3, at, &[]);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(numbers(&cell), "identity:1,staff:1");
    owners.tell(world, "identity", 2, at, &end);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(numbers(&cell), "identity:3,staff:1");
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 3).await, 401);
    // An end is kept for 10 minutes and then goes with the next list.
    let kept = "SELECT count(*) FROM permits.kit_copy_thumbprints";
    run(
        &cell.db,
        "UPDATE permits.kit_copy_thumbprints SET seen = now() - interval '9 minutes'",
    );
    owners.tell(world, "identity", 4, now(), &[]);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(cell.db.ask(kept), "1");
    run(
        &cell.db,
        "UPDATE permits.kit_copy_thumbprints SET seen = now() - interval '11 minutes'",
    );
    owners.tell(world, "identity", 5, now(), &[]);
    take(&cell, &owners, &mut alerted).await;
    assert_eq!(cell.db.ask(kept), "0");
}

// Verifies: ARC-087, IDN-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_published_list_is_the_next_number_and_is_taken() {
    let cell = Cell::empty("lists-publish").await;
    let owners = Owners::new(&cell);
    let world = &cell.world;
    let server = cell.program(1, persons(world)).await;
    let home = cell.home(SERVER);
    let stop = Arc::new(crate::attack::Stop::at("program.Lists", "publish"));
    let watched = kit_flow::Boundaries::watched(stop);
    let mut publisher = Publisher::new(owners.folder.clone(), home, ListOwner::Identity, watched);
    let sign = |bytes: &[u8]| Some(owners.identity.sign(bytes));
    let token = [ListItem::Token(
        "token-1".to_owned(),
        world.token_key.public(),
    )];
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        publisher.publish(at(now()), &token, &sign)
    }));
    assert!(stopped.is_err());
    assert!(!owners.folder.join("identity/1").exists());
    let mut publisher = Publisher::new(
        owners.folder.clone(),
        home,
        ListOwner::Identity,
        Boundaries::default(),
    );
    assert_eq!(publisher.publish(at(now()), &token, &sign), Ok(1));
    owners.tell(world, "staff", 1, now(), &[]);
    take(&cell, &owners, &mut Alerted::default()).await;
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 1).await, 200);
    // A second instance never writes over a list and goes on after the highest number.
    let mut other = Publisher::new(
        owners.folder.clone(),
        home,
        ListOwner::Identity,
        Boundaries::default(),
    );
    assert_eq!(other.publish(at(now()), &[], &sign), Ok(2));
    assert_eq!(publisher.publish(at(now()), &[], &sign), Ok(3));
    let thumb = ListItem::Thumbprint(thumbprint(&world.phone.public()));
    assert_eq!(publisher.publish(at(now()), &[thumb], &sign), Ok(4));
    let without_a_signer = |_: &[u8]| None;
    assert_eq!(
        publisher.publish(at(now()), &[], &without_a_signer),
        Err(PublishFault::List(ListFault::Signature))
    );
    take(&cell, &owners, &mut Alerted::default()).await;
    assert_eq!(numbers(&cell), "identity:4,staff:1");
    assert_eq!(change(&cell, &server, &cell.pass(|_| {}), 2).await, 401);
}

fn at(millis: i64) -> kit_ids::Instant {
    kit_ids::Instant::from_unix_millis(millis).unwrap()
}

// Verifies: IDN-054, ARC-021.
#[tokio::test(flavor = "multi_thread")]
async fn a_job_that_stops_between_check_and_write_leaves_nothing_and_takes_it_once() {
    let cell = Cell::empty("lists-stop").await;
    let owners = Owners::new(&cell);
    owners.first(&cell.world, now());
    let stop = Arc::new(crate::attack::Stop::at("program.Lists", "take"));
    let ground = job(&cell.db, stop);
    let (home, copies) = (cell.home(SERVER), owners.copies());
    let task = tokio::spawn(async move {
        take_lists(
            &ground,
            home,
            &copies,
            &SystemRandom,
            &mut Alerted::default(),
        )
        .await;
    });
    assert!(task.await.is_err());
    assert_eq!(numbers(&cell), "");
    for _ in 0..2 {
        take(&cell, &owners, &mut Alerted::default()).await;
    }
    assert_eq!(numbers(&cell), "identity:1,staff:1");
    let keys = cell.db.ask("SELECT count(*) FROM permits.kit_copy_tokens");
    assert_eq!(keys, "2");
}

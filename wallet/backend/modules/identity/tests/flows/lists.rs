// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed lists, from the tables of the sign-in to the copy of a part that receives.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use identity::{Publish, SignOutRequest, Storage, op};
use kit_db::Database;
use kit_flow::Boundaries;
use kit_ids::{SessionId, SystemRandom};
use kit_program::ground::Ground;
use kit_program::lists::{Alerted, Copies, Publisher, take_lists};
use kit_record::Journal;
use kit_request::{Home, ListKeys, ListOwner, Part, PassFault, Received, Setup};
use kit_request::{check_with_copies, signed_bytes};
use kit_testdb::TestDb;
use proofs::{Algorithm, Channel, Common, Draft, Env, PersonKey, Role, Session, SignInWay, Word};

use crate::phone::{Phone, trusted};
use crate::sessions::{asked, sign_in};
use crate::world::{CELL, PARTY, PhoneKey, World};

fn url(bytes: &[u8]) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let pool = (0..3).fold(0_u32, |pool, at| {
            (pool << 8) | u32::from(chunk.get(at).copied().unwrap_or(0))
        });
        for at in 0..=chunk.len() {
            let sign = usize::try_from(pool >> (18 - 6 * at) & 63).unwrap();
            out.push(char::from(SIGNS[sign]));
        }
    }
    out
}

fn word<T: Word>(text: &str) -> T {
    T::read(text).unwrap()
}

fn millis() -> u64 {
    let now = kit_ids::Clock::now(&kit_ids::SystemClock);
    u64::try_from(now.unix_millis()).unwrap()
}

fn home() -> Home {
    Home {
        cell: kit_ids::CellId::parse(CELL).unwrap(),
        env: Env::Test,
        part: Part::home(kit_contract::Module::Identity).unwrap(),
    }
}

/// The folder of the lists, the key that signs them and the part that takes them.
struct Lists {
    folder: PathBuf,
    signer: Arc<PhoneKey>,
    ground: Ground<Storage>,
    /// The database of the part that receives.
    received: TestDb,
}

impl Lists {
    async fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("lists-{name}-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&folder));
        std::fs::create_dir_all(folder.join("identity")).unwrap();
        let migrations = [&[kit_request::COPIES_MIGRATION], identity::MIGRATIONS].concat();
        let received = TestDb::new(&migrations).await;
        let ground = Ground {
            module: Storage,
            database: received.open("identity", kit_testdb::LIMITS),
            journal: Journal::new("identity", [7; 16], kit_db::Digest::new([9; 32])).unwrap(),
            boundaries: Boundaries::default(),
            persons: None,
        };
        let signer = Arc::new(PhoneKey::new());
        Self {
            folder,
            signer,
            ground,
            received,
        }
    }

    fn program(&self, world: &World) -> Program {
        let folder = self.folder.clone();
        let publisher = Publisher::new(folder, home(), ListOwner::Identity, Boundaries::default());
        Program {
            database: world.db.open("identity", kit_testdb::LIMITS),
            publisher: Mutex::new(publisher),
            signer: self.signer.clone(),
        }
    }

    async fn take(&self) {
        let copies = Copies {
            folder: self.folder.clone(),
            keys: ListKeys {
                identity: Some(self.signer.public()),
                staff: None,
            },
        };
        let mut alerted = Alerted::default();
        take_lists(&self.ground, home(), &copies, &SystemRandom, &mut alerted).await;
    }

    fn files(&self) -> usize {
        let names = std::fs::read_dir(self.folder.join("identity")).unwrap();
        let numbered = names.filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name.to_str().unwrap().parse::<u64>().is_ok()
        });
        numbered.count()
    }

    fn taken(&self) -> usize {
        let n = "SELECT coalesce(max(n), 0) FROM identity.kit_copy_list";
        self.received.ask(n).parse().unwrap()
    }

    /// One call of this session with a new token and pass, at the receiving part.
    async fn call(
        &self,
        world: &World,
        phone: &Phone,
        session: SessionId,
    ) -> Result<(), PassFault> {
        let home = home();
        let setup = Setup {
            home,
            identity_issuer: "identity".to_owned(),
            staff_issuer: "staff".to_owned(),
            tolerance: Duration::from_secs(5),
        };
        let iat = proofs::Instant::from_millis(millis()).unwrap();
        let key = PersonKey::new(&phone.phone_key.public()).unwrap();
        let common = Common {
            iss: word("identity"),
            aud: vec![word(&home.identity(home.part))],
            cell: word(CELL),
            env: Env::Test,
            iat,
            exp: proofs::Instant::from_millis(iat.as_millis() + 300_000).unwrap(),
            jti: word("token-jti-1"),
        };
        let body = Session {
            subject: word(PARTY),
            session: word(&session.to_string()),
            role: Role::Customer,
            acting_for: None,
            bound_to: word(&url(key.thumbprint().as_bytes())),
            channel: Channel::App,
            way: SignInWay::Pin,
            at: iat,
        };
        let name = word("token-1");
        let draft = Draft::new::<Session>(Algorithm::Es256, &name, &common, &body).unwrap();
        let signature = world.answers.token_key.get().unwrap().sign(draft.bytes());
        let token = draft.sign(&signature).unwrap().as_str().to_owned();
        let content = url(proofs::Hash::of(b"{}").as_bytes());
        let (iat, nonce, op) = (iat.write(), url(&[3; 16]), "identity.SignOut");
        let bytes = signed_bytes(&token, op, &content, &iat, &nonce).unwrap();
        let signature = url(&phone.phone_key.sign(&bytes));
        let shown = url(&phone.phone_key.public());
        let pass = format!(
            r#"{{"bh":"{content}","iat":"{iat}","key":"{shown}","nonce":"{nonce}","op":"{op}","sig":"{signature}","token":"{token}"}}"#
        );
        let mut operations = identity::OPERATIONS.iter();
        let operation = operations.find(|o| o.full_name == op).unwrap();
        let received = Received {
            pass: pass.as_bytes(),
            operation,
            content: b"{}",
            edge: Some(kit_contract::Channel::App),
            assertion: None,
        };
        let mut ctx = kit_testdb::context(&self.ground.database, "program");
        let now = kit_ids::Clock::now(&kit_ids::SystemClock);
        let keys = proofs::Keys::new(Vec::new()).unwrap();
        check_with_copies(&setup, &keys, &mut ctx, Storage, &received, now)
            .await
            .map(drop)
    }
}

/// One program that publishes.
struct Program {
    database: Database,
    publisher: Mutex<Publisher>,
    signer: Arc<PhoneKey>,
}

impl Program {
    async fn publish(&self) -> bool {
        let publish: &Publish<'_> = &|at, items| {
            let sign = |bytes: &[u8]| Some(self.signer.sign(bytes));
            let mut publisher = self.publisher.lock().unwrap();
            publisher.publish(at, items, &sign).is_ok()
        };
        let mut context = kit_testdb::context(&self.database, "program");
        identity::publish_list(&mut context, &Boundaries::default(), publish)
            .await
            .unwrap()
    }
}

// Verifies: IDN-054, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_session_is_refused_at_the_next_call() {
    let world = World::new().await;
    let lists = Lists::new("end").await;
    let (one, other) = (lists.program(&world), lists.program(&world));
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    assert_eq!(*world.answers.signer.lock().unwrap(), "token-1");
    assert!(one.publish().await);
    lists.take().await;
    assert_eq!(lists.call(&world, &phone, session).await, Ok(()));

    let admitted = asked::<op::SignOut>(session, PARTY, &phone.phone_key);
    let mut context = world.context();
    let signed_out = world
        .sign_in
        .sign_out(&mut context, &admitted, SignOutRequest {})
        .await;
    assert!(signed_out.is_ok());
    assert!(other.publish().await);
    lists.take().await;
    assert_eq!(
        lists.call(&world, &phone, session).await,
        Err(PassFault::Session)
    );

    // Two programs at once: numbers without a gap, no time that goes back.
    for _ in 0..8 {
        let (a, b) = tokio::join!(one.publish(), other.publish());
        assert!(a && b);
    }
    lists.take().await;
    assert_eq!((lists.files(), lists.taken()), (18, 18));
}

// Verifies: IDN-054, ARC-021.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_publisher_and_a_clock_that_goes_back_leave_no_gap() {
    let world = World::new().await;
    let lists = Lists::new("stopped").await;
    let program = lists.program(&world);
    assert!(program.publish().await);

    // Killed while it signs: no list, and the next has the next number.
    let database = world.db.open("identity", kit_testdb::LIMITS);
    let killed = tokio::spawn(async move {
        let mut context = kit_testdb::context(&database, "program");
        let publish: &Publish<'_> = &|_, _| panic!("killed");
        drop(identity::publish_list(&mut context, &Boundaries::default(), publish).await);
    });
    assert!(killed.await.is_err());
    assert_eq!(lists.files(), 1);
    assert!(program.publish().await);
    lists.take().await;
    assert_eq!(lists.taken(), 2);

    // A clock a little behind the last time repeats that time; far behind, nothing is told.
    let ahead = |by: &str| {
        format!(
            "UPDATE identity.list_state SET at = date_trunc('milliseconds', now() + interval '{by}')"
        )
    };
    world.write(&ahead("500 milliseconds"));
    assert!(program.publish().await);
    lists.take().await;
    assert_eq!(lists.taken(), 3);
    world.write(&ahead("1 hour"));
    assert!(!program.publish().await);
    assert_eq!(lists.files(), 3);
    for wrong in [
        ahead("0 seconds"),
        "UPDATE identity.list_state SET told_position = '0'".to_owned(),
    ] {
        assert!(world.attempt(&wrong).is_err(), "{wrong}");
    }
}

// Verifies: IDN-054, IDN-039.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_person_is_refused_until_the_block_is_lifted() {
    let world = World::new().await;
    let lists = Lists::new("person").await;
    let program = lists.program(&world);
    let phone = trusted(&world);
    let session = SessionId::parse("ses_01jv000000e00800000000000d").unwrap();
    assert!(program.publish().await);
    lists.take().await;
    assert_eq!(lists.call(&world, &phone, session).await, Ok(()));
    let blocked = "state = 'blocked', blocked_by = 'staff', reason = 'fraud'";
    let open = "state = 'open', blocked_by = NULL, reason = NULL";
    for (state, expected) in [(blocked, Err(PassFault::Session)), (open, Ok(()))] {
        world.write(&format!("UPDATE identity.access SET {state}"));
        assert!(program.publish().await);
        lists.take().await;
        assert_eq!(
            lists.call(&world, &phone, session).await,
            expected,
            "{state}"
        );
    }
}

/// Lets a key look as if it were listed this long ago; no role of a program can do that.
fn age(world: &World, name: &str, days: u32) {
    let _ = world.db.ask(&format!(
        "ALTER TABLE identity.token_key DISABLE TRIGGER USER; \
         UPDATE identity.token_key SET listed_at = now() - interval '{days} days' \
         WHERE name = '{name}'; ALTER TABLE identity.token_key ENABLE ALWAYS TRIGGER guard"
    ));
}

// Verifies: IDN-051.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_key_signs_only_after_every_part_has_known_it() {
    let world = World::new().await;
    let none = Boundaries::default();
    let mut context = world.context();
    let lists = Lists::new("keys").await;
    let program = lists.program(&world);
    let second = PhoneKey::new().public();
    let added = identity::add_token_key(&mut context, &none, "token-2", &second).await;
    assert!(added.is_ok());
    let other = PhoneKey::new().public();
    let again = identity::add_token_key(&mut context, &none, "token-2", &other).await;
    assert!(again.is_err(), "a name keeps its key");
    let phone = trusted(&world);
    let signer = || world.answers.signer.lock().unwrap().clone();
    // Not yet told, then told for too short a time.
    let session = sign_in(&world, &phone).await;
    assert_eq!(signer(), "token-1");
    assert!(program.publish().await);
    sign_in(&world, &phone).await;
    assert_eq!(signer(), "token-1");
    let early = "UPDATE identity.token_key SET listed_at = now() - interval '8 days'";
    assert!(world.attempt(early).is_err());
    age(&world, "token-1", 30);
    age(&world, "token-2", 6);
    sign_in(&world, &phone).await;
    assert_eq!(signer(), "token-1");
    age(&world, "token-2", 8);
    sign_in(&world, &phone).await;
    assert_eq!(signer(), "token-2");

    // After a break-in the old key ends at once everywhere.
    lists.take().await;
    assert_eq!(lists.call(&world, &phone, session).await, Ok(()));
    let ended = identity::end_token_key(&mut context, &none, "token-1", true).await;
    assert!(ended.is_ok());
    assert!(program.publish().await);
    lists.take().await;
    assert_eq!(
        lists.call(&world, &phone, session).await,
        Err(PassFault::Token)
    );
}

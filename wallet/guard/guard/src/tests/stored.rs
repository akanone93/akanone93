// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The guard on a real database: two instances at once, a stop of the program, a clock set back,
//! a database that is away, and writing as the role of the program.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use aws_lc_rs::aead::{AES_256_GCM, Aad, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use proofs::{Balance, Cover, Covered, Hash, Instant, Match, Owner, Text, Word as _};

use super::bench::{Peer, Phone, RELEASE, TO, asks, id, noon, party, policy_content, text};
use super::cell::Cell;
use super::database::{Db, pool};
use super::decision::{payment, quote};
use crate::home::Home;
use crate::refusal::GuardError::{
    self, AlreadyUsed, EvidenceInvalid, GuardUnavailable, NotCovered, Stopped,
};
use crate::request::{Evidence, PermitRequest};
use crate::service::{Clock, Guard, Signer};
use crate::store::journal::Pack;

#[derive(Clone)]
pub(super) struct At(pub(super) Arc<AtomicU64>);

impl Clock for At {
    fn now(&self) -> Instant {
        Instant::from_millis(self.0.load(Ordering::SeqCst)).unwrap()
    }
}

/// The test key; without one the key service is away.
pub(super) struct TestKey(Text, Option<Peer>);

impl Signer for TestKey {
    fn key_id(&self) -> &Text {
        &self.0
    }

    fn sign(&self, bytes: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        core::future::ready(self.1.as_ref().map(|peer| peer.sign_bytes(bytes)))
    }

    fn keyed(&self, value: &[u8]) -> impl Future<Output = Option<Hash>> + Send {
        core::future::ready(Some(keyed(value)))
    }

    fn seal(&self, clear: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        core::future::ready(Some(seal(clear)))
    }

    fn open(&self, sealed: &[u8]) -> impl Future<Output = Option<Vec<u8>>> + Send {
        core::future::ready(open(sealed))
    }
}

/// What the key service of the tests does: a keyed hash and an authenticated cipher.
pub(super) fn keyed(value: &[u8]) -> Hash {
    let key = hmac::Key::new(hmac::HMAC_SHA256, &[7; 32]);
    let tag = hmac::sign(&key, value);
    Hash::from(<[u8; 32]>::try_from(tag.as_ref()).unwrap())
}

fn sealing() -> RandomizedNonceKey {
    RandomizedNonceKey::new(&AES_256_GCM, &[9; 32]).unwrap()
}

pub(super) fn seal(clear: &[u8]) -> Vec<u8> {
    let mut bytes = clear.to_vec();
    let nonce = sealing()
        .seal_in_place_append_tag(Aad::empty(), &mut bytes)
        .unwrap();
    [nonce.as_ref().as_slice(), &bytes].concat()
}

pub(super) fn open(sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, rest) = sealed.split_first_chunk::<12>()?;
    let mut bytes = rest.to_vec();
    let nonce = Nonce::assume_unique_for_key(*nonce);
    let clear = sealing().open_in_place(nonce, Aad::empty(), &mut bytes);
    clear.ok().map(|clear| clear.to_vec())
}

/// Says of a row that was put down by hand what the program would have noted.
async fn installed(db: &Db, register: &str, name: &str, proof: &Pack) {
    let note = "SELECT guard.note($1, $2, $3)";
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 3] = [&register, &name, &proof.0];
    db.owner.execute(note, &values).await.unwrap();
}

pub(super) struct World {
    pub(super) cell: Cell,
    pub(super) db: Db,
    pub(super) phone: Phone,
    pub(super) at: At,
}

impl World {
    /// Person 1 with one phone, so much proven money, and no allowance beyond it.
    pub(super) async fn new(available: u64) -> Self {
        let (db, phone) = (Db::new().await, Phone::new(1));
        for (pair, kind) in [(&phone.approval, "approval"), (&phone.device, "phone")] {
            let insert = "INSERT INTO guard.approval_key \
                          (thumbprint, party_id, kind, public_key, added_at) \
                          VALUES ($1, $2, $3, $4, 0)";
            let values: [&(dyn tokio_postgres::types::ToSql + Sync); 4] = [
                &pair.thumbprint().write(),
                &phone.person.write(),
                &kind,
                &pair.public,
            ];
            db.owner.execute(insert, &values).await.unwrap();
            let (thumb, person) = (pair.thumbprint().write(), phone.person.write());
            let proof = Pack::default().number(u64::from(kind == "phone"));
            let name = format!("{thumb} {person} 0");
            installed(&db, "fixture_key", &name, &proof.bytes(&pair.public)).await;
        }
        db.run(&format!(
            "INSERT INTO guard.release (digest, languages) VALUES ('{RELEASE}', '{{en}}')"
        ))
        .await;
        installed(&db, "fixture_release", RELEASE, &Pack::default()).await;
        let mut content = policy_content();
        content.cover_allowance.clear();
        content.cover_wait = 0;
        let written = content.complete().unwrap();
        let digest = proofs::Hash::of(written.as_bytes());
        let insert = "INSERT INTO guard.policy VALUES (1, $1, $2, 0)";
        db.owner
            .execute(insert, &[&written, &digest.as_bytes().as_slice()])
            .await
            .unwrap();
        let proof = Pack::default().text(&written);
        installed(&db, "fixture_policy", "1", &proof).await;
        let cell = Cell::new();
        let at = At(Arc::new(AtomicU64::new(noon().as_millis())));
        let world = Self {
            cell,
            db,
            phone,
            at,
        };
        world.cover(1, available).await;
        world
    }

    pub(super) fn home(&self) -> Home {
        self.cell.home.clone()
    }

    pub(super) fn guard(&self) -> Guard<TestKey, At> {
        let key = TestKey(text("guard-1"), Some(Peer::new("guard", 9)));
        let pool = pool(self.db.port, &self.db.name);
        Guard::new(pool, self.home(), key, self.at.clone())
    }

    pub(super) fn engine(&self) -> String {
        self.cell.home.engine.identity.clone()
    }

    pub(super) fn watch(&self) -> String {
        self.cell.home.watch.identity.clone()
    }

    pub(super) async fn cover(&self, n: u64, available: u64) {
        let body = Cover {
            n,
            permits: 0,
            accounts: vec![Covered {
                account: id("lac", 1),
                owner: Owner::Party(party(1)),
                currency: super::bench::etb(),
                available: Balance::new(available).unwrap(),
                last_line: n,
            }],
        };
        let watch = &self.cell.watch;
        let later = crate::time::after(noon(), crate::time::MINUTE);
        let named = format!("cover-{n}");
        let common = watch.common(&named, noon(), later);
        let statement = watch.sign(&common, &body);
        self.guard()
            .put_cover(&self.watch(), &statement)
            .await
            .unwrap();
    }

    /// The payment with instruction `n`, confirmed for quote `quoted`.
    pub(super) fn request(&self, n: u64, quoted: u64) -> PermitRequest {
        let confirmed = self.phone.confirm(&payment(), &quote(quoted));
        let mut request = asks(
            self.cell.instruction_no(n, |_| ()),
            vec![Evidence::Person(vec![confirmed])],
        );
        request.payee_statement = Some(self.cell.payee(n, TO, "Abebe Bikila", Match::Exact));
        request
    }

    pub(super) async fn ask(&self, request: &PermitRequest) -> Result<String, GuardError> {
        let answer = self.guard().request_permit(&self.engine(), request).await;
        answer.map(|signed| signed.statement)
    }

    pub(super) async fn granted(&self) -> i64 {
        let query = "SELECT count(*) FROM guard.permit WHERE result = 'granted'";
        self.db.count(query).await
    }
}

// Verifies: GRD-004, GRD-022.
#[tokio::test]
async fn the_same_instruction_gets_the_same_signed_permit_once() {
    let world = World::new(1_000_000).await;
    let request = world.request(1, 1);
    let first = world.ask(&request).await.unwrap();
    assert_eq!(world.ask(&request).await.unwrap(), first);
    let got = world
        .guard()
        .get_permit(&world.engine(), &request.instruction)
        .await;
    assert_eq!(got.unwrap().unwrap().statement, first);
    assert_eq!(world.granted().await, 1);
    let records = world.guard().records(&world.watch(), 0, 10).await.unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].n, 1);
    let used = "SELECT count(*) FROM guard.consent_item";
    assert_eq!(world.db.count(used).await, 1);

    // A caller that the table does not name gets nothing.
    let other = world.guard().request_permit(&world.watch(), &request).await;
    assert_eq!(other.unwrap_err(), EvidenceInvalid);
}

// Verifies: GRD-005, GRD-022.
// Example: GRD-005/a
#[tokio::test]
async fn one_confirmation_at_two_instances_gives_one_permit() {
    let world = World::new(1_000_000).await;
    let (one, two) = (world.request(1, 1), world.request(2, 1));
    let (one, two) = tokio::join!(world.ask(&one), world.ask(&two));
    let refused: Vec<_> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(refused, [AlreadyUsed]);
    assert_eq!(world.granted().await, 1);
    let records = world.guard().records(&world.watch(), 0, 10).await.unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[1].prev.as_bytes(), records[0].hash.as_bytes());
}

// Verifies: GRD-020, GRD-021.
#[tokio::test]
async fn the_last_free_amount_goes_to_one_of_two_instances() {
    let world = World::new(50_500).await;
    let (one, two) = (world.request(1, 1), world.request(2, 2));
    let (one, two) = tokio::join!(world.ask(&one), world.ask(&two));
    let refused: Vec<_> = [one, two].into_iter().filter_map(Result::err).collect();
    assert_eq!(refused, [NotCovered]);
    assert_eq!(world.granted().await, 1);
    // The refusal stays, also when money has come.
    world.cover(2, 1_000_000).await;
    let late = world
        .db
        .count("SELECT n FROM guard.permit WHERE result <> 'granted'");
    assert_eq!(late.await, 2);
}

// Verifies: GRD-001, GRD-005.
#[tokio::test]
async fn a_stop_of_the_program_leaves_one_permit_or_none() {
    let world = World::new(1_000_000).await;
    let request = world.request(1, 1);
    let fails = "CREATE FUNCTION guard.stop_here() RETURNS trigger LANGUAGE plpgsql \
                 AS $$ BEGIN RAISE EXCEPTION 'stop'; END $$";
    world.db.run(fails).await;
    // After each statement of the transaction in turn: nothing of it stays.
    for table in [
        "permit",
        "consent",
        "consent_item",
        "statement_used",
        "counter",
    ] {
        world
            .db
            .run(&format!(
                "CREATE TRIGGER zz AFTER INSERT ON guard.{table} \
                 FOR EACH ROW EXECUTE FUNCTION guard.stop_here()"
            ))
            .await;
        assert_eq!(world.ask(&request).await, Err(GuardUnavailable), "{table}");
        assert_eq!(world.granted().await, 0, "{table}");
        world
            .db
            .run(&format!("DROP TRIGGER zz ON guard.{table}"))
            .await;
    }
    // After the commit and before the signature.
    let away = TestKey(text("guard-1"), None);
    let pool = pool(world.db.port, &world.db.name);
    let guard = Guard::new(pool, world.home(), away, world.at.clone());
    let answer = guard.request_permit(&world.engine(), &request).await;
    assert_eq!(answer.unwrap_err(), GuardUnavailable);
    assert_eq!(world.granted().await, 1);
    let signed = world.ask(&request).await.unwrap();
    assert_eq!(world.ask(&request).await.unwrap(), signed);
    assert_eq!(world.granted().await, 1);
}

// Verifies: GRD-001.
#[tokio::test]
async fn a_clock_set_back_and_a_database_away_give_no_permit() {
    let world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let second = world.request(2, 2);
    world.at.0.fetch_sub(500, Ordering::SeqCst);
    assert_eq!(world.ask(&second).await, Err(GuardUnavailable));
    assert_eq!(world.db.count("SELECT count(*) FROM guard.permit").await, 1);

    let key = TestKey(text("guard-1"), Some(Peer::new("guard", 9)));
    let guard = Guard::new(pool(1, "none"), world.home(), key, world.at.clone());
    let answer = guard.request_permit(&world.engine(), &second).await;
    assert_eq!(answer.unwrap_err(), GuardUnavailable);
}

// Verifies: GRD-015.
#[tokio::test]
async fn an_order_of_the_watch_stops_from_the_moment_it_is_stored() {
    let mut world = World::new(1_000_000).await;
    let watch = Peer::second_key("watch", 10);
    let keys = [world.cell.watch.key::<Cover>(), watch.key::<proofs::Stop>()];
    world.cell.home.watch.keys = proofs::Keys::new(keys.into()).unwrap();
    let later = crate::time::after(noon(), crate::time::MINUTE);
    let order = proofs::Stop {
        n: 1,
        action: proofs::StopAction::Restrict(proofs::Restrict {
            restriction: proofs::Restriction::Stop,
            scope: proofs::Scope::Party(party(1)),
            level: None,
        }),
        reason: text("own_stop"),
        until: None,
    };
    let named: proofs::StopId = id("stp", 1);
    let statement = watch.sign(&watch.common(&named.write(), noon(), later), &order);
    let guard = world.guard();
    guard.put_stop(&world.watch(), &statement).await.unwrap();
    assert_eq!(world.ask(&world.request(1, 1)).await, Err(Stopped));
    assert_eq!(world.granted().await, 0);
}

// Verifies: GRD-005, GRD-021, GRD-022.
#[tokio::test]
async fn the_database_refuses_what_the_role_of_the_program_must_not_write() {
    let world = World::new(50_500).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let role = world.db.as_module().await;
    // A further permit, as a copy of the first with these changes.
    let copy = |changes: &str| {
        format!(
            "INSERT INTO guard.permit SELECT (jsonb_populate_record(NULL::guard.permit, \
             to_jsonb(p) || '{{\"id\": \"prm_x\", \"instruction_hash\": \"\\\\x{}\", \
             \"instruction_id\": \"other\", \"request_key\": \"other\", \"statement\": null, \
             \"permit_hash\": null, {changes}}}')).* FROM guard.permit p WHERE p.n = 1",
            "11".repeat(32)
        )
    };
    let refused = [
        "UPDATE guard.permit SET amount = 1".to_owned(),
        "UPDATE guard.permit SET statement = 'another', permit_hash = '\\x00'".to_owned(),
        "DELETE FROM guard.permit".to_owned(),
        "UPDATE guard.consent SET used_count = 0".to_owned(),
        "DELETE FROM guard.consent_item".to_owned(),
        "INSERT INTO guard.consent_item SELECT * FROM guard.consent_item".to_owned(),
        "UPDATE guard.counter SET amount = 0, count = count + 1".to_owned(),
        "UPDATE guard.counter SET amount = most_amount + 1, count = count + 1 \
         WHERE most_amount IS NOT NULL"
            .to_owned(),
        "UPDATE guard.head SET n = 0".to_owned(),
        "UPDATE guard.registers SET version = 0".to_owned(),
        "DELETE FROM guard.stop".to_owned(),
        "INSERT INTO guard.allowance VALUES ('x', 0, 1)".to_owned(),
        "UPDATE guard.cover SET available = 999999999".to_owned(),
        // A second permit of the same movement, and one beyond the proven money.
        copy("\"part\": \"other\""),
        copy("\"amount\": 1, \"charges\": 0"),
    ];
    for statement in refused {
        assert!(role.batch_execute(&statement).await.is_err(), "{statement}");
    }
    assert_eq!(world.granted().await, 1);
    // With money for both, only the second permit of one movement is still refused.
    world.cover(2, 1_000_000).await;
    assert!(role.batch_execute(&copy("\"amount\": 1")).await.is_err());
}

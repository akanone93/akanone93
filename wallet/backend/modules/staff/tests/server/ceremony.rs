// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed list of a key ceremony: who signed it, which number it has and whom it names.

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use kit_contract::{Code, UuidText};
use kit_ids::{Clock as _, StaffId};
use proofs::{
    Algorithm, CellId, Common, Date, Draft, Env, Expected, Instant, Key, Keys, StaffKey, StaffKeys,
    Text, Tolerance, Word,
};
use staff::{Ceremony, EndAssignmentRequest, ListReviewsRequest, StaffApi as _, StaffGroup, op};

use crate::flow::{
    CONSOLE, as_module, assign, assign_request, held, newest, role, row, sign_at, signed_by, waited,
};
use crate::persons::{activate, activation, invitation, invite};
use crate::rights::{renewed_rights, signed_in_with};
use crate::sessions::sign_in;
use crate::world::{ADMIN, Key as SecurityKey, MODEL, PORTAL, Person, World, change};

const ISSUER: &str = "custodians";
const AUDIENCE: &str = "staff";

fn read<W: Word>(text: &str) -> W {
    W::read(text).unwrap()
}

struct Custodians {
    pairs: Vec<Ed25519KeyPair>,
    keys: Keys,
    cell: CellId,
    now: Instant,
}

impl Custodians {
    fn new(world: &World) -> Self {
        let cell: CellId = read(&world.cell().to_string());
        let pairs: Vec<Ed25519KeyPair> = (0..3)
            .map(|_| Ed25519KeyPair::generate().unwrap())
            .collect();
        let keys = pairs.iter().enumerate().map(|(n, pair)| {
            Key::new::<StaffKeys>(
                read(&format!("custodian-{n}")),
                Algorithm::EdDsa,
                read::<Text>(ISSUER),
                cell.clone(),
                Env::Test,
                pair.public_key().as_ref(),
            )
            .unwrap()
        });
        let now = u64::try_from(world.clock.now().unix_millis()).unwrap();
        Self {
            keys: Keys::new(keys.collect()).unwrap(),
            cell,
            now: Instant::from_millis(now).unwrap(),
            pairs,
        }
    }

    /// The list signed by one custodian; made so many seconds ago, good for an hour.
    fn signed(&self, list: &StaffKeys, custodian: usize, age: u64) -> String {
        let made = self.now.as_millis() - age * 1000;
        let common = Common {
            iss: read(ISSUER),
            aud: vec![read(AUDIENCE)],
            cell: self.cell.clone(),
            env: Env::Test,
            iat: Instant::from_millis(made).unwrap(),
            exp: Instant::from_millis(made + 3_600_000).unwrap(),
            jti: read("skl_01m8qedc00e008000000000001"),
        };
        let kid = read(&format!("custodian-{custodian}"));
        let draft = Draft::new(Algorithm::EdDsa, &kid, &common, list).unwrap();
        let signature = self.pairs[custodian].sign(draft.bytes());
        draft.sign(signature.as_ref()).unwrap().as_str().to_owned()
    }

    fn expected(&self) -> Expected<'_> {
        Expected {
            issuer: ISSUER,
            audience: AUDIENCE,
            cell: &self.cell,
            env: Env::Test,
            now: self.now,
            tolerance: Tolerance::default(),
        }
    }

    async fn take(
        &self,
        world: &World,
        (first, second): (&str, &str),
        groups: &[(StaffId, StaffGroup)],
    ) -> Result<usize, String> {
        // The record of the ceremony names the model of every key.
        let models: Vec<(Vec<u8>, String)> = (0..4)
            .flat_map(|n| (0..2).map(move |k| format!("{n}-{k}").into_bytes()))
            .map(|credential| (credential, MODEL.to_owned()))
            .collect();
        let ceremony = Ceremony {
            first,
            second,
            expected: self.expected(),
            custodians: &self.keys,
            groups,
            models: &models,
        };
        let mut context = world.context();
        let taken = world.module.take_ceremony_list(&mut context, ceremony);
        taken
            .await
            .map(|keys| keys.len())
            .map_err(|refusal| format!("{refusal:?}"))
    }
}

fn read_hash(hex: &str) -> proofs::Hash {
    let bytes: Vec<u8> = (0..32)
        .map(|at| u8::from_str_radix(&hex[at * 2..at * 2 + 2], 16).unwrap())
        .collect();
    let bytes: [u8; 32] = bytes.try_into().unwrap();
    proofs::Hash::from(bytes)
}

/// So many persons with so many keys each, in two groups or one.
fn named(
    world: &World,
    persons: usize,
    keys: usize,
    groups: usize,
) -> (Vec<StaffKey>, Vec<(StaffId, StaffGroup)>) {
    let days: (Date, Date) = (read("2026-01-01"), read("2030-01-01"));
    let (mut list, mut held) = (Vec::new(), Vec::new());
    for n in 0..persons {
        let id = StaffId::new(&*world.clock, &world.random);
        let group = [StaffGroup::Cell, StaffGroup::Safety][n % groups];
        held.push((id, group));
        for k in 0..keys {
            let name = format!("{n}-{k}");
            let public = SecurityKey::new(&name).public();
            let person = read(&id.to_string());
            list.push(StaffKey::new(person, name.as_bytes(), &public, days).unwrap());
        }
    }
    (list, held)
}

fn list(n: u64, before: Option<proofs::Hash>, keys: &[StaffKey]) -> StaffKeys {
    StaffKeys {
        n,
        before,
        keys: keys.to_vec(),
    }
}

// Verifies: STF-060, STF-061.
#[tokio::test]
async fn a_list_counts_with_two_custodians_as_the_next_one_and_only_without_administrators() {
    let world = World::new().await;
    let by = Custodians::new(&world);
    let count = "SELECT count(*) FROM staff.ceremony_list";
    // No account is built in.
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.person"), "0");
    let (keys, groups) = named(&world, 4, 2, 2);
    let first = list(1, None, &keys);
    let (one, two) = (by.signed(&first, 0, 0), by.signed(&first, 1, 0));
    // One custodian, also with the statement twice or signed again.
    for pair in [(&one, &one), (&one, &by.signed(&first, 0, 1))] {
        let refused = by.take(&world, (pair.0, pair.1), &groups).await;
        assert!(refused.unwrap_err().contains("KEY_NOT_ACCEPTED"));
    }
    // A list that is over.
    let old = (by.signed(&first, 0, 7200), by.signed(&first, 1, 7200));
    let refused = by.take(&world, (&old.0, &old.1), &groups).await;
    assert!(refused.unwrap_err().contains("KEY_NOT_ACCEPTED"));
    // Three persons, one group, one key.
    for (persons, each, sides, why) in [
        (3, 2, 2, "GROUPS_SEPARATED"),
        (4, 2, 1, "GROUPS_SEPARATED"),
        (4, 1, 2, "TWO_KEYS_NEEDED"),
    ] {
        let (keys, groups) = named(&world, persons, each, sides);
        let body = list(1, None, &keys);
        let signed = (by.signed(&body, 0, 0), by.signed(&body, 1, 0));
        let refused = by.take(&world, (&signed.0, &signed.1), &groups).await;
        assert!(refused.unwrap_err().contains(why), "{why}");
    }
    assert_eq!(world.db.ask(count), "0");
    assert_eq!(by.take(&world, (&one, &two), &groups).await, Ok(8));
    // The same number again, and a number that skips one.
    let again = by.take(&world, (&one, &two), &groups).await;
    assert!(again.unwrap_err().contains("CHANGE_OVER"));
    let hash = proofs::Hash::of(b"another list");
    for number in [2, 3] {
        let body = list(number, Some(hash), &keys);
        let signed = (by.signed(&body, 0, 0), by.signed(&body, 2, 0));
        let refused = by.take(&world, (&signed.0, &signed.1), &groups).await;
        assert!(refused.unwrap_err().contains("CHANGE_OVER"));
    }
    // With two access administrators no list of a ceremony is taken.
    world.person("a");
    world.person("b");
    let before = world
        .db
        .ask("SELECT encode(payload_hash, 'hex') FROM staff.ceremony_list");
    let next = list(2, Some(read_hash(&before)), &keys);
    let signed = (by.signed(&next, 1, 0), by.signed(&next, 2, 0));
    let refused = by.take(&world, (&signed.0, &signed.1), &groups).await;
    assert!(refused.unwrap_err().contains("STAFF_RIGHT_MISSING"));
    world.arrange("UPDATE staff.person SET state = 'suspended'");
    assert_eq!(
        by.take(&world, (&signed.0, &signed.1), &groups).await,
        Ok(8)
    );
    assert_eq!(world.db.ask(count), "2");
}

const ADMINISTER: &str = "wallet.staff.administer";
const RIGHTS: &str = "wallet.staff.rights";

/// Four persons of a list, three of the cell and one of safety, with the keys they hold.
fn four(world: &World, last_day: &str) -> (Vec<Person>, Vec<StaffKey>, Vec<(StaffId, StaffGroup)>) {
    let days: (Date, Date) = (read("2026-01-01"), read(last_day));
    let (mut persons, mut list, mut groups) = (Vec::new(), Vec::new(), Vec::new());
    for n in 0..4 {
        let id = StaffId::new(&*world.clock, &world.random);
        let keys = [0, 1].map(|k| SecurityKey::new(&format!("{n}-{k}")));
        for key in &keys {
            let person = read(&id.to_string());
            list.push(StaffKey::new(person, &key.id, &key.public(), days).unwrap());
        }
        let group = if n == 3 {
            StaffGroup::Safety
        } else {
            StaffGroup::Cell
        };
        groups.push((id, group));
        persons.push(Person { id, keys });
    }
    (persons, list, groups)
}

/// The two permissions of access administration, and whether each counts now.
fn administers(world: &World, person: StaffId) -> [bool; 2] {
    [ADMINISTER, RIGHTS].map(|right| {
        let found = world.db.ask(&format!(
            "SELECT staff.holds('{}', ARRAY['{right}'], NULL, NULL, NULL, NULL)",
            row(person)
        ));
        found == "t"
    })
}

async fn take(
    world: &World,
    by: &Custodians,
    body: &StaffKeys,
    groups: &[(StaffId, StaffGroup)],
) -> Result<usize, String> {
    let signed = (by.signed(body, 0, 0), by.signed(body, 1, 0));
    by.take(world, (&signed.0, &signed.1), groups).await
}

async fn invited(world: &World, a: &Person, b: &Person) -> Result<(), String> {
    let admitted = world.by::<op::InvitePerson>(a.id, Some(b.id));
    let done = change!(world, invite_person, admitted, invitation("refused"));
    done.map(drop).map_err(|failed| format!("{failed:?}"))
}

/// The assignment of the role of access administrators to this person, prepared and applied by
/// two who sign it.
async fn administrator(world: &World, (a, b): (&Person, &Person), person: StaffId) {
    let request = || assign_request(person, "access_admin");
    assign(world, (a, b), request()).await.unwrap();
    signed_by(world, newest(world, "staff.AssignRole"), a, b).await;
    waited(world);
    assign(world, (a, b), request()).await.unwrap();
}

/// The persons and keys stand as the list says them, and nothing else is made.
fn entered_as_listed(world: &World, first: StaffId) {
    // They are entered with what the list says, and no assignment is made for them.
    assert_eq!(
        world.db.ask(
            "SELECT count(*) FROM staff.person WHERE by_ceremony AND state = 'active' \
             AND invited_by IS NULL AND unit = 'unknown'"
        ),
        "4"
    );
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM staff.credential WHERE by_ceremony"),
        "8"
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.assignment"), "0");
    // A person or key enters only in the transaction that takes a list.
    let outside = format!("SELECT staff.ceremony_activate('{}')", row(first));
    assert!(as_module(world, &outside).unwrap().contains("list"));
}

async fn renewal_gives_nothing_back(
    world: &World,
    by: &Custodians,
    (keys, groups): (&[StaffKey], &[(StaffId, StaffGroup)]),
    b: &Person,
) {
    // A next list is still taken with one administrator left; it gives nobody the right again,
    // and its days are those of the keys from then on.
    let before = world
        .db
        .ask("SELECT encode(payload_hash, 'hex') FROM staff.ceremony_list");
    let over: Vec<StaffKey> = keys
        .iter()
        .map(|key| {
            let days = (read("2026-01-01"), read("2026-01-02"));
            let person = read(&key.staff().write());
            StaffKey::new(person, key.credential(), key.public(), days).unwrap()
        })
        .collect();
    let next = list(2, Some(read_hash(&before)), &over);
    assert_eq!(take(world, by, &next, groups).await, Ok(8));
    assert_eq!(administers(world, b.id), [false, false]);
    assert!(sign_in(world, &b.keys[0]).await.is_err());
}

// Verifies: STF-060, STF-061.
#[tokio::test]
async fn the_persons_of_the_ceremony_administer_until_two_persons_have_held_the_right() {
    let world = World::new().await;
    let by = Custodians::new(&world);
    let (persons, keys, groups) = four(&world, "2030-01-01");
    let [a, b, c, d]: &[Person; 4] = persons.as_slice().try_into().unwrap();
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.person"), "0");
    assert_eq!(
        take(&world, &by, &list(1, None, &keys), &groups).await,
        Ok(8)
    );
    entered_as_listed(&world, a.id);

    let session = signed_in_with(&world, a, &[ADMINISTER, RIGHTS]).await;
    for person in [a, b, c, d] {
        assert_eq!(administers(&world, person.id), [true, true]);
        for other in [
            "wallet.staff.view",
            "wallet.staff.clients",
            "wallet.config.edit",
        ] {
            assert!(!held(&world, person.id, other));
        }
    }
    // Any other operation is refused.
    let reviews = world.by::<op::ListReviews>(a.id, None);
    let request = ListReviewsRequest {
        unit: None,
        page_size: None,
        page_token: None,
    };
    let asked = world
        .module
        .list_reviews(&mut world.context(), &reviews, request)
        .await;
    assert!(format!("{:?}", asked.unwrap_err()).contains("STAFF_RIGHT_MISSING"));
    // Somebody who is not on the list has nothing.
    let outsider = world.member("x");
    assert_eq!(administers(&world, outsider.id), [false, false]);
    let refused = invited(&world, a, &outsider).await;
    assert!(refused.unwrap_err().contains("STAFF_RIGHT_MISSING"));

    role(&world, (a, b), "access_admin", &ADMIN).await;
    let fifth = invite(&world, a, b, "e").await;
    let e_keys = [SecurityKey::new("e-1"), SecurityKey::new("e-2")];
    let request = activation(&world, &fifth, &e_keys);
    activate(&world, a, b, request).await.unwrap();

    // One signature alone, the subject as a signer, a stranger as a signer.
    let asked = || assign_request(c.id, "access_admin");
    assign(&world, (a, b), asked()).await.unwrap();
    let id = newest(&world, "staff.AssignRole");
    sign_at(&world, id, (a.id, &a.keys[0], PORTAL))
        .await
        .unwrap();
    waited(&world);
    let alone = assign(&world, (a, b), asked()).await;
    assert!(alone.unwrap_err().contains("SIGNATURE_NEEDED"));
    for signer in [c, &outsider] {
        let refused = sign_at(&world, id, (signer.id, &signer.keys[0], PORTAL)).await;
        assert!(refused.is_err());
    }
    sign_at(&world, id, (b.id, &b.keys[0], CONSOLE))
        .await
        .unwrap();
    waited(&world);
    assign(&world, (a, b), asked()).await.unwrap();

    // One person holds the right: the ceremony still stands in. Once ended, the right does not
    // come back to that person, and the ended assignment still counts.
    assert_eq!(administers(&world, a.id), [true, true]);
    let ended = world.db.ask(&format!(
        "SELECT id FROM staff.assignment WHERE person_id = '{}'",
        row(c.id)
    ));
    let admitted = world.by::<op::EndAssignment>(a.id, None);
    let request = EndAssignmentRequest {
        assignment_id: UuidText::parse(&ended).unwrap(),
        reason_code: Code::parse("task_ended").unwrap(),
    };
    change!(world, end_assignment, admitted, request).unwrap();
    assert_eq!(administers(&world, c.id), [false, false]);
    assert_eq!(administers(&world, a.id), [true, true]);
    assert_eq!(renewed_rights(&world, a, &session).await.len(), 2);

    administrator(&world, (a, b), fifth.id).await;
    for person in [a, b, c, d] {
        assert_eq!(administers(&world, person.id), [false, false]);
    }
    assert_eq!(administers(&world, fifth.id), [true, true]);
    assert_eq!(renewed_rights(&world, a, &session).await.len(), 0);
    let refused = invited(&world, a, b).await;
    assert!(refused.unwrap_err().contains("STAFF_RIGHT_MISSING"));

    renewal_gives_nothing_back(&world, &by, (&keys, &groups), b).await;
}

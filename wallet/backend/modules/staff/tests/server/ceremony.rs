// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signed list of a key ceremony: who signed it, which number it has and whom it names.

use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};
use kit_ids::{Clock as _, StaffId};
use proofs::{
    Algorithm, CellId, Common, Date, Draft, Env, Expected, Instant, Key, Keys, StaffKey, StaffKeys,
    Text, Tolerance, Word,
};
use staff::{Ceremony, StaffGroup};

use crate::world::{Key as SecurityKey, World};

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
        let ceremony = Ceremony {
            first,
            second,
            expected: self.expected(),
            custodians: &self.keys,
            groups,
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

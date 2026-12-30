// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The resolution pack on a real database, read back without any part of the system.

use std::collections::BTreeMap;

use kit_errors::GeneralError;
use kit_ids::BusinessDate;
use wallets::{Fault, PackFile, PackLists, PackSink, Place};

use crate::interface::door;
use crate::safeguarding::{DAY, NEXT, banked, proven, statement};
use crate::world::{World, money};

#[derive(Default)]
struct Pack(BTreeMap<PackFile, Vec<Vec<String>>>);

impl PackSink for Pack {
    fn line(&mut self, file: PackFile, line: &str) -> Result<(), Fault> {
        let line = line.strip_suffix("\r\n").unwrap();
        let line = line.strip_prefix('"').unwrap().strip_suffix('"').unwrap();
        let cells = line.split("\",\"").map(str::to_owned).collect();
        self.0.entry(file).or_default().push(cells);
        Ok(())
    }
}

fn lists() -> PackLists {
    let list = |name: &str| vec![vec![name.to_owned()], vec!["=1+1".to_owned()]];
    PackLists {
        contracts: list("contract"),
        agents: list("agent"),
        suppliers: list("supplier"),
        persons: list("person"),
    }
}

async fn packed(world: &World, lists: &PackLists) -> Result<Pack, Fault> {
    let mut pack = Pack::default();
    let day = BusinessDate::parse(DAY).unwrap();
    let currency = money(0).currency();
    let mut context = world.context();
    let written = world
        .wallets
        .write_pack(&mut context, currency, day, lists, &mut pack);
    written.await.map(|_| pack)
}

fn hundredths(text: &str) -> i64 {
    text.replace('.', "").parse().unwrap()
}

// Verifies: WAL-093.
#[tokio::test(flavor = "multi_thread")]
async fn the_claims_of_the_pack_are_what_the_proof_requires() {
    let banked = banked().await;
    let (a, b) = (banked.a, banked.b);
    let world = &banked.world;
    let party = world.party();
    let second = world.open(&world.main(2, party)).await.unwrap().wallet_id;
    let to = Place::Wallet(second);
    let paid = world.pay("p2p", Place::Wallet(banked.wallet), to, 300, &[]);
    paid.await.unwrap();
    // Money that belongs to customers together, and money that is on its way out.
    let (open, transit) = (
        world.account("2600", None).await,
        world
            .account("2400", Some("xac_01m8qedc00e0080000000000c1"))
            .await,
    );
    let goal = "sav_01m8qedc00e0080000000000d1";
    let saved = world.account("2010", Some(goal)).await;
    crate::safeguarding::book(world, "k0", a, saved, 7).await;
    crate::safeguarding::book(world, "k1", a, open, 40).await;
    crate::safeguarding::book(world, "k2", a, transit, 5).await;
    assert!(matches!(
        packed(world, &lists()).await.map(drop),
        Err(Fault::General(GeneralError::NotFound))
    ));
    world.close_before(NEXT).await;

    let door = door(banked.world);
    let world = &door.world;
    for (account, closing) in [(a, 1052), (b, 0)] {
        let none = serde_json::json!([]);
        statement(&door, account, DAY, 1, 0, closing, none)
            .await
            .unwrap();
    }
    let proof = proven(world, DAY).await.unwrap();
    // A payment of the next day belongs to the next pack.
    let from = Place::Wallet(second);
    let later = world.pay("p2p_back", from, Place::Wallet(banked.wallet), 300, &[]);
    later.await.unwrap();

    let pack = packed(world, &lists()).await.unwrap().0;
    assert_eq!(pack.len(), PackFile::ALL.len());
    let claims = &pack[&PackFile::Claims][1..];
    let sum: i64 = claims.iter().map(|row| hundredths(&row[3])).sum();
    assert_eq!(sum, proof.required.minor_units());
    let of = |who: &str| {
        claims
            .iter()
            .find(|row| row[0] == who)
            .map(|row| row[3].clone())
    };
    assert_eq!(of(&party.to_string()).as_deref(), Some("3.00"));
    assert_eq!(of("together:2600").as_deref(), Some("0.40"));
    assert_eq!(of(goal).as_deref(), Some("0.07"));
    assert_eq!(claims.len(), 4);
    let way = &pack[&PackFile::OnItsWay][1..];
    assert_eq!(way, [["out", "2400", "ETB", "0.05"]]);
    let accounts = &pack[&PackFile::Accounts][1..];
    assert!(
        accounts
            .iter()
            .any(|row| row[0] == a.to_string() && row[4] == "10.52")
    );
    assert_eq!(pack[&PackFile::Proofs][1][3], "covered");
    assert_eq!(pack[&PackFile::Agents][1], ["'=1+1"], "never a formula");
}

// Verifies: WAL-093.
#[tokio::test(flavor = "multi_thread")]
async fn a_pack_without_one_of_its_lists_or_with_another_sum_is_none() {
    let banked = banked().await;
    banked.world.close_before(NEXT).await;
    proven(&banked.world, DAY).await.unwrap();
    let mut lacking = lists();
    lacking.suppliers.clear();
    assert!(matches!(
        packed(&banked.world, &lacking).await.map(drop),
        Err(Fault::General(GeneralError::InvalidRequest { .. }))
    ));
    assert!(
        packed(&banked.world, &lists()).await.is_ok(),
        "also an incomplete day"
    );
    // The balance of one owner no longer fits the proof.
    let changed = "UPDATE ledger.day_balance SET booked_credit = booked_credit + 1
        WHERE account_id IN (SELECT id FROM ledger.account WHERE code = '2000')";
    let by_hand = [
        "ALTER TABLE ledger.day_balance DISABLE TRIGGER ALL",
        changed,
    ];
    banked.world.db.psql("postgres", &by_hand).unwrap();
    assert!(matches!(
        packed(&banked.world, &lists()).await.map(drop),
        Err(Fault::Damaged("pack"))
    ));
}

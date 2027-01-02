// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sources, states and private texts from the real `parties` and `wallets`.

use std::sync::Arc;

use bills::People;
use kit_ids::{PartyId, WalletId};
use payments::{Parties, PaymentSource};
use wallets::NativeWallets;

use crate::customer::Customer;
use crate::world::{World, deadline, etb};

fn people(world: &Arc<World>) -> People {
    let held = Arc::clone(world);
    let booked = Arc::clone(world);
    People {
        parties: world.parties.clone(),
        context: Arc::new(move || Some(held.context(&held.people_db, "payments"))),
        wallets: NativeWallets::new(world.wallets.clone()),
        money: Arc::new(move || Some(booked.context(&booked.engine_db, "payments"))),
        cell: world.cell,
        deadline: Arc::new(deadline),
    }
}

fn wallet(id: WalletId) -> PaymentSource {
    PaymentSource::WalletId(id.to_string().parse().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn only_the_own_wallet_is_a_source_and_a_note_comes_back() {
    let world = World::new(1_000_000).await;
    let alpha = Customer::join(&world, "Alpha", "482916").await;
    let beta = Customer::join(&world, "Beta", "739154").await;
    let world = Arc::new(world);
    let people = people(&world);
    let (a, b) = (alpha.party.to_string(), beta.party.to_string());

    let own = people.source_currency(&a, &wallet(alpha.wallet)).await;
    assert_eq!(own.ok(), Some(Some(etb())));
    let theirs = people.source_currency(&a, &wallet(beta.wallet)).await;
    assert_eq!(theirs.ok(), Some(None));

    assert_eq!(people.active(&a).await.ok(), Some(true));
    let nobody = PartyId::new(&kit_ids::SystemClock, &kit_ids::SystemRandom);
    // An unknown party is never taken as active.
    assert_ne!(people.active(&nobody.to_string()).await.ok(), Some(true));

    let first = people.put_note(&a, "Home", [1; 16]).await.ok().unwrap();
    let second = people.put_note(&b, "Shop", [2; 16]).await.ok().unwrap();
    let unknown = "nte_01jv000000e00800000000000z";
    let texts = people
        .notes(&[&second, unknown, &first])
        .await
        .ok()
        .unwrap();
    assert_eq!(
        texts,
        [Some("Shop".to_owned()), None, Some("Home".to_owned())]
    );

    // What `parties` does not offer stays refused.
    assert!(people.own_number(&a, "-").await.is_err());
    assert!(people.put_reference(&a, "4711", [3; 16]).await.is_err());
}

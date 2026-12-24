// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The wallets as provider of balances: repeats and refusals.

use core::future::{Future, ready};
use core::sync::atomic::{AtomicUsize, Ordering};

use kit_contract::testing::admitted;
use kit_contract::{Caller, CommitWith, DbStore, Halt, Store};
use kit_errors::Failure;
use kit_ids::{Instant, PartyId, WalletId};
use wallets::provider::{PlaceHoldRequest, PlaceHoldResponse, ProviderHoldFor, WalletProvider, op};
use wallets::{
    NativeProvider, Restriction, WalletHoldReason, WalletRestrictionSide, WalletRestrictionSource,
    WalletSigning,
};

use crate::world::{World, code, key, money};

/// Counts how often the changes of the caller were asked for.
#[derive(Default)]
struct Count(AtomicUsize);

impl CommitWith<DbStore, PlaceHoldResponse> for Count {
    fn commit(
        &self,
        _: &mut <DbStore as Store>::Transaction<'_>,
        _: &PlaceHoldResponse,
    ) -> impl Future<Output = Result<(), Failure>> + Send {
        self.0.fetch_add(1, Ordering::SeqCst);
        ready(Ok(()))
    }
}

fn hold(world: &World, wallet: WalletId, units: i64, approved: &[PartyId]) -> PlaceHoldRequest {
    PlaceHoldRequest {
        wallet_id: wallet,
        amount: money(units),
        reason_code: WalletHoldReason::Payment,
        expires_at: Instant::parse("2027-01-01T00:00:00.000Z").unwrap(),
        held_for: ProviderHoldFor::Movement(world.movement()),
        approved_by: approved
            .iter()
            .map(|party| wallets::provider::ProviderApprover {
                party_id: *party,
                evidence_hash: kit_contract::Hash::parse(&"0".repeat(64)).unwrap(),
            })
            .collect(),
        hold_id: None,
    }
}

fn block(wallet: WalletId) -> Restriction {
    Restriction {
        id: key(9),
        wallet_id: wallet,
        source: WalletRestrictionSource::Dormancy,
        side: WalletRestrictionSide::Both,
        reason_code: code("check"),
        reason_class: code("dormant"),
        order_ref: None,
        ends_at: None,
        review_on: None,
        set_by: "dormancy".to_owned(),
    }
}

async fn ask(
    world: &World,
    request: PlaceHoldRequest,
    count: &Count,
) -> Result<PlaceHoldResponse, Halt<wallets::WalletError>> {
    let provider = NativeProvider::new(world.wallets.clone(), world.database.clone());
    let admitted = admitted::<op::PlaceHold>(Caller::System).unwrap();
    let mut context = world.context();
    provider
        .place_hold(&mut context, &admitted, request, count)
        .await
}

// Verifies: WAL-023, WAL-030.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_gives_the_stored_answer_and_approves_nothing_new() {
    let world = World::new().await;
    let (owner, other) = (world.party(), world.party());
    let proposed = wallets::Proposed {
        party_id: other,
        right: wallets::WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(1, owner, proposed, WalletSigning::AnyOne);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    let bank = world.bank().await;
    let paid = crate::world::lines(
        wallets::Place::Account(bank),
        wallets::Place::Wallet(wallet),
        100,
    );
    let (intent, posting) = (crate::world::intent("fund"), world.posting());
    world
        .run(async |w, tx| w.post(tx, &intent, posting.clone(), &paid, &[]).await)
        .await
        .unwrap();

    let count = Count::default();
    let first = hold(&world, wallet, 40, &[owner]);
    let answer = ask(&world, first.clone(), &count).await.unwrap();
    assert_eq!(answer.available, money(60));

    // Both the signing rule and the wallet change between the two calls.
    world
        .run(async |w, tx| {
            w.set_signing(tx, wallet, owner, WalletSigning::All, &[])
                .await
        })
        .await
        .unwrap();
    world
        .run(async |w, tx| w.restrict(tx, &block(wallet)).await)
        .await
        .unwrap();

    let repeat = ask(&world, first.clone(), &count).await.unwrap();
    assert_eq!(repeat, answer);
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    assert_eq!(world.available(wallet).await, 60);

    // Other content under the same key is not carried out either.
    let mut changed = first;
    changed.amount = money(50);
    assert!(ask(&world, changed, &count).await.is_err());
    assert_eq!(world.available(wallet).await, 60);
}

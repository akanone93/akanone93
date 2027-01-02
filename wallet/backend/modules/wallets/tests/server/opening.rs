// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening, owner, holders.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Declared, Reading, Wire as _};
use kit_errors::GeneralError;
use kit_ids::RelationId;
use wallets::{
    Fault, NativeWallets, Proposed, WalletApi as _, WalletError, WalletHolderRight, WalletPurpose,
    WalletSigning, is_wallet_number, op,
};

use crate::world::World;

// Verifies: WAL-001, WAL-002, WAL-005.
// Example: WAL-002/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_openings_at_once_make_one_wallet_with_one_account() {
    let world = World::new().await;
    let party = world.party();
    let (first, second) = (world.main(1, party), world.main(2, party));
    let (a, b) = tokio::join!(world.open(&first), world.open(&second));
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(a.wallet_id, b.wallet_id);
    assert_ne!(a.new, b.new);
    let count = world.db.ask(
        "SELECT (SELECT count(*) FROM wallet.wallet) || ' ' || (SELECT count(*) \
         FROM ledger.account WHERE code = '2000')",
    );
    assert_eq!(count.trim(), "1 1");
    let number = world.db.ask("SELECT number FROM wallet.wallet");
    assert!(is_wallet_number(number.trim()), "{number}");
    assert!(
        is_wallet_number("471930582684"),
        "the example of the document"
    );

    let again = world.open(&first).await.unwrap();
    assert_eq!(again.wallet_id, a.wallet_id);
    assert!(!again.new);
    let mut other = first;
    other.evidence.hash = [8; 32];
    assert!(matches!(
        world.open(&other).await,
        Err(Fault::General(GeneralError::KeyReused))
    ));
}

// Verifies: WAL-003.
#[tokio::test(flavor = "multi_thread")]
async fn missing_evidence_and_the_limit_refuse_and_store_nothing() {
    let world = World::new().await;
    let party = world.party();
    let mut foreign = world.main(1, party);
    foreign.evidence.confirmed_by = Some(world.party());
    assert!(matches!(
        world.open(&foreign).await,
        Err(Fault::Refused(WalletError::OpeningRefused { .. }))
    ));
    for nth in 0..5 {
        let mut extra = world.main(10 + nth, party);
        extra.purpose = WalletPurpose::Extra;
        world.open(&extra).await.unwrap();
    }
    assert!(matches!(
        world.open(&world.main(20, party)).await,
        Err(Fault::Refused(WalletError::WalletLimitReached))
    ));
    let count = world.db.ask("SELECT count(*) FROM ledger.account");
    assert_eq!(count.trim(), "5");
}

// Verifies: WAL-010.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_changes_the_owner() {
    let world = World::new().await;
    world.open(&world.main(1, world.party())).await.unwrap();
    let change = "UPDATE wallet.wallet SET owner_ref = 'pty_01jv000000e00800000000000a'";
    for (user, statement) in [
        ("engine", "SET ROLE wallet_write"),
        ("wallet_owner", "SET ROLE NONE"),
    ] {
        assert!(world.db.psql(user, &[statement, change]).is_err(), "{user}");
    }
    let direct = "INSERT INTO wallet.restriction (id) VALUES (gen_random_uuid())";
    let refused = world.db.psql("engine", &["SET ROLE wallet_write", direct]);
    assert!(refused.unwrap_err().contains("permission denied"));
}

// Verifies: WAL-004, WAL-040, WAL-041, WAL-042.
// Example: WAL-041/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_joint_wallet_needs_every_holder() {
    let world = World::new().await;
    let (owner, other) = (world.party(), world.party());
    let proposed = Proposed {
        party_id: other,
        right: WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(1, owner, proposed, WalletSigning::All);
    let joint = world.open(&opening).await.unwrap().wallet_id;
    let bank = wallets::Place::Account(world.bank().await);
    let place = wallets::Place::Wallet(joint);
    assert!(matches!(
        world.pay("early", bank, place, 500, &[]).await,
        Err(Fault::Refused(WalletError::WalletPending { .. }))
    ));
    let stranger = world.party();
    assert!(
        world
            .run(async |w, tx| w.answer_invitation(tx, joint, stranger, true).await)
            .await
            .is_err()
    );
    world
        .run(async |w, tx| w.answer_invitation(tx, joint, other, true).await)
        .await
        .unwrap();
    world.pay("fund", bank, place, 500, &[]).await.unwrap();
    for approved in [vec![], vec![owner], vec![owner, stranger]] {
        assert!(matches!(
            world.pay("out", place, bank, 100, &approved).await,
            Err(Fault::Refused(WalletError::HolderApprovalMissing))
        ));
    }
    world
        .pay("out", place, bank, 100, &[owner, other])
        .await
        .unwrap();
    let lower = world
        .run(async |w, tx| {
            w.set_signing(tx, joint, owner, WalletSigning::AnyOne, &[owner])
                .await
        })
        .await;
    assert!(matches!(
        lower,
        Err(Fault::Refused(WalletError::HolderApprovalMissing))
    ));
    assert_eq!(world.available(joint).await, 400);
    let foreign = world
        .run(async |w, tx| w.balance_for(tx, stranger, joint).await)
        .await;
    assert!(matches!(
        foreign,
        Err(Fault::General(GeneralError::NotFound))
    ));
}

// Verifies: WAL-040, WAL-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_one_holder_closes_wallet_and_account() {
    let world = World::new().await;
    let (owner, other) = (world.party(), world.party());
    let proposed = Proposed {
        party_id: other,
        right: WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(1, owner, proposed, WalletSigning::AnyOne);
    let joint = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, joint, other, false).await)
        .await
        .unwrap();
    let states = world.db.ask(
        "SELECT w.state || ' ' || a.status FROM wallet.wallet AS w \
         JOIN ledger.account AS a ON a.id = w.account_id",
    );
    assert_eq!(states.trim(), "closed closed");
}

// Verifies: WAL-043.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_wallet_has_the_child_as_owner_and_a_guardian_who_confirms() {
    let world = World::new().await;
    let (child, guardian) = (world.party(), world.party());
    let mut opening = world.main(1, child);
    opening.purpose = WalletPurpose::Child;
    let refused = world.open(&opening).await;
    let reason = Code::parse("evidence").unwrap();
    assert!(matches!(
        refused,
        Err(Fault::Refused(WalletError::OpeningRefused { reason: r })) if r == reason
    ));
    opening.holders = vec![Proposed {
        party_id: guardian,
        right: WalletHolderRight::Guardian,
        relation_id: Some(RelationId::new(&*world.clock, &*world.random)),
    }];
    opening.evidence.confirmed_by = Some(guardian);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    let bank = wallets::Place::Account(world.bank().await);
    let place = wallets::Place::Wallet(wallet);
    world.pay("fund", bank, place, 500, &[]).await.unwrap();
    world.pay("out", place, bank, 100, &[child]).await.unwrap();
    // The relation ends before majority: nothing leaves until a new guardian is active.
    world
        .db
        .psql(
            "wallet_owner",
            &[
                "ALTER TABLE wallet.holder DISABLE TRIGGER USER",
                "UPDATE wallet.holder SET state = 'ended' WHERE holder_right = 'guardian'",
            ],
        )
        .unwrap();
    assert!(matches!(
        world.pay("late", place, bank, 100, &[child]).await,
        Err(Fault::Refused(WalletError::WalletRestricted { .. }))
    ));
}

// Verifies: ARC-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_and_an_unknown_wallet_are_refused_alike() {
    let world = World::new().await;
    let opened = world.open(&world.main(1, world.party())).await.unwrap();
    let none = kit_ids::WalletId::parse("wal_01jv000000e00800000000000z").unwrap();
    let count = "SELECT count(*) FROM wallet.kit_outbox";
    let before = world.db.ask(count);
    let api = NativeWallets::new(world.wallets.clone());
    let mut context = world.context();
    let mut told = Vec::new();
    for id in [opened.wallet_id, none] {
        let id = serde_json::json!({"walletId": id.to_string()});
        macro_rules! refused {
            ($op:ty, $method:ident) => {{
                let call = Ask::new(<$op>::OPERATION, Caller::Customer).unwrap();
                let call = call.another().call().unwrap();
                let admitted = Admitted::<$op>::check(&call).unwrap();
                let request = <<$op as Declared>::Request>::decode(id.clone(), Reading::REQUEST);
                let done = api.$method(&mut context, &admitted, request.unwrap());
                format!("{:?}", done.await.unwrap_err())
            }};
        }
        told.push([
            refused!(op::Get, get),
            refused!(op::GetBalance, get_balance),
            refused!(op::ListEntries, list_entries),
        ]);
    }
    assert_eq!(told.first(), told.last());
    assert_eq!(world.db.ask(count), before);
}

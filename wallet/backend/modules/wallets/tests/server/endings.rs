// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Death of a person and closing of a wallet.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::testing::Ask;
use kit_contract::{Body, Caller, Door, EntityRef, Halted, Operation};
use kit_db::{DbError, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{PartyId, RelationId, WalletId};
use wallets::{
    About, Fault, Identities, OPERATIONS, Opening, Place, Proposed, Settings, WalletError,
    WalletHolderRight, WalletKind, WalletPurpose, WalletSigning, Wallets,
};

use crate::interface::{Cards, Real, door};
use crate::world::{World, code, money};

fn settings(survivor: bool) -> Settings {
    let mut settings = Settings::new(vec![money(0).currency()]);
    settings.joint_survivor = survivor;
    settings
}

static NEXT: AtomicU32 = AtomicU32::new(500);

async fn fund(world: &World, name: &str, wallet: WalletId, units: i64) -> Result<(), Fault> {
    let bank = Place::Account(world.bank().await);
    world
        .pay(name, bank, Place::Wallet(wallet), units, &[])
        .await
}

/// Pays out of the wallet to the bank.
async fn spend(
    world: &World,
    name: &str,
    wallet: WalletId,
    units: i64,
    by: &[PartyId],
) -> Result<(), Fault> {
    let bank = Place::Account(world.bank().await);
    world
        .pay(name, Place::Wallet(wallet), bank, units, by)
        .await
}

fn restricted(result: &Result<(), Fault>) -> bool {
    matches!(
        result,
        Err(Fault::Refused(WalletError::WalletRestricted { .. }))
    )
}

/// A statement written by hand with the rights of the module.
fn by_role(world: &World, statement: &str) -> Result<String, String> {
    by_hand(world, "engine", "SET LOCAL ROLE wallet_write", statement)
}

fn by_hand(world: &World, user: &str, role: &str, statement: &str) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'wallet.Close', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    world
        .db
        .psql(user, &["BEGIN", cause, role, statement, "COMMIT"])
}

async fn main_of(world: &World, nth: u32) -> (PartyId, WalletId) {
    let party = world.party();
    let opened = world.open(&world.main(nth, party)).await.unwrap();
    (party, opened.wallet_id)
}

async fn joint_of(world: &World, nth: u32) -> (PartyId, PartyId, WalletId) {
    let (owner, other) = (world.party(), world.party());
    let proposed = Proposed {
        party_id: other,
        right: WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(nth, owner, proposed, WalletSigning::All);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    (owner, other, wallet)
}

async fn died(world: &World, party: PartyId) -> Result<usize, Fault> {
    world
        .run(async |w, tx| w.party_deceased(tx, party).await)
        .await
}

// Verifies: WAL-070.
#[tokio::test(flavor = "multi_thread")]
async fn money_never_leaves_a_wallet_of_a_dead_person() {
    let world = World::with(settings(false)).await;
    let (party, wallet) = main_of(&world, 1).await;
    fund(&world, "a", wallet, 100).await.unwrap();
    let (owner, other, joint) = joint_of(&world, 2).await;
    fund(&world, "b", joint, 100).await.unwrap();

    world.orders.stop(About {
        party: Some(party.to_string()),
        wallet: None,
        class: None,
    });
    let stopped = died(&world, party).await;
    assert!(matches!(
        stopped,
        Err(Fault::General(GeneralError::StoppedForSafety))
    ));
    world.orders.stop(About {
        party: None,
        wallet: None,
        class: None,
    });

    assert_eq!(died(&world, party).await.unwrap(), 1);
    assert_eq!(died(&world, party).await.unwrap(), 0);
    assert!(restricted(&spend(&world, "c", wallet, 1, &[]).await));
    fund(&world, "d", wallet, 5).await.unwrap();

    // The other holder of a joint wallet dies: `block` keeps the money where it is.
    assert_eq!(died(&world, other).await.unwrap(), 1);
    assert!(restricted(&spend(&world, "e", joint, 1, &[owner]).await));

    // Who was only asked holds nothing: nothing is blocked and the place is never taken.
    let (asking, asked) = (world.party(), world.party());
    let proposed = Proposed {
        party_id: asked,
        right: WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(4, asking, proposed, WalletSigning::All);
    let waiting = world.open(&opening).await.unwrap().wallet_id;
    assert_eq!(died(&world, asked).await.unwrap(), 0);
    let taken = world
        .run(async |w, tx| w.answer_invitation(tx, waiting, asked, true).await)
        .await;
    assert!(taken.is_err());

    // No new wallet and no new place as holder.
    let again = world.open(&world.main(3, party)).await;
    assert!(matches!(
        again,
        Err(Fault::Refused(WalletError::OpeningRefused { .. }))
    ));

    // Nobody lifts the block, not even by writing as the engine or as administrator.
    for statement in [
        "UPDATE wallet.restriction SET state = 'lifted'",
        "INSERT INTO wallet.gone (party_id, cause_id)
             VALUES ('pty_01m8qedc00e008000000000009', gen_random_uuid())",
        "DELETE FROM wallet.gone",
    ] {
        let refused = by_role(&world, statement).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
    let lift = "UPDATE wallet.restriction SET state = 'lifted', lifted_by = 'wallets'
         WHERE reason_code = 'deceased'";
    let lifted = by_hand(&world, "postgres", "SELECT 1", lift);
    assert!(lifted.unwrap_err().contains("a block for a death stays"));
}

// Verifies: WAL-070, WAL-043.
#[tokio::test(flavor = "multi_thread")]
async fn a_survivor_keeps_a_joint_wallet_and_a_child_loses_the_guardian() {
    let world = World::with(settings(true)).await;
    let (owner, other, joint) = joint_of(&world, 1).await;
    fund(&world, "a", joint, 100).await.unwrap();
    let guardian = world.party();
    let mut child = world.main(2, world.party());
    child.purpose = WalletPurpose::Child;
    child.holders = vec![Proposed {
        party_id: guardian,
        right: WalletHolderRight::Guardian,
        relation_id: Some(RelationId::new(&*world.clock, &*world.random)),
    }];
    child.evidence.confirmed_by = Some(guardian);
    let child = world.open(&child).await.unwrap().wallet_id;
    fund(&world, "b", child, 50).await.unwrap();

    // The owner dies; the other holder is left and confirms alone.
    assert_eq!(died(&world, owner).await.unwrap(), 0);
    let by_dead = spend(&world, "c", joint, 1, &[owner]).await;
    assert!(matches!(
        by_dead,
        Err(Fault::Refused(WalletError::HolderApprovalMissing))
    ));
    spend(&world, "d", joint, 1, &[other]).await.unwrap();
    // The last holder dies: nobody is left and the money stays.
    assert_eq!(died(&world, other).await.unwrap(), 1);
    assert!(restricted(&spend(&world, "e", joint, 1, &[other]).await));

    assert_eq!(died(&world, guardian).await.unwrap(), 0);
    assert!(restricted(&spend(&world, "f", child, 1, &[]).await));
}

async fn close(world: &World, wallet: WalletId) -> Result<(), Fault> {
    let reason = code("wish");
    let etag = world.db.ask(&format!(
        "SELECT etag FROM wallet.wallet WHERE id = '{}'",
        crate::stage::uuid(&wallet.to_string())
    ));
    let etag: i64 = etag.trim().parse().unwrap();
    let ties = world
        .wallets
        .ties(&[wallet], None)
        .await
        .map_err(Fault::General)?;
    world
        .run(async |w: &Wallets, tx| w.close(tx, wallet, etag, &reason, &ties).await)
        .await
}

/// Whether the identity of every person is still valid.
pub(crate) struct Known(pub(crate) bool);

impl Identities for Known {
    fn verified<'t>(&'t self, _: &'t mut Tx<'_>, _: PartyId) -> Work<'t, Option<bool>, DbError> {
        let valid = self.0;
        Box::pin(async move { Ok(Some(valid)) })
    }
}

/// Moves the last act of every wallet into the past.
fn age(world: &World, days: i64) {
    let _ = world.db.ask(&format!(
        "ALTER TABLE wallet.activity DISABLE TRIGGER USER;
         UPDATE wallet.activity SET acted_on = acted_on - {days};
         ALTER TABLE wallet.activity ENABLE TRIGGER USER;"
    ));
}

async fn swept(world: &World) -> (usize, usize) {
    world
        .run(async |w, tx| {
            let near = w.notice_dormancy(tx, 100).await?;
            Ok((near, w.sweep_dormant(tx, 100, &mut Vec::new()).await?))
        })
        .await
        .unwrap()
}

async fn wake(world: &World, wallet: WalletId, party: PartyId) -> Result<(), Fault> {
    world
        .run(async |w, tx| w.reactivate(tx, wallet, party).await)
        .await
}

// Verifies: WAL-060, WAL-061, WAL-062, WAL-063.
#[tokio::test(flavor = "multi_thread")]
async fn a_wallet_sleeps_after_notice_and_only_its_owner_wakes_it() {
    let mut world = World::with(settings(false)).await;
    let (party, wallet) = main_of(&world, 1).await;
    let (busy, used) = main_of(&world, 2).await;
    fund(&world, "a", wallet, 100).await.unwrap();
    fund(&world, "b", used, 100).await.unwrap();

    age(&world, 320);
    assert_eq!(swept(&world).await, (2, 0));
    assert_eq!(swept(&world).await, (0, 0));
    // A confirmed payment of the owner starts the time again; incoming money does not.
    spend(&world, "c", used, 1, &[busy]).await.unwrap();
    fund(&world, "d", wallet, 1).await.unwrap();
    age(&world, 30);
    assert_eq!(swept(&world).await, (1, 0));
    age(&world, 30);
    assert_eq!(swept(&world).await, (0, 1));

    let asleep = spend(&world, "e", wallet, 1, &[party]).await;
    assert!(matches!(
        asleep,
        Err(Fault::Refused(WalletError::WalletDormant))
    ));
    fund(&world, "f", wallet, 1).await.unwrap();
    assert_eq!(world.available(wallet).await, 102);
    let written = by_role(&world, "UPDATE wallet.activity SET dormant_on = NULL");
    assert!(written.unwrap_err().contains("permission denied"));

    // Nobody can tell whether the identity is valid, or it is not.
    assert!(wake(&world, wallet, party).await.is_err());
    let plain = world.wallets.clone();
    world.wallets = plain.clone().with_identities(Arc::new(Known(false)));
    assert!(wake(&world, wallet, party).await.is_err());
    world.wallets = plain.with_identities(Arc::new(Known(true)));
    let stranger = wake(&world, wallet, busy).await;
    assert!(matches!(
        stranger,
        Err(Fault::General(GeneralError::NotFound))
    ));
    wake(&world, wallet, party).await.unwrap();
    spend(&world, "g", wallet, 1, &[party]).await.unwrap();
    assert_eq!(swept(&world).await, (0, 0));
}

fn in_use(result: &Result<(), Fault>) -> bool {
    matches!(result, Err(Fault::Refused(WalletError::WalletInUse { .. })))
}

// Verifies: WAL-080, WAL-081.
// Example: WAL-081/a.
#[tokio::test(flavor = "multi_thread")]
async fn only_an_empty_wallet_that_nothing_uses_is_closed() {
    let mut world = World::with(settings(false)).await;
    let (_, wallet) = main_of(&world, 1).await;
    // While nobody can tell what is tied to a wallet it stays open.
    let unknown = close(&world, wallet).await;
    assert!(matches!(
        unknown,
        Err(Fault::General(GeneralError::FeatureDisabled))
    ));
    let plain = world.wallets.clone();
    world.wallets = plain.clone().with_uses(Arc::new(Cards(false)));

    fund(&world, "a", wallet, 10).await.unwrap();
    let money_left = close(&world, wallet).await;
    assert!(
        format!("{money_left:?}").contains("ACCOUNT_NOT_EMPTY"),
        "{money_left:?}"
    );
    let engine = "SELECT wallet.close(id) FROM wallet.wallet";
    assert!(by_role(&world, engine).unwrap().contains("refused"));
    let written = "UPDATE wallet.wallet SET state = 'closed'";
    let refused = by_role(&world, written).unwrap_err();
    assert!(refused.contains("permission denied"), "{refused}");
    spend(&world, "b", wallet, 10, &[]).await.unwrap();
    assert!(by_role(&world, engine).unwrap().contains("refused"));

    let (party, blocked) = main_of(&world, 2).await;
    died(&world, party).await.unwrap();
    assert!(in_use(&close(&world, blocked).await));

    close(&world, wallet).await.unwrap();
    let late = fund(&world, "c", wallet, 1).await;
    assert!(
        matches!(late, Err(Fault::General(GeneralError::NotFound))),
        "{late:?}"
    );
    assert!(close(&world, wallet).await.is_err());

    // Closing and a credit at the same moment: exactly one of them happens.
    for nth in 10..14 {
        let (_, wallet) = main_of(&world, nth).await;
        let name = format!("race{nth}");
        let (closed, paid) = tokio::join!(close(&world, wallet), fund(&world, &name, wallet, 50));
        assert!(closed.is_ok() != paid.is_ok(), "{closed:?} {paid:?}");
    }
    let lost = world.db.ask(
        "SELECT count(*) FROM wallet.wallet AS w JOIN ledger.balance AS b
             ON b.account_id = w.account_id
         WHERE w.state = 'closed' AND b.booked_credit <> b.booked_debit",
    );
    assert_eq!(lost.trim(), "0");
}

/// The days since the last act of a wallet's owner.
fn idle(world: &World, wallet: WalletId) -> i64 {
    let days = world.db.ask(&format!(
        "SELECT current_date - acted_on FROM wallet.activity WHERE wallet_id = '{}'",
        crate::stage::uuid(&wallet.to_string())
    ));
    days.trim().parse().unwrap()
}

// Verifies: WAL-060.
#[tokio::test(flavor = "multi_thread")]
async fn the_confirmation_of_somebody_else_keeps_no_wallet_awake() {
    let world = World::with(settings(false)).await;
    let (owner, wallet) = main_of(&world, 1).await;
    let stranger = world.party();
    let shop = EntityRef::parse(&crate::stage::sample("mer", "01")).unwrap();
    let opening = Opening {
        kind: WalletKind::Merchant,
        owner: shop,
        ..world.main(2, owner)
    };
    let merchant = world.open(&opening).await.unwrap().wallet_id;
    fund(&world, "a", wallet, 10).await.unwrap();
    fund(&world, "b", merchant, 10).await.unwrap();
    age(&world, 100);
    spend(&world, "c", merchant, 1, &[stranger]).await.unwrap();
    spend(&world, "d", wallet, 1, &[stranger]).await.unwrap();
    assert_eq!(idle(&world, merchant), 100);
    assert_eq!(idle(&world, wallet), 100);
    spend(&world, "e", wallet, 1, &[owner]).await.unwrap();
    assert_eq!(idle(&world, wallet), 0);
    assert_eq!(idle(&world, merchant), 100);
}

// Verifies: WAL-042.
#[tokio::test(flavor = "multi_thread")]
async fn one_holder_does_not_close_a_joint_wallet_of_several() {
    let world = World::with(settings(true)).await;
    // The person of the calls of a customer.
    let owner = PartyId::parse(crate::stage::PERSON).unwrap();
    let other = world.party();
    let proposed = Proposed {
        party_id: other,
        right: WalletHolderRight::JointHolder,
        relation_id: None,
    };
    let opening = world.joint(1, owner, proposed, WalletSigning::AnyOne);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |w, tx| w.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    let cards = world.wallets.clone().with_uses(Arc::new(Cards(false)));
    let door = door(World {
        wallets: cards,
        ..world
    });
    let close = || {
        let etag = door.world.db.ask("SELECT etag FROM wallet.wallet");
        ask_close(&door, wallet, etag.trim().to_owned())
    };
    assert_eq!(close().await.unwrap_err(), "WLT-1058");
    // The other holder is gone: nobody else has a right that closing would end.
    assert_eq!(died(&door.world, other).await.unwrap(), 0);
    close().await.unwrap();
}

async fn ask_close(door: &Real, wallet: WalletId, etag: String) -> Result<(), String> {
    let operation = Operation::find(OPERATIONS, "Close").unwrap();
    let ask = Ask::new(operation, Caller::Customer).unwrap();
    let call = ask.call().unwrap();
    let call = call.with_key(crate::world::key(NEXT.fetch_add(1, Ordering::Relaxed)));
    let request = Body::new(serde_json::json!({
        "walletId": wallet.to_string(), "etag": etag, "reasonCode": "wish",
    }));
    match door.call(&call, "Close", request).await {
        Ok(_) => Ok(()),
        Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
        Err(other) => Err(format!("{other:?}")),
    }
}

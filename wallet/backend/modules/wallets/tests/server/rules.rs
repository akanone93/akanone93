// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts held for orders, the smallest balance, stop orders, the event of a balance and the
//! holders of a joint wallet.

use kit_db::{Cause, RowId};
use kit_errors::GeneralError;
use kit_ids::{PartyId, RelationId, WalletId};
use kit_money::Currency;
use wallets::{
    About, Fault, Place, Proposed, Restriction, Settings, TwoStaff, WalletError, WalletEvent,
    WalletHolderRight, WalletRestrictionSide, WalletRestrictionSource, WalletSigning,
};

use crate::world::{World, code, intent, key, money};

fn settings() -> Settings {
    Settings::new(vec![Currency::parse("ETB").unwrap()])
}

/// A wallet of a new person with this much money from the bank.
async fn funded(world: &World, nth: u32, units: i64) -> (PartyId, WalletId) {
    let party = world.party();
    let opened = world.open(&world.main(nth, party)).await.unwrap();
    let bank = world.bank().await;
    let (from, to) = (Place::Account(bank), Place::Wallet(opened.wallet_id));
    let name = format!("fund:{nth}");
    world.pay(&name, from, to, units, &[]).await.unwrap();
    (party, opened.wallet_id)
}

fn order(nth: u32, wallet: WalletId, units: i64) -> Restriction {
    Restriction {
        id: key(nth),
        wallet_id: wallet,
        source: WalletRestrictionSource::Order,
        side: WalletRestrictionSide::Amount,
        amount: Some(money(units)),
        reason_code: code("court_order"),
        reason_class: code("order"),
        order_ref: Some(code("order-77")),
        ends_at: None,
        review_on: None,
        set_by: "stf_01m8qedc00e008000000000001".to_owned(),
    }
}

/// The review date is compared with the day of the database, so it is taken from there.
async fn restrict(world: &World, new: &Restriction) -> Result<(), Fault> {
    let mut new = new.clone();
    let day = world.db.ask("SELECT current_date + 1");
    new.review_on = Some(day.trim().to_owned());
    world
        .run(async |wallets, tx| wallets.restrict(tx, &new).await)
        .await
}

fn two() -> TwoStaff {
    let staff = |text| kit_ids::StaffId::parse(text).unwrap();
    TwoStaff {
        first: staff("stf_01m8qedc00e008000000000001"),
        second: staff("stf_01m8qedc00e008000000000002"),
        change: kit_ids::StaffChangeId::parse("chg_01m8qedc00e008000000000001").unwrap(),
    }
}

async fn held(world: &World, wallet: WalletId) -> i64 {
    world
        .run(async |wallets, tx| wallets.balance(tx, wallet).await)
        .await
        .unwrap()
        .held
        .minor_units()
}

// Verifies: WAL-033.
// Example: WAL-033/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_holds_what_is_above_the_protected_amount_and_takes_later_credits() {
    let mut rules = settings();
    rules.protected = vec![money(500)];
    let world = World::with(rules).await;
    let (_, wallet) = funded(&world, 1, 3_000).await;
    restrict(&world, &order(100, wallet, 5_000)).await.unwrap();
    assert_eq!(
        (held(&world, wallet).await, world.available(wallet).await),
        (2_500, 500)
    );
    let bank = world.bank().await;
    let (from, to) = (Place::Account(bank), Place::Wallet(wallet));
    world.pay("salary", from, to, 4_000, &[]).await.unwrap();
    assert_eq!(
        (held(&world, wallet).await, world.available(wallet).await),
        (5_000, 2_000)
    );
    // Nothing above the ordered amount is ever held.
    let (from, to) = (Place::Account(bank), Place::Wallet(wallet));
    world.pay("salary:2", from, to, 1_000, &[]).await.unwrap();
    assert_eq!(held(&world, wallet).await, 5_000);
    let id = key(100);
    world
        .run(async |wallets, tx| {
            let source = WalletRestrictionSource::Order;
            wallets.lift(tx, &id, source, "x", Some(two())).await
        })
        .await
        .unwrap();
    assert_eq!(held(&world, wallet).await, 0);
}

// Verifies: WAL-033.
#[tokio::test(flavor = "multi_thread")]
async fn what_an_order_holds_is_given_back_only_by_lifting() {
    let world = World::new().await;
    let (_, wallet) = funded(&world, 1, 800).await;
    restrict(&world, &order(100, wallet, 500)).await.unwrap();
    let hold = world.db.ask("SELECT hold_id FROM wallet.hold");
    let hold = RowId::new(
        u128::from_str_radix(&hold.replace('-', ""), 16)
            .unwrap()
            .to_be_bytes(),
    );
    let hold = kit_ids::HoldId::from_bytes(*hold.as_bytes()).unwrap();
    let release = intent("release");
    let refused = world
        .run(async |wallets, tx| wallets.release_hold(tx, &release, hold, None).await)
        .await;
    assert!(matches!(
        refused,
        Err(Fault::General(GeneralError::NotAllowed))
    ));
    assert_eq!(held(&world, wallet).await, 500);
    // The database counts no more than was ordered, whoever asks.
    let over = world.db.psql(
        "postgres",
        &[
            "ALTER TABLE wallet.restriction DISABLE TRIGGER USER",
            "UPDATE wallet.restriction SET collected = amount + 1",
        ],
    );
    let over = over.unwrap_err();
    assert!(over.contains("restriction_collected"), "{over}");
}

// Verifies: WAL-023.
#[tokio::test(flavor = "multi_thread")]
async fn less_than_the_smallest_balance_is_never_left_also_by_two_bookings_at_once() {
    let mut rules = settings();
    rules.minimum = vec![money(100)];
    let world = World::with(rules).await;
    let (_, payer) = funded(&world, 1, 500).await;
    let (_, other) = funded(&world, 2, 100).await;
    let (from, to) = (Place::Wallet(payer), Place::Wallet(other));
    let refused = world.pay("too-much", from, to, 401, &[]).await;
    assert!(
        matches!(&refused, Err(Fault::Refused(WalletError::MinimumBalance { available }))
            if *available == money(400)),
        "{refused:?}"
    );
    assert_eq!(world.available(payer).await, 500);
    let pay = |name: &'static str| {
        let (from, to) = (Place::Wallet(payer), Place::Wallet(other));
        world.pay(name, from, to, 250, &[])
    };
    let (first, second) = tokio::join!(pay("one"), pay("two"));
    assert_eq!(usize::from(first.is_ok()) + usize::from(second.is_ok()), 1);
    assert_eq!(world.available(payer).await, 250);
}

// Verifies: WAL-036.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_order_and_no_answer_stop_every_change() {
    let world = World::new().await;
    let (party, wallet) = funded(&world, 1, 500).await;
    let (_, other) = funded(&world, 2, 100).await;
    let stopped = |result: Result<(), Fault>| {
        assert!(
            matches!(result, Err(Fault::General(GeneralError::StoppedForSafety))),
            "{result:?}"
        );
    };
    let about = |party, wallet, class| About {
        party,
        wallet,
        class,
    };
    for order_of_stop in [
        about(Some(party.to_string()), None, None),
        about(None, Some(wallet), None),
        about(None, None, Some("customer".to_owned())),
    ] {
        world.orders.stop(order_of_stop);
        let (from, to) = (Place::Wallet(wallet), Place::Wallet(other));
        stopped(world.pay("stopped", from, to, 10, &[]).await);
        stopped(restrict(&world, &order(100, wallet, 50)).await);
    }
    world.orders.silent();
    let (from, to) = (Place::Wallet(wallet), Place::Wallet(other));
    stopped(world.pay("silent", from, to, 10, &[]).await);
    stopped(world.open(&world.main(3, world.party())).await.map(|_| ()));
    assert_eq!(world.available(wallet).await, 500);
}

// Verifies: WAL-020.
#[tokio::test(flavor = "multi_thread")]
async fn each_change_of_money_tells_the_new_balance_in_its_transaction() {
    let world = World::new().await;
    let (_, wallet) = funded(&world, 1, 500).await;
    let told = |world: &World| {
        let heard = world.heard.0.lock().unwrap();
        heard
            .iter()
            .filter_map(|(_, event)| match event {
                WalletEvent::BalanceChanged(event) => {
                    Some((event.wallet_id, event.available.minor_units()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(told(&world), [(wallet, 500)]);
    restrict(&world, &order(100, wallet, 200)).await.unwrap();
    assert_eq!(told(&world).last(), Some(&(wallet, 300)));
}

async fn set(
    world: &World,
    wallet: WalletId,
    party: PartyId,
    holders: &[Proposed],
    signing: WalletSigning,
    approved: &[PartyId],
) -> Result<(), Fault> {
    let etag = world
        .db
        .ask("SELECT etag FROM wallet.wallet WHERE purpose = 'joint'");
    let etag: i64 = etag.parse().unwrap();
    world
        .context()
        .transaction(Cause::operation("wallet.SetHolders"), async |tx| {
            world
                .wallets
                .set_holders(tx, wallet, party, etag, holders, signing, approved)
                .await
        })
        .await
}

fn joint_holder(party_id: PartyId) -> Proposed {
    Proposed {
        party_id,
        right: WalletHolderRight::JointHolder,
        relation_id: Some(RelationId::parse("rel_01m8qedc00e008000000000001").unwrap()),
    }
}

// Verifies: WAL-040, WAL-042.
#[tokio::test(flavor = "multi_thread")]
async fn adding_removing_and_lowering_need_every_holder() {
    let world = World::new().await;
    let (owner, other, third) = (world.party(), world.party(), world.party());
    let opening = world.joint(1, owner, joint_holder(other), WalletSigning::AnyOne);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    world
        .run(async |wallets, tx| wallets.answer_invitation(tx, wallet, other, true).await)
        .await
        .unwrap();
    let approval = |result: Result<(), Fault>| {
        assert!(
            matches!(
                result,
                Err(Fault::Refused(WalletError::HolderApprovalMissing))
            ),
            "{result:?}"
        );
    };
    let both = [joint_holder(other), joint_holder(third)];
    let any = WalletSigning::AnyOne;
    approval(set(&world, wallet, owner, &both, any, &[owner]).await);
    approval(set(&world, wallet, owner, &[joint_holder(third)], any, &[owner]).await);
    set(&world, wallet, owner, &[], WalletSigning::All, &[owner])
        .await
        .unwrap();
    approval(set(&world, wallet, owner, &[], any, &[owner]).await);
    let approved = [owner, other];
    set(&world, wallet, owner, &both, any, &approved)
        .await
        .unwrap();
    // Added but not accepted: no right yet. Then the person accepts.
    world
        .run(async |wallets, tx| wallets.answer_invitation(tx, wallet, third, true).await)
        .await
        .unwrap();
    // One may always leave.
    set(&world, wallet, third, &[joint_holder(other)], any, &[third])
        .await
        .unwrap();
}

// Verifies: WAL-033.
#[tokio::test(flavor = "multi_thread")]
async fn an_amount_belongs_to_its_side_and_its_currency() {
    let world = World::new().await;
    let (_, wallet) = funded(&world, 1, 100).await;
    let mut without = order(100, wallet, 50);
    without.amount = None;
    let mut beside = order(101, wallet, 50);
    beside.side = WalletRestrictionSide::Both;
    for new in [without, beside, order(102, wallet, 0)] {
        let refused = restrict(&world, &new).await;
        assert!(
            matches!(
                refused,
                Err(Fault::General(GeneralError::InvalidRequest {
                    field: "amount"
                }))
            ),
            "{refused:?}"
        );
    }
}

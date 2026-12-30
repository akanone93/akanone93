// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Amounts held for orders, the smallest balance, stop orders, the event of a balance and the
//! holders of a joint wallet.

use kit_db::{Cause, RowId};
use kit_errors::GeneralError;
use kit_ids::{PartyId, RelationId, WalletId};
use kit_money::Currency;
use wallets::{
    About, Fault, HolderChange, Place, Proposed, Restriction, Settings, TwoStaff, WalletError,
    WalletEvent, WalletHolderRight, WalletRestrictionSide, WalletRestrictionSource, WalletSigning,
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
    change: &HolderChange,
    signing: WalletSigning,
) -> Result<Vec<PartyId>, Fault> {
    let etag = world
        .db
        .ask("SELECT etag FROM wallet.wallet WHERE purpose = 'joint'");
    let etag: i64 = etag.parse().unwrap();
    world
        .context()
        .transaction(Cause::operation("wallet.SetHolders"), async |tx| {
            world
                .wallets
                .set_holders(tx, wallet, party, etag, change, signing)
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

/// A joint wallet of two that both have accepted.
async fn shared(world: &World, owner: PartyId, other: PartyId, signing: WalletSigning) -> WalletId {
    let opening = world.joint(1, owner, joint_holder(other), signing);
    let wallet = world.open(&opening).await.unwrap().wallet_id;
    accept(world, wallet, other).await;
    wallet
}

async fn accept(world: &World, wallet: WalletId, party: PartyId) {
    world
        .run(async |wallets, tx| wallets.answer_invitation(tx, wallet, party, true).await)
        .await
        .unwrap();
}

fn listed(parties: &[PartyId]) -> HolderChange {
    HolderChange::Listed(parties.iter().copied().map(joint_holder).collect())
}

/// The holders with a right now, without the owner.
fn beside(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(party_id || ' ' || state, ',' ORDER BY party_id), '')
         FROM wallet.holder WHERE holder_right = 'joint_holder'
             AND state IN ('active', 'asked')",
    )
}

const NOBODY: Vec<PartyId> = Vec::new();

// Verifies: WAL-040, WAL-042.
#[tokio::test(flavor = "multi_thread")]
async fn adding_removing_and_lowering_need_every_holder() {
    let world = World::new().await;
    let (owner, other, third) = (world.party(), world.party(), world.party());
    let any = WalletSigning::AnyOne;
    let wallet = shared(&world, owner, other, any).await;
    let both = listed(&[other, third]);
    let as_it_was = beside(&world);
    let wait = set(&world, wallet, owner, &both, any).await;
    assert_eq!(wait.unwrap(), [other]);
    // Another change by the other holder is no confirmation of the first, and the same person
    // twice is not two.
    let wait = set(&world, wallet, other, &listed(&[third]), any).await;
    assert_eq!(wait.unwrap(), [owner]);
    let wait = set(&world, wallet, other, &listed(&[third]), any).await;
    assert_eq!(wait.unwrap(), [owner]);
    assert_eq!(beside(&world), as_it_was);
    // Any one raises at once, which voids what was confirmed before.
    let all = set(&world, wallet, owner, &listed(&[]), WalletSigning::All).await;
    assert_eq!(all.unwrap(), NOBODY);
    let wait = set(&world, wallet, other, &both, any).await;
    assert_eq!(wait.unwrap(), [owner]);
    let done = set(&world, wallet, owner, &both, any).await;
    assert_eq!(done.unwrap(), NOBODY);
    // Added but not accepted: no right yet. Then the person accepts.
    accept(&world, wallet, third).await;
    // One may always leave.
    let left = set(&world, wallet, third, &listed(&[other]), any).await;
    assert_eq!(left.unwrap(), NOBODY);
}

// Verifies: WAL-042.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_else_holds_the_wallet_only_when_all_confirm_it_in_time() {
    let world = World::new().await;
    let (owner, other, stranger) = (world.party(), world.party(), world.party());
    let any = WalletSigning::AnyOne;
    let wallet = shared(&world, owner, other, any).await;
    let nobody = HolderChange::NoOther;
    let refused = set(&world, wallet, stranger, &nobody, any).await;
    assert!(
        matches!(refused, Err(Fault::General(GeneralError::NotFound))),
        "{refused:?}"
    );
    let wait = set(&world, wallet, owner, &nobody, any).await;
    assert_eq!(wait.unwrap(), [other]);
    // An empty list never means nobody.
    let kept = beside(&world);
    let same = set(&world, wallet, other, &listed(&[]), any).await;
    assert_eq!(same.unwrap(), NOBODY);
    assert_eq!(beside(&world), kept);
    // The confirmation was of the state before, and one that is too old does not count.
    let wait = set(&world, wallet, other, &nobody, any).await;
    assert_eq!(wait.unwrap(), [owner]);
    let _ = world.db.ask(
        "ALTER TABLE wallet.holder_vote DISABLE TRIGGER USER;
         UPDATE wallet.holder_vote SET voted_at = voted_at - interval '73 hours';
         ALTER TABLE wallet.holder_vote ENABLE TRIGGER USER;",
    );
    let wait = set(&world, wallet, owner, &nobody, any).await;
    assert_eq!(wait.unwrap(), [other]);
    let done = set(&world, wallet, other, &nobody, any).await;
    assert_eq!(done.unwrap(), NOBODY);
    assert_eq!(beside(&world), "");
    let gone = set(&world, wallet, other, &nobody, any).await;
    assert!(
        matches!(gone, Err(Fault::General(GeneralError::NotFound))),
        "{gone:?}"
    );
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

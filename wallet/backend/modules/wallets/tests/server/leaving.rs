// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A person who leaves, money that comes back and the levels of the cell.

use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use kit_contract::shared::closure::{ClosureParticipant, ObligationKind, op};
use kit_contract::testing::Ask;
use kit_contract::{Body, Caller, Module, Operation, enter};
use kit_db::{Cause, Constraint, DbError, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{JournalId, MovementId, PartyId, WalletId};
use ledger::{LedgerPosting, LedgerPostingLine, LedgerSide, PostRequest};
use wallets::{
    CellLevel, Fault, NativeWallets, Outbox, Place, Settings, Stops, WalletEvent, WalletPurpose,
    WalletUnclaimedState, Wallets,
};

use crate::estates::funded;
use crate::interface::Cards;
use crate::world::{World, code, money};

/// Writes this many events and then breaks.
struct Breaks(AtomicI32);

impl Outbox for Breaks {
    fn write<'t>(&'t self, _: &'t mut Tx<'_>, _: String, _: WalletEvent) -> Work<'t, (), DbError> {
        let left = self.0.fetch_sub(1, Ordering::Relaxed);
        Box::pin(async move {
            if left > 0 {
                return Ok(());
            }
            let kind = Constraint::Check;
            let name = "stopped".to_owned();
            Err(DbError::Refused { kind, name })
        })
    }
}

async fn extra(world: &World, nth: u32, party: PartyId) -> WalletId {
    let mut opening = world.main(nth, party);
    opening.purpose = WalletPurpose::Extra;
    world.open(&opening).await.unwrap().wallet_id
}

fn open_wallets(world: &World) -> String {
    let count = world
        .db
        .ask("SELECT count(*) FROM wallet.wallet WHERE state <> 'closed'");
    count.trim().to_owned()
}

/// What is tied to every wallet of the person that is open.
async fn ties_of(world: &World, party: PartyId) -> Result<wallets::Ties, GeneralError> {
    let owned = world.db.ask(&format!(
        "SELECT string_agg(encode(uuid_send(id), 'hex'), ' ') FROM wallet.wallet \
         WHERE state <> 'closed' AND owner_ref = '{party}'"
    ));
    let id = |hex: &str| {
        let bytes = u128::from_str_radix(hex, 16).unwrap().to_be_bytes();
        WalletId::from_bytes(bytes).unwrap()
    };
    let owned: Vec<WalletId> = owned.split_whitespace().map(id).collect();
    world.wallets.ties(&owned, None).await
}

async fn close_all(world: &World, party: PartyId) -> Result<usize, Fault> {
    let ties = ties_of(world, party).await.map_err(Fault::General)?;
    world
        .run(async |w, tx| w.close_all(tx, party, &ties).await)
        .await
}

fn free(world: &World) -> Wallets {
    world.wallets.clone().with_uses(Arc::new(Cards(false)))
}

// Verifies: WAL-082, WAL-081.
#[tokio::test(flavor = "multi_thread")]
async fn a_person_leaves_with_every_wallet_or_none() {
    let mut world = World::new().await;
    let (party, wallet) = funded(&world, 1, 10).await;
    let second = extra(&world, 2, party).await;
    // While the uses are unknown nothing is listed as free and nothing is closed.
    assert!(close_all(&world, party).await.is_err());
    world.wallets = free(&world);
    let ties = ties_of(&world, party).await;
    let ties = ties.unwrap();
    let listed = world
        .run(async |w, tx| w.obligations(tx, party, &ties).await)
        .await
        .unwrap();
    assert_eq!(
        listed.iter().map(|one| one.kind).collect::<Vec<_>>(),
        [ObligationKind::Balance]
    );
    let money_left = close_all(&world, party).await;
    assert!(
        format!("{money_left:?}").contains("ACCOUNT_NOT_EMPTY"),
        "{money_left:?}"
    );
    assert_eq!(open_wallets(&world), "2");
    let bank = Place::Account(world.bank().await);
    world
        .pay("out", Place::Wallet(wallet), bank, 10, &[])
        .await
        .unwrap();

    // A stop after each step leaves everything open; the repeat then closes all.
    let ties = ties_of(&world, party).await;
    let ties = ties.unwrap();
    let mut steps = 0;
    loop {
        let broken = Wallets::new(
            world.ledger.clone(),
            world.clock.clone(),
            world.random.clone(),
            Arc::new(Settings::new(vec![money(0).currency()])),
            Arc::new(Breaks(AtomicI32::new(steps))),
            {
                let orders: Arc<dyn Stops> = world.orders.clone();
                orders
            },
        )
        .with_levels(Arc::new(CellLevel::Normal))
        .with_uses(Arc::new(Cards(false)));
        let done = world
            .context()
            .transaction(Cause::operation("wallet.Test"), async |tx| {
                broken.close_all(tx, party, &ties).await
            })
            .await;
        match done {
            Ok(closed) => {
                assert_eq!(closed, 2);
                break;
            }
            Err(_) => assert_eq!(open_wallets(&world), "2", "after step {steps}"),
        }
        steps += 1;
    }
    assert!(steps >= 2, "{steps}");
    assert_eq!(open_wallets(&world), "0");
    assert_eq!(close_all(&world, party).await.unwrap(), 0);
    // The closed wallet stays readable for its owner, and takes nothing.
    let read = world
        .run(async |w, tx| w.balance_for(tx, party, second).await)
        .await
        .unwrap();
    assert_eq!(read.booked.minor_units(), 0);
    let late = world.pay("late", bank, Place::Wallet(wallet), 1, &[]).await;
    assert!(late.is_err());
}

// Verifies: WAL-082.
#[tokio::test(flavor = "multi_thread")]
async fn the_wallets_answer_as_a_participant_of_a_closure() {
    let mut world = World::new().await;
    world.wallets = free(&world);
    let party = PartyId::parse(crate::stage::PERSON).unwrap();
    world.open(&world.main(1, party)).await.unwrap();
    extra(&world, 2, party).await;
    let api = NativeWallets::new(world.wallets.clone());
    let call = |name: &str| {
        let operations = kit_contract::shared::closure::OPERATIONS;
        let operation = Operation::find(operations, name).unwrap();
        let ask = Ask::new(operation, Caller::System).unwrap();
        ask.from_module(Module::Onboarding).call().unwrap()
    };
    let asked = serde_json::json!({"partyId": party.to_string()});
    let (admitted, request) =
        enter::<op::ListObligations>(&call("ListObligations"), Body::new(asked)).unwrap();
    let listed = api
        .list_obligations(&mut world.context(), &admitted, request)
        .await
        .unwrap();
    assert_eq!(listed.obligations, []);
    let asked = serde_json::json!({
        "partyId": party.to_string(), "closureId": "cas_01m8qedc00e008000000000001",
    });
    for _ in 0..2 {
        let (admitted, request) =
            enter::<op::Close>(&call("Close"), Body::new(asked.clone())).unwrap();
        api.close(&mut world.context(), &admitted, request)
            .await
            .unwrap();
    }
    assert_eq!(open_wallets(&world), "0");
}

// Verifies: WAL-081.
#[tokio::test(flavor = "multi_thread")]
async fn closing_all_while_money_arrives_keeps_one_of_the_two() {
    let mut world = World::new().await;
    world.wallets = free(&world);
    let bank = Place::Account(world.bank().await);
    for nth in 1..5 {
        let (party, wallet) = funded(&world, nth, 0).await;
        let name = format!("race{nth}");
        let (closed, paid) = tokio::join!(
            close_all(&world, party),
            world.pay(&name, bank, Place::Wallet(wallet), 50, &[])
        );
        assert!(closed.is_ok() != paid.is_ok(), "{closed:?} {paid:?}");
    }
}

/// Money from the bank booked into unclaimed money, as a return for a closed wallet.
async fn came_back(world: &World, key: &str, units: i64) -> (MovementId, JournalId) {
    let bank = world.bank().await;
    let kept = world.account("2600", None).await;
    let movement = world.movement();
    let line = |account_id, side| LedgerPostingLine {
        account_id,
        side,
        amount: money(units),
    };
    let posting = LedgerPosting {
        source_key: code(key),
        movement_id: movement,
        lines: vec![
            line(bank, LedgerSide::Debit),
            line(kept, LedgerSide::Credit),
        ],
        ..world.posting()
    };
    let journal = world
        .context()
        .transaction(Cause::operation("ledger.Post"), async |tx| {
            let posting = posting.clone();
            world.ledger.post(tx, &PostRequest { posting }).await
        })
        .await
        .unwrap();
    (movement, journal.id)
}

// Verifies: WAL-083.
#[tokio::test(flavor = "multi_thread")]
async fn money_that_comes_back_for_a_closed_wallet_is_kept_as_an_item() {
    let mut world = World::new().await;
    world.wallets = free(&world);
    let (party, wallet) = funded(&world, 1, 0).await;
    let (movement, journal) = came_back(&world, "back1", 70).await;
    let take = async |movement, journal| {
        world
            .run(async |w, tx| w.returned_money(tx, wallet, movement, journal).await)
            .await
    };
    // An open wallet gets no item.
    assert!(take(movement, journal).await.is_err());
    close_all(&world, party).await.unwrap();
    assert!(take(world.movement(), journal).await.is_err());
    let item = take(movement, journal).await.unwrap();
    assert_eq!(take(movement, journal).await.unwrap(), item);
    let (again, more) = came_back(&world, "back2", 5).await;
    assert_ne!(take(again, more).await.unwrap(), item);
    let shown = world
        .run(async |w, tx| w.unclaimed_item(tx, &item).await)
        .await
        .unwrap();
    assert_eq!(shown.amount, money(70));
    assert_eq!(shown.state, WalletUnclaimedState::Kept);
    let gap = world.db.ask("SELECT wallet.unclaimed_gap('ETB')");
    assert_eq!(gap.trim(), "0");
    let heir = extra(&world, 2, party).await;
    world
        .run(async |w, tx| w.claim(tx, &item, heir, party, None).await)
        .await
        .unwrap();
    let paying = world.movement();
    world
        .run(async |w, tx| w.book_unclaimed(tx, &item, paying).await)
        .await
        .unwrap();
    assert_eq!(world.available(heir).await, 70);
}

// Verifies: WAL-090.
// Example: WAL-090/a.
#[tokio::test(flavor = "multi_thread")]
async fn in_the_level_safe_a_block_is_taken_and_nothing_is_undone() {
    let mut world = World::new().await;
    world.wallets = free(&world);
    let (party, wallet) = funded(&world, 1, 10).await;
    let (_, empty) = funded(&world, 2, 0).await;
    let block = |nth: u32| wallets::Restriction {
        id: crate::world::key(nth),
        wallet_id: wallet,
        source: wallets::WalletRestrictionSource::Guardian,
        side: wallets::WalletRestrictionSide::Outgoing,
        amount: None,
        reason_code: code("asked"),
        reason_class: code("asked"),
        order_ref: None,
        ends_at: None,
        review_on: None,
        set_by: "wallets".to_owned(),
    };
    let restrict =
        async |new: wallets::Restriction| world.run(async |w, tx| w.restrict(tx, &new).await).await;
    let first = block(90);
    restrict(first.clone()).await.unwrap();
    let normal = world.wallets.clone();
    let reduced = |result: Result<(), Fault>| {
        assert!(
            matches!(result, Err(Fault::General(GeneralError::ReducedService))),
            "{result:?}"
        );
    };
    let safe = normal.clone().with_levels(Arc::new(CellLevel::Safe));
    world.wallets = safe;
    let opened = world.open(&world.main(3, world.party())).await;
    reduced(opened.map(|_| ()));
    let guardian = wallets::WalletRestrictionSource::Guardian;
    let lifted = world
        .run(async |w, tx| w.lift(tx, &first.id, guardian, "wallets", None).await)
        .await;
    reduced(lifted);
    let woken = world
        .run(async |w, tx| w.reactivate(tx, wallet, party).await)
        .await;
    reduced(woken);
    reduced(close_all(&world, party).await.map(|_| ()));
    let ties = world.wallets.ties(&[empty], None).await.unwrap();
    let closed = world
        .run(async |w, tx| w.close(tx, empty, 1, &code("wish"), &ties).await)
        .await;
    reduced(closed);
    // The second block acts, and balances stay readable.
    let second = wallets::Restriction {
        id: crate::world::key(91),
        ..block(91)
    };
    world
        .run(async |w, tx| w.restrict(tx, &second).await)
        .await
        .unwrap();
    assert_eq!(world.available(wallet).await, 10);
    // Tightened still opens.
    world.wallets = normal.with_levels(Arc::new(CellLevel::Tightened));
    world.open(&world.main(4, world.party())).await.unwrap();
}

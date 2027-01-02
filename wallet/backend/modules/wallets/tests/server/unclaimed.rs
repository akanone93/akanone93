// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Unclaimed money on a real database: one unit is never lost and nothing is paid twice.

use std::sync::Arc;

use kit_contract::{Code, UuidText};
use kit_errors::GeneralError;
use kit_ids::{JournalId, MovementId, PartyId, StaffId, WalletId};
use wallets::{
    About, Booked, Fault, HandOver, OtherClaim, Place, Settings, WalletError, WalletEvent,
    WalletUnclaimedState, Wallets,
};

use crate::endings::Known;
use crate::world::{World, code, money};

struct Kept {
    world: World,
    party: PartyId,
    wallet: WalletId,
    item: UuidText,
}

pub(crate) fn settings() -> Settings {
    let mut settings = Settings::new(vec![money(0).currency()]);
    settings.unclaimed_after_years = 1;
    settings.hand_over = Some(HandOver {
        smallest: vec![money(10)],
        wait_days: 0,
    });
    settings
}

fn staff(world: &World) -> StaffId {
    StaffId::new(&*world.clock, &*world.random)
}

/// Another step has won.
macro_rules! taken {
    ($result:expr) => {{
        let result = $result;
        assert!(
            matches!(result, Err(Fault::General(GeneralError::ChangedMeanwhile))),
            "{result:?}"
        );
    }};
}

/// Makes the last act of every wallet this old and sweeps dormant and unclaimed ones.
async fn sweep(world: &World) -> usize {
    let age = |column: &str, days: u32| {
        let _ = world.db.ask(&format!(
            "ALTER TABLE wallet.activity DISABLE TRIGGER USER;
             UPDATE wallet.activity SET {column} = {column} - {days};
             ALTER TABLE wallet.activity ENABLE TRIGGER USER;"
        ));
    };
    age("acted_on", 800);
    world
        .run(async |w, tx| w.sweep_dormant(tx, 100, &mut Vec::new()).await)
        .await
        .unwrap();
    age("dormant_on", 400);
    world
        .run(async |w, tx| w.sweep_unclaimed(tx, 100, &mut Vec::new()).await)
        .await
        .unwrap()
}

/// A dormant wallet with this much and the item that is due for it.
pub(crate) async fn due(world: &World, nth: u32, units: i64) -> (PartyId, WalletId, UuidText) {
    let party = world.party();
    let wallet = world.open(&world.main(nth, party)).await.unwrap().wallet_id;
    let bank = Place::Account(world.bank().await);
    let name = format!("in{nth}");
    world
        .pay(&name, bank, Place::Wallet(wallet), units, &[])
        .await
        .unwrap();
    assert!(sweep(world).await >= 1);
    let heard = world.heard.0.lock().unwrap();
    let item = heard.iter().rev().find_map(|(_, event)| match event {
        WalletEvent::UnclaimedDue(due) if due.wallet_id == wallet => {
            assert_eq!(due.amount, money(units));
            Some(due.item_id.clone())
        }
        _ => None,
    });
    (party, wallet, item.unwrap())
}

async fn kept(units: i64) -> Kept {
    let world = World::with(settings()).await;
    let (party, wallet, item) = due(&world, 1, units).await;
    let movement = world.movement();
    let booked = book(&world, &item, movement).await;
    assert!(matches!(booked, Ok(Booked::Now(_))), "{booked:?}");
    Kept {
        world,
        party,
        wallet,
        item,
    }
}

pub(crate) async fn book(
    world: &World,
    item: &UuidText,
    movement: MovementId,
) -> Result<Booked, Fault> {
    world
        .run(async |w: &Wallets, tx| w.book_unclaimed(tx, item, movement).await)
        .await
}

async fn claim(
    world: &World,
    item: &UuidText,
    receiver: WalletId,
    by: PartyId,
    other: Option<&OtherClaim>,
) -> Result<(), Fault> {
    world
        .run(async |w, tx| w.claim(tx, item, receiver, by, other).await)
        .await
}

pub(crate) async fn release(world: &World, items: &[UuidText]) -> Result<(), Fault> {
    let (first, second) = (staff(world), staff(world));
    let authority = code("list-1");
    world
        .run(async |w, tx| {
            w.release_hand_over(tx, items, &authority, first, second)
                .await
        })
        .await
        .map(|_| ())
}

async fn wake(world: &World, wallet: WalletId, party: PartyId) -> Result<(), Fault> {
    let wallets = world.wallets.clone().with_identities(Arc::new(Known(true)));
    world
        .run(async |_, tx| wallets.reactivate(tx, wallet, party).await)
        .await
}

async fn state(world: &World, item: &UuidText) -> WalletUnclaimedState {
    world
        .run(async |w, tx| w.unclaimed_item(tx, item).await)
        .await
        .unwrap()
        .state
}

/// What stands in `2600` less what the items say: nothing may be lost.
fn gap(world: &World) -> i64 {
    let answer = world
        .as_module("SELECT 'gap=' || wallet.unclaimed_gap('ETB')")
        .unwrap();
    let said = answer.split("gap=").nth(1).unwrap();
    said.split_whitespace().next().unwrap().parse().unwrap()
}

fn owed(world: &World, account: &str) -> i64 {
    let booked = world.db.ask(&format!(
        "SELECT coalesce(sum(n.booked), 0) FROM ledger.account AS a
         CROSS JOIN LATERAL ledger.balance_now(a.id) AS n WHERE a.code = '{account}'"
    ));
    booked.trim().parse().unwrap()
}

// Verifies: WAL-064, WAL-065, WAL-066.
#[tokio::test(flavor = "multi_thread")]
async fn kept_money_is_paid_to_a_claim_at_most_once() {
    use WalletUnclaimedState::{Claimed, Kept as Held, Paid};
    let Kept {
        world,
        party,
        wallet,
        item,
    } = kept(100).await;
    assert_eq!((world.available(wallet).await, gap(&world)), (0, 0));
    assert_eq!(
        (owed(&world, "2600"), state(&world, &item).await),
        (100, Held)
    );
    assert_eq!(sweep(&world).await, 0);

    let stranger = world.party();
    let theirs = world
        .open(&world.main(9, stranger))
        .await
        .unwrap()
        .wallet_id;
    let foreign = claim(&world, &item, theirs, stranger, None).await;
    assert!(matches!(
        foreign,
        Err(Fault::General(GeneralError::NotFound))
    ));
    // A claim of the owner may not go to a wallet of somebody else.
    let away = claim(&world, &item, theirs, party, None).await;
    assert!(matches!(away, Err(Fault::General(GeneralError::NotFound))));
    let one = staff(&world);
    let proof = |second, documents: Vec<Code>| OtherClaim {
        decided: one,
        second,
        documents,
    };
    for short in [
        proof(one, vec![code("certificate")]),
        proof(staff(&world), Vec::new()),
    ] {
        let refused = claim(&world, &item, theirs, stranger, Some(&short)).await;
        assert!(matches!(
            refused,
            Err(Fault::Refused(WalletError::ClaimNotProven { .. }))
        ));
    }
    assert_eq!(state(&world, &item).await, Held);

    claim(&world, &item, wallet, party, None).await.unwrap();
    claim(&world, &item, wallet, party, None).await.unwrap();
    let full = proof(staff(&world), vec![code("certificate")]);
    taken!(claim(&world, &item, theirs, stranger, Some(&full)).await);
    // While the payment is not known to have failed, nothing else moves this money.
    taken!(wake(&world, wallet, party).await);
    taken!(release(&world, core::slice::from_ref(&item)).await);
    assert_eq!(state(&world, &item).await, Claimed);
    // The movement failed with nothing booked; a new claim has another booking key.
    world
        .run(async |w, tx| w.unclaimed_failed(tx, &item).await)
        .await
        .unwrap();
    assert_eq!((state(&world, &item).await, gap(&world)), (Held, 0));
    claim(&world, &item, wallet, party, None).await.unwrap();

    // Stopped and repeated, also at the same moment: one booking.
    let movement = world.movement();
    let (a, b) = tokio::join!(book(&world, &item, movement), book(&world, &item, movement));
    let mut booked = [a.unwrap(), b.unwrap()].map(|b| matches!(b, Booked::Now(_)));
    booked.sort_unstable();
    assert_eq!(booked, [false, true]);
    assert_eq!(book(&world, &item, movement).await.unwrap(), Booked::Before);
    taken!(book(&world, &item, world.movement()).await);
    let late = world
        .run(async |w, tx| w.unclaimed_failed(tx, &item).await)
        .await;
    taken!(late);
    assert_eq!(state(&world, &item).await, Paid);
    assert_eq!(world.available(wallet).await, 100);
    assert_eq!((owed(&world, "2600"), gap(&world)), (0, 0));
    refused_to_the_module(&world);
}

fn refused_to_the_module(world: &World) {
    for statement in [
        "UPDATE wallet.unclaimed SET state = 'kept'",
        "DELETE FROM wallet.unclaimed",
        "INSERT INTO wallet.unclaimed_return SELECT * FROM wallet.unclaimed_return",
    ] {
        let refused = world.as_module(statement).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
    // A step is taken only with the journal that moved exactly this money.
    let due = world.as_module(
        "SELECT wallet.booked_unclaimed(u.id, u.journal_in, u.movement_in)
         FROM wallet.unclaimed AS u",
    );
    assert!(due.unwrap_err().contains("the journal does not fit"));
    // Even the owner of the database cannot bring a paid item back.
    let again = world.db.psql(
        "wallet_owner",
        &[
            "BEGIN",
            "SELECT kit.open_cause('by-hand', sha256('a'), 'wallet.Test',
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)",
            "UPDATE wallet.unclaimed SET state = 'kept'",
        ],
    );
    assert!(again.unwrap_err().contains("this state cannot follow"));
}

// Verifies: WAL-066, WAL-067.
#[tokio::test(flavor = "multi_thread")]
async fn of_reactivation_claim_and_hand_over_one_wins() {
    let Kept {
        world,
        party,
        wallet,
        item,
    } = kept(100).await;
    for nth in 2..5 {
        let (party, wallet, item) = if nth == 2 {
            (party, wallet, item.clone())
        } else {
            let (party, wallet, item) = due(&world, nth, 100).await;
            book(&world, &item, world.movement()).await.unwrap();
            (party, wallet, item)
        };
        // The receiver is a second wallet, so that a claim does not wake the first.
        let mut extra = world.main(nth + 10, party);
        extra.purpose = wallets::WalletPurpose::Extra;
        let other = world.open(&extra).await.unwrap().wallet_id;
        let items = [item.clone()];
        let (woke, claimed, listed) = tokio::join!(
            wake(&world, wallet, party),
            claim(&world, &item, other, party, None),
            release(&world, &items),
        );
        let won = (woke.is_ok(), claimed.is_ok(), listed.is_ok());
        assert!(
            !(won.2 && (won.0 || won.1)),
            "{won:?} {woke:?} {claimed:?} {listed:?}"
        );
        assert!(won.0 || won.1 || won.2, "{won:?}");
        assert_eq!(gap(&world), 0);
    }
}

async fn reverse(world: &World, journal: JournalId, movement: MovementId) -> JournalId {
    let lines = world.db.ask(&format!(
        "SELECT string_agg(account_id::text, ',' ORDER BY side) FROM ledger.line
         WHERE journal_id = '{}'",
        crate::stage::uuid(&journal.to_string())
    ));
    let account = |text: &str| {
        let row = kit_db::IdempotencyKey::parse(text).unwrap().row();
        kit_ids::LedgerAccountId::from_bytes(*row.as_bytes()).unwrap()
    };
    let (credited, debited) = lines.trim().split_once(',').unwrap();
    let line = |account_id, side| ledger::LedgerPostingLine {
        account_id,
        side,
        amount: money(50),
    };
    let posting = ledger::LedgerPosting {
        source_key: code("back-1"),
        movement_id: movement,
        rule: code("reversal:1"),
        kind: code("reversal"),
        reverses: Some(journal),
        lines: vec![
            line(account(credited), ledger::LedgerSide::Debit),
            line(account(debited), ledger::LedgerSide::Credit),
        ],
        ..world.posting()
    };
    world
        .context()
        .transaction(kit_db::Cause::operation("ledger.Post"), async |tx| {
            let posting = posting.clone();
            world
                .ledger
                .post(tx, &ledger::PostRequest { posting })
                .await
        })
        .await
        .unwrap()
        .id
}

// Verifies: WAL-067.
#[tokio::test(flavor = "multi_thread")]
async fn an_item_is_handed_over_only_when_the_payment_is_completed() {
    use WalletUnclaimedState::{Claimed, HandedOver, Kept as Held, Paid};
    let Kept {
        world,
        party,
        wallet,
        item,
    } = kept(50).await;
    let items = [item.clone()];
    release(&world, &items).await.unwrap();
    taken!(release(&world, &items).await);
    let movement = world.movement();
    let Booked::Now(sent) = book(&world, &item, movement).await.unwrap() else {
        panic!("not booked");
    };
    // Booked to the authority is not yet completed.
    assert_eq!(
        (state(&world, &item).await, owed(&world, "2420")),
        (Held, 50)
    );
    taken!(claim(&world, &item, wallet, party, None).await);
    // The payment fails: its journal is reversed and the money is kept again.
    let back = world.movement();
    let reversal = reverse(&world, sent, back).await;
    for journal in [sent, reversal] {
        let answer = world
            .run(async |w, tx| w.unclaimed_returned(tx, &item, back, journal).await)
            .await;
        assert_eq!(answer.is_ok(), journal == reversal);
    }
    assert_eq!((state(&world, &item).await, gap(&world)), (Held, 0));

    release(&world, &items).await.unwrap();
    let movement = world.movement();
    book(&world, &item, movement).await.unwrap();
    let other = world.movement();
    let wrong = world
        .run(async |w, tx| w.hand_over_completed(tx, &item, other).await)
        .await;
    taken!(wrong);
    world
        .run(async |w, tx| w.hand_over_completed(tx, &item, movement).await)
        .await
        .unwrap();
    assert_eq!((state(&world, &item).await, gap(&world)), (HandedOver, 0));
    // It stays claimable: the claim waits until the authority has paid back.
    claim(&world, &item, wallet, party, None).await.unwrap();
    assert_eq!(state(&world, &item).await, HandedOver);
    let old = world
        .run(async |w, tx| w.unclaimed_returned(tx, &item, back, reversal).await)
        .await;
    taken!(old);
    // The authority pays back; the claim that waited is then paid, once.
    let paid_back = world.movement();
    let journal = pay_back(&world, paid_back).await;
    world
        .run(async |w, tx| w.unclaimed_returned(tx, &item, paid_back, journal).await)
        .await
        .unwrap();
    assert_eq!((state(&world, &item).await, gap(&world)), (Claimed, 0));
    let movement = world.movement();
    let booked = book(&world, &item, movement).await.unwrap();
    assert!(matches!(booked, Booked::Now(_)), "{booked:?}");
    let again = book(&world, &item, movement).await.unwrap();
    assert!(matches!(again, Booked::Before), "{again:?}");
    assert_eq!(state(&world, &item).await, Paid);
    assert_eq!((world.available(wallet).await, gap(&world)), (50, 0));
    assert_eq!(owed(&world, "2600"), 0);
}

/// The authority pays 50 back into unclaimed money.
async fn pay_back(world: &World, movement: MovementId) -> JournalId {
    let account = |code: &str| {
        let text = world.db.ask(&format!(
            "SELECT id FROM ledger.account WHERE code = '{code}' AND owner_ref IS NULL"
        ));
        let row = kit_db::IdempotencyKey::parse(text.trim()).unwrap().row();
        kit_ids::LedgerAccountId::from_bytes(*row.as_bytes()).unwrap()
    };
    let line = |account_id, side| ledger::LedgerPostingLine {
        account_id,
        side,
        amount: money(50),
    };
    let posting = ledger::LedgerPosting {
        source_key: code("paid-back-1"),
        movement_id: movement,
        kind: code("dormancy_transfer"),
        lines: vec![
            line(account("2420"), ledger::LedgerSide::Debit),
            line(account("2600"), ledger::LedgerSide::Credit),
        ],
        ..world.posting()
    };
    world
        .context()
        .transaction(kit_db::Cause::operation("ledger.Post"), async |tx| {
            let posting = posting.clone();
            world
                .ledger
                .post(tx, &ledger::PostRequest { posting })
                .await
        })
        .await
        .unwrap()
        .id
}

// Verifies: WAL-036, WAL-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_wallet_holds_up_no_other_one_in_a_sweep() {
    let world = World::new().await;
    let mut opened = Vec::new();
    for nth in 1..=2 {
        let party = world.party();
        let wallet = world.open(&world.main(nth, party)).await.unwrap();
        opened.push(wallet.wallet_id);
    }
    let _ = world.db.ask(
        "ALTER TABLE wallet.activity DISABLE TRIGGER USER;
         UPDATE wallet.activity SET acted_on = acted_on - 800;
         ALTER TABLE wallet.activity ENABLE TRIGGER USER;",
    );
    world.orders.stop(About {
        party: None,
        wallet: Some(opened[0]),
        class: None,
    });
    let skip = std::sync::Mutex::new(Vec::new());
    let sweep = async || {
        let mut passed = skip.lock().unwrap().clone();
        let count = world
            .run(async |w, tx| w.sweep_dormant(tx, 100, &mut passed).await)
            .await;
        *skip.lock().unwrap() = passed;
        count
    };
    let asleep = || {
        world
            .db
            .ask("SELECT count(*) FROM wallet.activity WHERE dormant_on IS NOT NULL")
    };
    let refused = sweep().await;
    assert!(matches!(
        refused,
        Err(Fault::General(GeneralError::StoppedForSafety))
    ));
    assert_eq!((asleep().as_str(), skip.lock().unwrap().len()), ("0", 1));
    assert_eq!(sweep().await.unwrap(), 1);
    assert_eq!(asleep(), "1");
}

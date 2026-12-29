// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Estates and the events that the wallets take.

use core::future::Future;
use core::pin::Pin;

use kit_contract::{EntityRef, UuidText};
use kit_errors::GeneralError;
use kit_events::{Definer, Envelope, Handled, News, Sender};
use kit_ids::{CellId, PartyId, StaffId, WalletId};
use kit_money::Ppm;
use wallets::{
    Booked, Fault, Parties, Place, WalletError, WalletEstateState, WalletPurpose,
    WalletShareProposal, WalletShareState,
};

use crate::world::{World, code, money};

pub(crate) fn staff(world: &World) -> StaffId {
    StaffId::new(&*world.clock, &*world.random)
}

pub(crate) async fn funded(world: &World, nth: u32, units: i64) -> (PartyId, WalletId) {
    let party = world.party();
    let wallet = world.open(&world.main(nth, party)).await.unwrap().wallet_id;
    if units > 0 {
        let bank = Place::Account(world.bank().await);
        let name = format!("in{nth}");
        world
            .pay(&name, bank, Place::Wallet(wallet), units, &[])
            .await
            .unwrap();
    }
    (party, wallet)
}

fn shares(all: &[(WalletId, i32)]) -> Vec<WalletShareProposal> {
    all.iter()
        .map(|(wallet, ppm)| WalletShareProposal {
            receiver_ref: EntityRef::parse(&wallet.to_string()).unwrap(),
            share: Ppm::new(*ppm).unwrap(),
        })
        .collect()
}

async fn release(world: &World, party: PartyId, to: &[(WalletId, i32)]) -> Result<UuidText, Fault> {
    let (first, second) = (staff(world), staff(world));
    let (to, documents) = (shares(to), [code("certificate-1")]);
    world
        .run(async |w, tx| {
            w.release_estate(tx, party, &to, &documents, first, second)
                .await
        })
        .await
}

async fn book(world: &World, estate: &UuidText, place: u16) -> Result<Booked, Fault> {
    let movement = world.movement();
    world
        .run(async |w, tx| w.book_estate(tx, estate, place, movement).await)
        .await
}

async fn died(world: &World, party: PartyId) {
    world
        .run(async |w, tx| w.party_deceased(tx, party).await)
        .await
        .unwrap();
}

fn gap(world: &World) -> String {
    let answer = world
        .as_module("SELECT 'gap=' || wallet.unclaimed_gap('ETB')")
        .unwrap();
    let said = answer.split("gap=").nth(1).unwrap();
    said.split_whitespace().next().unwrap().to_owned()
}

fn bad_shares<T: std::fmt::Debug>(result: &Result<T, Fault>) {
    assert!(
        matches!(result, Err(Fault::Refused(WalletError::SharesInvalid))),
        "{result:?}"
    );
}

fn changed<T: std::fmt::Debug>(result: &Result<T, Fault>) {
    assert!(
        matches!(result, Err(Fault::General(GeneralError::ChangedMeanwhile))),
        "{result:?}"
    );
}

async fn heirs(world: &World) -> [WalletId; 3] {
    let mut all = Vec::new();
    for nth in 2..5 {
        all.push(funded(world, nth, 0).await.1);
    }
    [all[0], all[1], all[2]]
}

// Verifies: WAL-071.
// Example: WAL-071/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_estate_is_paid_to_the_last_unit_and_each_share_once() {
    let world = World::new().await;
    let (dead, wallet) = funded(&world, 1, 9_000).await;
    let [a, b, c] = heirs(&world).await;
    let to = [(a, 500_000), (b, 300_000), (c, 200_000)];
    // Nobody is dead by the word of the staff alone.
    let alive = release(&world, dead, &to).await;
    assert!(matches!(alive, Err(Fault::General(GeneralError::NotFound))));
    died(&world, dead).await;
    for wrong in [
        &[(a, 500_000), (b, 499_999)][..],
        &[(a, 500_000), (b, 500_001)],
        &[(a, 500_000), (a, 500_000)],
        &[],
    ] {
        bad_shares(&release(&world, dead, wrong).await);
    }
    let own = release(&world, dead, &[(wallet, 1_000_000)]).await;
    assert!(matches!(own, Err(Fault::General(GeneralError::NotFound))));
    let twice = staff(&world);
    let alone = world
        .run(async |w, tx| {
            let (to, documents) = (shares(&to), [code("certificate-1")]);
            w.release_estate(tx, dead, &to, &documents, twice, twice)
                .await
        })
        .await;
    bad_shares(&alone);
    let unsigned = world
        .run(async |w, tx| {
            let (second, to) = (staff(&world), shares(&to));
            w.release_estate(tx, dead, &to, &[], twice, second).await
        })
        .await;
    bad_shares(&unsigned);

    let (one, two) = tokio::join!(release(&world, dead, &to), release(&world, dead, &to));
    assert!(one.is_ok() != two.is_ok(), "{one:?} {two:?}");
    let estate = one.or(two).unwrap();
    // No share leaves before the money is gathered.
    changed(&book(&world, &estate, 1).await);
    assert!(matches!(book(&world, &estate, 0).await, Ok(Booked::Now(_))));
    assert_eq!(
        (world.available(wallet).await, gap(&world).as_str()),
        (0, "0")
    );
    assert!(matches!(book(&world, &estate, 1).await, Ok(Booked::Now(_))));
    // The program stops and starts again: what was booked stays booked once.
    changed(&book(&world, &estate, 0).await);
    changed(&book(&world, &estate, 1).await);
    for place in 2..=3 {
        assert!(matches!(
            book(&world, &estate, place).await,
            Ok(Booked::Now(_))
        ));
    }
    let mut paid = [0; 3];
    for (nth, heir) in [a, b, c].into_iter().enumerate() {
        paid[nth] = world.available(heir).await;
    }
    assert_eq!(paid, [4_500, 2_700, 1_800]);
    let shown = world
        .run(async |w, tx| w.estate(tx, &estate).await)
        .await
        .unwrap();
    assert_eq!(shown.state, WalletEstateState::Paid);
    assert_eq!(gap(&world), "0");
}

// Verifies: WAL-071, WAL-072.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_share_stays_and_another_receiver_needs_new_signatures() {
    let world = World::new().await;
    let (dead, _) = funded(&world, 1, 100).await;
    let [a, b, c] = heirs(&world).await;
    died(&world, dead).await;
    let to = [(a, 333_333), (b, 333_333), (c, 333_334)];
    let estate = release(&world, dead, &to).await.unwrap();
    book(&world, &estate, 0).await.unwrap();
    book(&world, &estate, 1).await.unwrap();
    let failed = async |place| {
        world
            .run(async |w, tx| w.estate_failed(tx, &estate, place).await)
            .await
    };
    changed(&failed(1).await);
    changed(&release(&world, dead, &to).await);
    failed(2).await.unwrap();
    changed(&book(&world, &estate, 2).await);
    book(&world, &estate, 3).await.unwrap();
    assert_eq!(
        (world.available(a).await, world.available(c).await),
        (33, 34)
    );
    assert_eq!(gap(&world), "0");

    let mut extra = world.main(9, world.party());
    extra.purpose = WalletPurpose::Extra;
    let other = world.open(&extra).await.unwrap().wallet_id;
    // A paid share keeps its receiver, and no share changes its size.
    for wrong in [
        [(other, 333_333), (b, 333_333), (c, 333_334)],
        [(a, 333_332), (other, 333_334), (c, 333_334)],
    ] {
        bad_shares(&release(&world, dead, &wrong).await);
    }
    let again = [(a, 333_333), (other, 333_333), (c, 333_334)];
    assert_eq!(release(&world, dead, &again).await.unwrap(), estate);
    book(&world, &estate, 2).await.unwrap();
    assert_eq!(world.available(other).await, 33);
    assert_eq!(world.available(b).await, 0);
    let shown = world
        .run(async |w, tx| w.estate(tx, &estate).await)
        .await
        .unwrap();
    assert!(
        shown
            .shares
            .iter()
            .all(|s| s.state == WalletShareState::Paid)
    );

    for statement in [
        "UPDATE wallet.estate SET state = 'released'",
        "UPDATE wallet.estate_share SET receiver = receiver",
        "DELETE FROM wallet.estate_release",
    ] {
        let refused = world.as_module(statement).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
    let outside = world.db.psql(
        "wallet_owner",
        &["UPDATE wallet.estate_share SET amount = amount + 1"],
    );
    assert!(outside.is_err(), "{outside:?}");
}

const CELL: &str = "cel_01jv000000e00800000000000c";

/// What `party` says.
struct Says(Option<bool>);

impl Parties for Says {
    fn has_died<'a>(
        &'a self,
        _: PartyId,
    ) -> Pin<Box<dyn Future<Output = Option<bool>> + Send + 'a>> {
        Box::pin(core::future::ready(self.0))
    }
}

fn news(module: &str, schema: &str, name: &str, sequence: u8, data: &str) -> News {
    let text = format!(
        r#"{{"specversion":"1.0","id":"evt_01jv000000e0080000000000{sequence:02}",
        "type":"{schema}.{name}.v1","source":"{CELL}/{module}","subject":"pty_01jv000000e00800000000000a",
        "time":"2026-03-10T09:00:00.000Z","sequence":"{sequence}",
        "cause":"cau_01jv000000e00800000000000a",
        "traceparent":"00-0123456789abcdef0123456789abcdef-0123456789abcdef-01",
        "data":{data}}}"#
    );
    let envelope = Envelope::read(text.as_bytes()).unwrap();
    let definers = [Definer { module, schema }];
    Sender::new(CellId::parse(CELL).unwrap(), &definers)
        .accept(envelope)
        .unwrap()
}

// Verifies: WAL-070.
#[tokio::test(flavor = "multi_thread")]
async fn a_death_counts_once_and_only_as_party_reports_it() {
    let world = World::new().await;
    let (dead, wallet) = funded(&world, 1, 100).await;
    let data = format!(r#"{{"entityId":"{dead}","newState":"deceased"}}"#);
    let event = news("parties", "party", "statusChanged", 1, &data);
    let take = async |says| {
        let mut context = world.context();
        world
            .wallets
            .party_status_changed(&mut context, &event, &Says(says))
            .await
    };
    let bank = Place::Account(world.bank().await);
    let spend = async |name| world.pay(name, Place::Wallet(wallet), bank, 1, &[]).await;
    assert!(take(None).await.is_err());
    // A false report changes nothing.
    assert_eq!(take(Some(false)).await.unwrap(), Handled::Now(0));
    spend("a").await.unwrap();
    assert_eq!(take(Some(true)).await.unwrap(), Handled::Now(1));
    assert_eq!(take(Some(true)).await.unwrap(), Handled::Before);
    assert!(spend("b").await.is_err());
}

// Verifies: WAL-050, WAL-052.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_day_is_proven_and_the_cover_is_checked() {
    let mut world = World::new().await;
    let bank = world.bank().await;
    let mut settings = wallets::Settings::new(vec![money(0).currency()]);
    settings.safeguard_accounts = vec![(money(0).currency(), bank)];
    world.configure(settings);
    let data = r#"{"businessDate":"2026-03-10","totals":[]}"#;
    let event = news("ledger", "ledger", "dayClosed", 1, data);
    let take = async || {
        let mut context = world.context();
        world.wallets.day_closed(&mut context, &event).await
    };
    // The event is not believed before the ledger has closed the day.
    assert!(take().await.is_err());
    world.close_before("2026-03-11").await;
    assert_eq!(take().await.unwrap(), Handled::Now(1));
    assert_eq!(take().await.unwrap(), Handled::Before);
    let mut context = world.context();
    let at_start = world
        .wallets
        .check_cover(&mut context, false)
        .await
        .unwrap();
    assert_eq!(at_start.len(), 1);
    // No bank answers and no alert can be sent: the job stays to be run.
    let deadline = world.wallets.check_cover(&mut context, true).await;
    assert!(matches!(
        deadline,
        Err(Fault::General(GeneralError::FeatureDisabled))
    ));
}

// Verifies: WAL-071.
#[tokio::test(flavor = "multi_thread")]
async fn the_role_of_the_module_cannot_write_an_estate_or_a_wallet_state() {
    let world = World::new().await;
    for statement in [
        "UPDATE wallet.estate SET state = 'paid'",
        "UPDATE wallet.estate_share SET receiver = gen_random_uuid()",
        "DELETE FROM wallet.estate_release",
        "UPDATE wallet.wallet SET state = 'closed'",
    ] {
        let refused = world.as_module(statement);
        assert!(
            matches!(&refused, Err(why) if why.contains("permission denied")),
            "{statement}: {refused:?}"
        );
    }
}

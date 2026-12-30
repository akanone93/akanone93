// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The safeguarding proof on a real database, with its attacks.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use core::future::Future;
use core::pin::Pin;

use kit_contract::testing::Ask;
use kit_contract::{Body, Caller, Door, Module, Operation, Wire};
use kit_db::{DbError, Tx, Work};
use kit_errors::GeneralError;
use kit_ids::{BusinessDate, LedgerAccountId, WalletId};
use ledger::LedgerSide::{Credit, Debit};
use ledger::{LedgerPosting, LedgerPostingLine, PostRequest};
use wallets::{
    Alarm, BankBalance, BankShare, Banks, Fault, OPERATIONS, Place, Settings, WalletEvent,
    WalletProofKind, WalletProofResult, WalletSafeguardProof,
};

use crate::interface::door;
use crate::world::{World, code, money};

pub(crate) const DAY: &str = "2026-03-10";
pub(crate) const NEXT: &str = "2026-03-11";

static KEYS: AtomicU32 = AtomicU32::new(1);

fn date(text: &str) -> BusinessDate {
    BusinessDate::parse(text).unwrap()
}

pub(crate) struct Banked {
    pub(crate) world: World,
    pub(crate) a: LedgerAccountId,
    pub(crate) b: LedgerAccountId,
    pub(crate) wallet: WalletId,
    pub(crate) settings: Settings,
}

/// Two safeguarded bank accounts and a wallet with 1000 that came in through the first.
pub(crate) async fn banked() -> Banked {
    let mut world = World::new().await;
    let a = world
        .account("1000", Some("xac_01m8qedc00e0080000000000a1"))
        .await;
    let b = world
        .account("1000", Some("xac_01m8qedc00e0080000000000b1"))
        .await;
    let mut settings = Settings::new(vec![money(0).currency()]);
    settings.safeguard_accounts = vec![(money(0).currency(), a), (money(0).currency(), b)];
    world.configure(settings.clone());
    let party = world.party();
    let wallet = world.open(&world.main(1, party)).await.unwrap().wallet_id;
    let from = Place::Account(a);
    world
        .pay("in", from, Place::Wallet(wallet), 1000, &[])
        .await
        .unwrap();
    Banked {
        world,
        a,
        b,
        wallet,
        settings,
    }
}

pub(crate) async fn book(
    world: &World,
    key: &str,
    debit: LedgerAccountId,
    credit: LedgerAccountId,
    units: i64,
) {
    let line = |account_id, side| LedgerPostingLine {
        account_id,
        side,
        amount: money(units),
    };
    let posting = LedgerPosting {
        source_key: code(key),
        lines: vec![line(debit, Debit), line(credit, Credit)],
        ..world.posting()
    };
    world
        .context()
        .transaction(kit_db::Cause::operation("ledger.Post"), async |tx| {
            let posting = posting.clone();
            world.ledger.post(tx, &PostRequest { posting }).await
        })
        .await
        .unwrap();
}

pub(crate) async fn proven(world: &World, day: &str) -> Result<WalletSafeguardProof, Fault> {
    let currency = money(0).currency();
    world
        .run(async |w, tx| w.prove_day(tx, currency, date(day)).await)
        .await
}

async fn free(world: &World) -> i64 {
    let currency = money(0).currency();
    world
        .run(async |w, tx| w.free_own_money(tx, currency).await)
        .await
        .unwrap()
        .minor_units()
}

/// Hands a statement over as `settlement` does.
pub(crate) async fn statement(
    door: &crate::interface::Real,
    account: LedgerAccountId,
    day: &str,
    version: u32,
    opening: i64,
    closing: i64,
    items: serde_json::Value,
) -> Result<(), String> {
    let operation = Operation::find(OPERATIONS, "PutStatement").unwrap();
    let ask = Ask::new(operation, Caller::System).unwrap();
    let call = ask.from_module(Module::Settlement).call().unwrap();
    let call = call.with_key(crate::world::key(KEYS.fetch_add(1, Ordering::Relaxed)));
    let amount =
        |units: i64| serde_json::json!({"currencyCode": "ETB", "minorUnits": units.to_string()});
    let request = Body::new(serde_json::json!({"statement": {
        "accountId": account.to_string(), "number": "s-1", "version": version,
        "businessDate": day, "opening": amount(opening), "closing": amount(closing),
        "items": items,
    }}));
    let answer = door.call(&call, "PutStatement", request).await;
    answer.map(|_| ()).map_err(|refused| format!("{refused:?}"))
}

pub(crate) fn item(side: &str, units: i64, what: &str, named: bool) -> serde_json::Value {
    let mut item = serde_json::json!({
        "side": format!("WALLET_PROOF_SIDE_{side}"),
        "amount": {"currencyCode": "ETB", "minorUnits": units.to_string()},
        "itemDate": DAY, "code": what,
    });
    if named {
        item["reference"] = serde_json::json!("mov_01m8qedc00e008000000000005");
    }
    item
}

fn differs_told(world: &World) -> Vec<i64> {
    let heard = world.heard.0.lock().unwrap();
    heard
        .iter()
        .filter_map(|(_, event)| match event {
            WalletEvent::SafeguardingDiffers(event) => Some(event.amount.minor_units()),
            _ => None,
        })
        .collect()
}

fn outcome(proof: &WalletSafeguardProof) -> (u32, WalletProofResult, i64, i64) {
    (
        proof.version,
        proof.result,
        proof.required.minor_units(),
        proof.own_money.minor_units(),
    )
}

// Verifies: WAL-051, WAL-053.
// Example: WAL-051/a, WAL-053/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_day_is_covered_only_by_every_statement_and_without_a_gap() {
    use WalletProofResult::{Covered, Differs, Incomplete, Short};
    let banked = banked().await;
    let (a, b) = (banked.a, banked.b);
    let open = proven(&banked.world, DAY).await;
    assert!(matches!(
        open,
        Err(Fault::General(GeneralError::InvalidRequest { .. }))
    ));
    banked.world.close_before(NEXT).await;

    // Twice and at the same moment: one version, the same bytes.
    let (one, two) = tokio::join!(proven(&banked.world, DAY), proven(&banked.world, DAY));
    let (one, two) = (one.unwrap(), two.unwrap());
    assert_eq!(one.write().to_string(), two.write().to_string());
    assert_eq!(outcome(&one), (1, Incomplete, 1000, -1000));
    assert_eq!(one.missing.len(), 2);
    assert_eq!(free(&banked.world).await, 0);

    let door = door(banked.world);
    let world = &door.world;
    let none = serde_json::json!([]);
    statement(&door, a, DAY, 1, 0, 1000, none.clone())
        .await
        .unwrap();
    let still = proven(world, DAY).await.unwrap();
    assert_eq!((still.version, still.result), (2, Incomplete));
    assert_eq!(still.missing, vec![b]);
    statement(&door, b, DAY, 1, 0, 0, none.clone())
        .await
        .unwrap();
    assert_eq!(
        outcome(&proven(world, DAY).await.unwrap()),
        (3, Covered, 1000, 0)
    );
    assert_eq!(differs_told(world), Vec::<i64>::new());

    // A version counts once: other content under it is not taken.
    let changed = statement(&door, a, DAY, 1, 0, 998, none.clone()).await;
    assert!(changed.unwrap_err().contains("WLT-1064"));

    // One unit less at the bank and nothing explains it.
    statement(&door, a, DAY, 2, 0, 999, none.clone())
        .await
        .unwrap();
    assert_eq!(
        outcome(&proven(world, DAY).await.unwrap()),
        (4, Differs, 1000, -1)
    );
    assert_eq!(differs_told(world), vec![1]);
    // An item that names nothing explains nothing.
    let unnamed = serde_json::json!([item("LEDGER", 1, "transfer", false)]);
    statement(&door, a, DAY, 3, 0, 999, unnamed).await.unwrap();
    assert_eq!(proven(world, DAY).await.unwrap().result, Differs);
    // A named item explains the difference; the money is still missing.
    let named = serde_json::json!([item("LEDGER", 1, "transfer", true)]);
    statement(&door, a, DAY, 4, 0, 999, named).await.unwrap();
    assert_eq!(
        outcome(&proven(world, DAY).await.unwrap()),
        (6, Short, 1000, -1)
    );
    assert_eq!(differs_told(world), vec![1, 1, 1]);
    assert_eq!(free(world).await, 0);
    // More at the bank than owed to customers is own money.
    let own = serde_json::json!([item("STATEMENT", 25, "own", true)]);
    statement(&door, a, DAY, 5, 0, 1025, own).await.unwrap();
    assert_eq!(
        outcome(&proven(world, DAY).await.unwrap()),
        (7, Covered, 1000, 25)
    );
    assert_eq!(free(world).await, 25);

    // The next day is covered; then the day before is corrected below it and hides a gap.
    statement(
        &door,
        a,
        NEXT,
        1,
        1025,
        1025,
        serde_json::json!([item("STATEMENT", 25, "own", true)]),
    )
    .await
    .unwrap();
    statement(&door, b, NEXT, 1, 0, 0, none.clone())
        .await
        .unwrap();
    world.close_before("2026-03-12").await;
    let next = proven(world, NEXT).await.unwrap();
    assert_eq!(next.result, Covered);
    statement(&door, a, DAY, 6, 0, 1000, none).await.unwrap();
    let gap = proven(world, NEXT).await.unwrap();
    assert_eq!((gap.version, gap.result), (2, Incomplete));
    assert_eq!(gap.missing, vec![a]);
    assert_eq!(free(world).await, 0);

    only_the_database_writes_a_proof(world, a);
}

fn only_the_database_writes_a_proof(world: &World, a: LedgerAccountId) {
    // The role of the module can neither write nor change a proof.
    for statement in [
        "INSERT INTO wallet.proof SELECT * FROM wallet.proof",
        "UPDATE wallet.proof SET result = 'covered'",
        "DELETE FROM wallet.proof",
    ] {
        let refused = world.as_module(statement).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
    // And no writer at all records `covered` with less money than owed.
    let forged = world
        .db
        .psql(
            "wallet_owner",
            &[
                "BEGIN",
                "SELECT kit.open_cause('by-hand', sha256('a'), 'wallet.Test',
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)",
                "INSERT INTO wallet.proof (business_date, currency, version, kind, result,
                 statements, on_its_way_in, on_its_way_out, cover, interest_owed, required,
                 own_money, tolerance, largest_unexplained, accounts, items, missing)
             VALUES ('2026-03-10', 'ETB', 99, 'daily', 'covered', 999, 0, 0, 999, 0, 1000, -1,
                 0, 0, '[]', '[]', '[]')",
            ],
        )
        .unwrap_err();
    assert!(forged.contains("proof_covered_is_covered"), "{forged}");
    // A wallet account is no safeguarded account, and one listed twice counts once.
    let account = world.db.ask("SELECT account_id FROM wallet.wallet LIMIT 1");
    let prove = |accounts: &str| {
        world
            .as_module(&format!(
                "SELECT word || ':' || coalesce(version, 0) FROM wallet.prove('ETB',
                     '2026-03-10', 'daily', {accounts}, '{{}}', '{{}}', '{{}}', 0, 0)"
            ))
            .unwrap()
    };
    let bad = prove(&format!("ARRAY['{}'::uuid]", account.trim()));
    assert!(bad.contains("bad_account"), "{bad}");
    let id = crate::stage::uuid(&a.to_string());
    let twice = prove(&format!("ARRAY['{id}','{id}']::uuid[]"));
    assert!(twice.contains("done"), "{twice}");
    let held = world
        .db
        .ask("SELECT statements FROM wallet.proof ORDER BY made_at DESC, version DESC LIMIT 1");
    assert_eq!(held.trim(), "1000");
}

/// Banks whose balances a test sets; the second may answer for another account.
#[derive(Default)]
pub(crate) struct Told(pub(crate) Mutex<Vec<(LedgerAccountId, LedgerAccountId, i64)>>);

impl Banks for Told {
    fn balance<'a>(
        &'a self,
        account: LedgerAccountId,
    ) -> Pin<Box<dyn Future<Output = Option<BankBalance>> + Send + 'a>> {
        let told = self.0.lock().unwrap();
        let answer = told.iter().find(|(asked, ..)| *asked == account);
        let answer = answer.map(|(_, answered, units)| BankBalance {
            account: *answered,
            balance: money(*units),
        });
        Box::pin(async move { answer })
    }
}

#[derive(Default)]
struct Rung(Mutex<u32>, Mutex<Vec<BankShare>>);

impl Alarm for Rung {
    fn cover_missing<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: kit_money::Currency,
        _: BusinessDate,
    ) -> Work<'t, Option<bool>, DbError> {
        *self.0.lock().unwrap() += 1;
        Box::pin(async { Ok(Some(true)) })
    }

    fn bank_share<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        share: &'t BankShare,
        _: BusinessDate,
    ) -> Work<'t, Option<bool>, DbError> {
        self.1.lock().unwrap().push(share.clone());
        Box::pin(async { Ok(Some(true)) })
    }
}

pub(crate) async fn now(world: &World, deadline: bool) -> Result<WalletSafeguardProof, Fault> {
    let currency = money(0).currency();
    let balances = world.wallets.read_banks(currency).await;
    world
        .run(async |w, tx| {
            if deadline {
                w.cover_deadline(tx, currency, &balances).await
            } else {
                let kind = WalletProofKind::StartOfDay;
                w.prove_now(tx, currency, kind, &balances).await
            }
        })
        .await
}

// Verifies: WAL-051, WAL-052, WAL-055.
#[tokio::test(flavor = "multi_thread")]
async fn present_balances_are_covered_only_when_every_bank_answers_for_itself() {
    use WalletProofResult::{Covered, Differs, Incomplete};
    let mut banked = banked().await;
    let (a, b) = (banked.a, banked.b);
    let told = Arc::new(Told::default());
    let rung = Arc::new(Rung::default());
    // Money in transit of the last day, and money owed to a network.
    let transit = banked.world.account("1200", None).await;
    let owed = banked.world.account("2400", None).await;
    let from = Place::Account(transit);
    let to = Place::Wallet(banked.wallet);
    banked.world.pay("t", from, to, 50, &[]).await.unwrap();
    book(&banked.world, "net", a, owed, 30).await;
    let wallets = banked.world.wallets.clone();
    banked.world.wallets = wallets.clone().with_banks(told.clone());
    let world = &banked.world;

    *told.0.lock().unwrap() = vec![(a, a, 1030), (b, a, 0)];
    let proof = now(world, false).await.unwrap();
    assert_eq!((proof.result, proof.missing.clone()), (Incomplete, vec![b]));
    let unheard = now(world, true).await;
    assert!(matches!(
        unheard,
        Err(Fault::General(GeneralError::FeatureDisabled))
    ));

    *told.0.lock().unwrap() = vec![(a, a, 1030), (b, b, 0)];
    let proof = now(world, false).await.unwrap();
    assert_eq!(outcome(&proof), (2, Covered, 1050, 0));
    assert_eq!(proof.on_its_way_in.minor_units(), 50);
    assert_eq!(proof.on_its_way_out.minor_units(), 30);

    *told.0.lock().unwrap() = vec![(a, a, 1029), (b, b, 0)];
    banked.world.wallets = banked.world.wallets.clone().with_alarm(rung.clone());
    let short = now(&banked.world, true).await.unwrap();
    assert_eq!(short.result, Differs);
    assert_eq!(*rung.0.lock().unwrap(), 1);
    assert_eq!(free(&banked.world).await, 0);

    // What others owe counts only up to its age.
    let mut settings = banked.settings.clone();
    settings.safeguard_counting.transit = 0;
    banked.world.configure(settings);
    banked.world.wallets = banked.world.wallets.clone().with_banks(told.clone());
    *told.0.lock().unwrap() = vec![(a, a, 1030), (b, b, 0)];
    let old = now(&banked.world, false).await.unwrap();
    assert_eq!(old.on_its_way_in.minor_units(), 0);
    assert_eq!(old.own_money.minor_units(), -50);
    assert_eq!(old.result, WalletProofResult::Short);

    // Interest of customers is owed to them on top.
    let mut settings = banked.settings.clone();
    settings.safeguard_interest_ppm = 1_000_000;
    banked.world.configure(settings);
    let door = door(banked.world);
    let world = &door.world;
    let shown = serde_json::json!([item("STATEMENT", 5, "interest", true)]);
    let none = serde_json::json!([]);
    statement(&door, a, DAY, 1, 0, 1035, shown).await.unwrap();
    statement(&door, b, DAY, 1, 0, 0, none).await.unwrap();
    world.close_before(NEXT).await;
    let proof = proven(world, DAY).await.unwrap();
    assert_eq!(proof.interest_owed.minor_units(), 5);
    assert_eq!(proof.required.minor_units(), 1055);
    // The same item again, in a corrected statement and in that of the next day, counts once.
    let shown = serde_json::json!([item("STATEMENT", 5, "interest", true)]);
    statement(&door, a, DAY, 2, 0, 1035, shown.clone())
        .await
        .unwrap();
    assert_eq!(
        proven(world, DAY)
            .await
            .unwrap()
            .interest_owed
            .minor_units(),
        5
    );
    statement(&door, a, NEXT, 1, 1035, 1035, shown)
        .await
        .unwrap();
    statement(&door, b, NEXT, 1, 0, 0, serde_json::json!([]))
        .await
        .unwrap();
    world.close_before("2026-03-12").await;
    let proof = proven(world, NEXT).await.unwrap();
    assert_eq!(proof.interest_owed.minor_units(), 5);
    assert_eq!(proof.required.minor_units(), 1055);
}

// Verifies: WAL-096.
#[tokio::test(flavor = "multi_thread")]
async fn finance_hears_each_day_of_a_bank_that_holds_too_much() {
    let mut banked = banked().await;
    let (a, b) = (banked.a, banked.b);
    let told = Arc::new(Told::default());
    let rung = Arc::new(Rung::default());
    let mut settings = banked.settings.clone();
    settings.bank_share_max = Some(60);
    settings.safeguard_banks = vec![(a, "bank_one".to_owned()), (b, "bank_two".to_owned())];
    let ready = |banked: &mut Banked, settings: &Settings, heard: bool| {
        banked.world.configure(settings.clone());
        let wallets = banked.world.wallets.clone().with_banks(told.clone());
        banked.world.wallets = if heard {
            wallets.with_alarm(rung.clone())
        } else {
            wallets
        };
    };
    ready(&mut banked, &settings, true);
    // Sixty of a hundred is allowed, and one unit more is not.
    *told.0.lock().unwrap() = vec![(a, a, 600), (b, b, 400)];
    now(&banked.world, true).await.unwrap();
    assert!(rung.1.lock().unwrap().is_empty());
    *told.0.lock().unwrap() = vec![(a, a, 601), (b, b, 399)];
    now(&banked.world, true).await.unwrap();
    let over = BankShare {
        bank: Some("bank_one".to_owned()),
        held: money(601),
        of: money(1000),
    };
    assert_eq!(*rung.1.lock().unwrap(), [over]);
    // An account below zero makes no other share smaller.
    rung.1.lock().unwrap().clear();
    *told.0.lock().unwrap() = vec![(a, a, 1000), (b, b, -500)];
    now(&banked.world, true).await.unwrap();
    assert_eq!(rung.1.lock().unwrap().len(), 1);
    // Two accounts whose bank nobody has named count as one bank.
    rung.1.lock().unwrap().clear();
    settings.safeguard_banks.clear();
    ready(&mut banked, &settings, true);
    *told.0.lock().unwrap() = vec![(a, a, 500), (b, b, 500)];
    now(&banked.world, true).await.unwrap();
    let unnamed = rung.1.lock().unwrap().clone();
    assert_eq!(unnamed.len(), 1);
    assert_eq!(unnamed[0].bank, None);
    // The check is not done as long as nobody can be told.
    ready(&mut banked, &settings, false);
    let unheard = now(&banked.world, true).await;
    assert!(matches!(
        unheard,
        Err(Fault::General(GeneralError::FeatureDisabled))
    ));
    // Without a limit nothing is told.
    rung.1.lock().unwrap().clear();
    settings.bank_share_max = None;
    ready(&mut banked, &settings, true);
    now(&banked.world, true).await.unwrap();
    assert!(rung.1.lock().unwrap().is_empty());
}

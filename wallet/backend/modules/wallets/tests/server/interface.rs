// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface of the wallets passes its checks on a real database.

use core::future::Future;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kit_contract::suite::Bench;
use kit_contract::testing::Ask;
use kit_contract::{
    Body, Call, Caller, Declared, Door, EntityRef, Halted, Module, Operation, enter, leave,
};
use kit_db::{Cause, Work};
use kit_errors::GeneralError;
use kit_ids::{Instant, MovementId};
use wallets::{
    NativeWallets, OPERATIONS, Uses, WalletApi, WalletHoldReason, WalletObstacle, Wallets, op,
};

use crate::stage::{Made, OTHER, PERSON, sample, settings, xaf};
use crate::world::{World, intent};

/// Situations in which nothing has been changed, by their name.
type Kept = Arc<Mutex<BTreeMap<String, Vec<(Arc<World>, String)>>>>;

pub(crate) struct Real {
    pub(crate) world: Arc<World>,
    api: NativeWallets,
    before: i64,
    fingerprint: String,
    given: String,
    kept: Kept,
}

/// A situation is used again only if no row of any table differs: building one takes seconds,
/// and most checks end in a refusal or only read.
impl Drop for Real {
    fn drop(&mut self) {
        if fingerprint(&self.world) == self.fingerprint {
            let mut kept = self.kept.lock().unwrap();
            let same = kept.entry(self.given.clone()).or_default();
            same.push((self.world.clone(), self.fingerprint.clone()));
        }
    }
}

/// The interface over the wallets of a world, for tests beside the samples.
pub(crate) fn door(world: World) -> Real {
    Real {
        api: NativeWallets::new(world.wallets.clone()),
        world: Arc::new(world),
        before: 0,
        fingerprint: String::new(),
        given: String::new(),
        kept: Kept::default(),
    }
}

fn fingerprint(world: &World) -> String {
    world.db.ask(
        "SELECT md5(string_agg(query_to_xml(
                format('SELECT t::text FROM %I.%I t ORDER BY 1', schemaname, tablename),
                true, false, '')::text, '' ORDER BY schemaname, tablename))
         FROM pg_tables WHERE schemaname NOT IN ('pg_catalog', 'information_schema')",
    )
}

fn counted(world: &World) -> i64 {
    let count = world.db.ask(
        "SELECT (SELECT count(*) FROM wallet.wallet) + (SELECT count(*) FROM wallet.restriction)
            + (SELECT count(*) FROM wallet.request) + (SELECT sum(etag) FROM wallet.wallet)",
    );
    count.trim().parse().unwrap()
}

async fn held(world: &World) {
    let wallet = kit_ids::WalletId::parse(&sample("wal", "01")).unwrap();
    let movement = MovementId::parse(&sample("mov", "01")).unwrap();
    let end = Instant::parse("2099-12-08T09:15:04.120Z").unwrap();
    let intent = intent("seed:hold");
    let owner = [kit_ids::PartyId::parse(PERSON).unwrap()];
    let hold = world
        .run(async |wallets: &Wallets, tx| {
            let reason = WalletHoldReason::Card;
            wallets
                .place_hold(tx, &intent, wallet, xaf(100), movement, reason, end, &owner)
                .await
        })
        .await
        .unwrap();
    world.renamed(&hold.to_string(), &sample("hld", "01"));
    let end = Instant::parse("2026-12-08T09:15:04.120Z").unwrap();
    // The sample shows an end; a hold that waits for a decision does not end by it.
    world.hold_ends(&sample("hld", "01"), end);
}

/// Restrictions of staff and of closing on the first wallet, with the IDs of the samples.
fn blocked(world: &World) {
    let wallet = crate::stage::uuid(&sample("wal", "01"));
    let row = |end: &str, source: &str| {
        format!(
            "INSERT INTO wallet.restriction (id, wallet_id, source, side, reason_code,
                 reason_class, starts_at, review_on, set_by, cause_id)
             VALUES ('00000000-0000-4000-8000-0000000000{end}', '{wallet}', '{source}',
                 'outgoing', 'document_expired', 'documents', '2026-12-01T09:15:04.120Z',
                 '2099-01-15', 'stf_01m8qedc00e008000000000001', gen_random_uuid());"
        )
    };
    let _ = world.db.ask(&format!(
        "ALTER TABLE wallet.restriction DISABLE TRIGGER USER;
         {} {}
         ALTER TABLE wallet.restriction ENABLE TRIGGER USER;
         ALTER TABLE wallet.wallet DISABLE TRIGGER USER;
         UPDATE wallet.wallet SET etag = 2 WHERE id = '{wallet}';
         ALTER TABLE wallet.wallet ENABLE TRIGGER USER;",
        row("11", "staff"),
        row("12", "closing")
    ));
}

async fn situation(given: &str) -> World {
    let world = World::with(settings()).await;
    let shared = given == "a joint wallet of the person with another holder";
    let joint = shared || given == "a joint wallet with the owner alone";
    let first = Made {
        purpose: if joint { "joint" } else { "main" },
        signing: if joint { "any_one" } else { "single" },
        others: if shared { &[(OTHER, "active")] } else { &[] },
        ..Made::main("01", PERSON, "471930582684")
    };
    let account = world.made(&first).await;
    let other = Made {
        purpose: "extra",
        ..Made::main("02", OTHER, "100000000077")
    };
    world
        .made(&Made {
            number: "471930582296",
            ..other
        })
        .await;
    if given == "the person is asked to be a holder" || given == "a joint wallet with two holders" {
        let asked = given == "the person is asked to be a holder";
        let others = [(PERSON, if asked { "asked" } else { "active" })];
        let fourth = Made {
            purpose: "joint",
            signing: "all",
            state: if asked { "pending" } else { "active" },
            others: &others,
            ..Made::main("04", OTHER, "100000000077")
        };
        world
            .made(&Made {
                number: "471930582102",
                ..fourth
            })
            .await;
        // An invitation is answered within its time, counted from the opening.
        let _ = world.db.ask(
            "ALTER TABLE wallet.wallet DISABLE TRIGGER USER;
             UPDATE wallet.wallet SET opened_at = clock_timestamp() WHERE state = 'pending';
             ALTER TABLE wallet.wallet ENABLE TRIGGER USER;",
        );
    }
    if given == "the party has all the wallets it may have" {
        for nth in 3..7 {
            let extra = Made {
                purpose: "extra",
                ..Made::main("0a", PERSON, "")
            };
            let end = format!("0{nth}");
            let number = number(nth);
            world
                .made(&Made {
                    end: &end,
                    number: &number,
                    ..extra
                })
                .await;
        }
    }
    if given == "the wallet is dormant" {
        asleep(&world).await;
    }
    day_before(&world);
    // Both of these situations have a third wallet of the person already.
    let has_third = [
        "the wallet is dormant",
        "the party has all the wallets it may have",
    ];
    crate::stage::kept_money(&world, !has_third.contains(&given)).await;
    let bank = world.xaf_bank().await;
    world.renamed(&bank.to_string(), &sample("lac", "0a"));
    let bank = kit_ids::LedgerAccountId::parse(&sample("lac", "0a")).unwrap();
    world.paid_in(bank, account, 10_000, "02").await;
    // The sample of a card shows the card alone.
    if given != "a card uses the wallet" {
        held(&world).await;
    }
    if given == "staff have blocked outgoing money" {
        blocked(&world);
    }
    world
}

/// The third wallet, dormant.
async fn asleep(world: &World) {
    let third = Made {
        purpose: "extra",
        ..Made::main("03", PERSON, "")
    };
    world
        .made(&Made {
            number: "471930582393",
            ..third
        })
        .await;
    let third = crate::stage::uuid(&sample("wal", "03"));
    let _ = world.db.ask(&format!(
        "ALTER TABLE wallet.activity DISABLE TRIGGER USER;
         UPDATE wallet.activity SET dormant_on = current_date WHERE wallet_id = '{third}';
         ALTER TABLE wallet.activity ENABLE TRIGGER USER;
         ALTER TABLE wallet.wallet DISABLE TRIGGER USER;
         UPDATE wallet.wallet SET etag = 4 WHERE id = '{third}';
         ALTER TABLE wallet.wallet ENABLE TRIGGER USER;"
    ));
}

/// The statement of the day before that of the samples.
fn day_before(world: &World) {
    let account = crate::stage::uuid(&sample("lac", "0a"));
    let _ = world.db.ask(&format!(
        "ALTER TABLE wallet.statement DISABLE TRIGGER USER;
         INSERT INTO wallet.statement (account_id, business_date, version, currency, opening,
             closing, content, cause_id)
         VALUES ('{account}', '2026-11-30', 1, 'XAF', 0, 9000000, '{{}}', gen_random_uuid());
         ALTER TABLE wallet.statement ENABLE TRIGGER USER;"
    ));
}

/// A number with its check digits.
pub(crate) fn number(nth: u64) -> String {
    let body = 2_000_000_000 + nth;
    let check = (98 - (body * 100) % 97) % 97;
    format!("{body}{check:02}")
}

macro_rules! writes {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let name = <op::$op as Declared>::OPERATION.full_name;
        let api = &$door.api;
        let mut context = $door.world.context();
        let answer = context
            .transaction_boxed(Cause::operation(name), |tx| {
                let (admitted, request) = (&admitted, request.clone());
                Box::pin(async move {
                    let answer = WalletApi::$method(api, tx, admitted, request).await;
                    answer.map_err(|refusal| Stop(Some(refusal.pass().into())))
                })
            })
            .await
            .map_err(Stop::halted)?;
        Ok(leave(&answer))
    }};
}

/// Why a transaction of a call was not completed.
struct Stop(Option<Halted>);

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self(None)
    }
}

impl Stop {
    fn halted(self) -> Halted {
        self.0.unwrap()
    }
}

macro_rules! answers {
    ($door:expr, $call:expr, $request:expr, $op:ident, $method:ident) => {{
        let (admitted, request) = enter::<op::$op>($call, $request)?;
        let mut context = $door.world.context();
        let answer = WalletApi::$method(&$door.api, &mut context, &admitted, request)
            .await
            .map_err(|refusal| Halted::from(refusal.pass()))?;
        Ok(leave(&answer))
    }};
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        match operation {
            "Open" => answers!(self, call, request, Open, open),
            "AnswerInvitation" => {
                writes!(self, call, request, AnswerInvitation, answer_invitation)
            }
            "SetHolders" => writes!(self, call, request, SetHolders, set_holders),
            "Get" => answers!(self, call, request, Get, get),
            "List" => answers!(self, call, request, List, list),
            "GetBalance" => answers!(self, call, request, GetBalance, get_balance),
            "ListEntries" => answers!(self, call, request, ListEntries, list_entries),
            "SetRestriction" => answers!(self, call, request, SetRestriction, set_restriction),
            "LiftRestriction" => answers!(self, call, request, LiftRestriction, lift_restriction),
            "Reactivate" => writes!(self, call, request, Reactivate, reactivate),
            "Claim" => writes!(self, call, request, Claim, claim),
            "DecideClaim" => writes!(self, call, request, DecideClaim, decide_claim),
            "ReleaseEstate" => writes!(self, call, request, ReleaseEstate, release_estate),
            "ReleaseHandOver" => {
                writes!(self, call, request, ReleaseHandOver, release_hand_over)
            }
            "ListUnclaimed" => answers!(self, call, request, ListUnclaimed, list_unclaimed),
            "GetUnclaimed" => answers!(self, call, request, GetUnclaimed, get_unclaimed),
            "GetEstate" => answers!(self, call, request, GetEstate, get_estate),
            "Close" => answers!(self, call, request, Close, close),
            "PutStatement" => writes!(self, call, request, PutStatement, put_statement),
            "GetSafeguarding" => answers!(self, call, request, GetSafeguarding, get_safeguarding),
            "RunSafeguarding" => answers!(self, call, request, RunSafeguarding, run_safeguarding),
            other => panic!("no operation {other}"),
        }
    }
}

/// What a module of cards has tied to the first wallet.
pub(crate) struct Cards(pub(crate) bool);

impl Uses for Cards {
    fn of(
        &self,
        wallet: kit_ids::WalletId,
        _: Option<Module>,
    ) -> Work<'_, Vec<WalletObstacle>, GeneralError> {
        let used = self.0 && wallet.to_string() == sample("wal", "01");
        let card = WalletObstacle {
            kind: crate::world::code("card"),
            reference: Some(EntityRef::parse(&sample("crd", "01")).unwrap()),
            next_step: crate::world::code("cards/close"),
        };
        Box::pin(async move { Ok(if used { vec![card] } else { Vec::new() }) })
    }
}

#[derive(Default)]
struct Database(Kept);

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        let ready = self.0.lock().unwrap().get_mut(given).and_then(Vec::pop);
        let (world, fingerprint) = ready.unwrap_or_else(|| {
            // The changes of a situation cannot move between threads, so they are made here.
            tokio::task::block_in_place(|| {
                let world = tokio::runtime::Handle::current().block_on(situation(given));
                let made = fingerprint(&world);
                (Arc::new(world), made)
            })
        });
        let before = counted(&world);
        let cards = Cards(given == "a card uses the wallet");
        let api = NativeWallets::new(
            world
                .wallets
                .clone()
                .with_uses(Arc::new(cards))
                .with_identities(Arc::new(crate::endings::Known(true)))
                .with_banks(Arc::new(crate::stage::Bank)),
        );
        core::future::ready(Real {
            world,
            api,
            before,
            fingerprint,
            given: given.to_owned(),
            kept: self.0.clone(),
        })
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let effects = counted(&door.world) - door.before;
        core::future::ready(usize::try_from(effects).unwrap())
    }
}

/// Operations whose samples name a receiver outside the wallets, which nothing can check yet;
/// `estates.rs` proves them.
pub(crate) const LATER: [&str; 2] = ["ReleaseEstate", "GetEstate"];

/// Samples whose figures the situations do not stage; `safeguarding.rs` proves these
/// operations. Their checks of callers and approvals run as for every operation.
const NOT_STAGED: [&str; 2] = ["the latest proof", "a proof on demand"];

/// A sample of a built operation that needs the connected mode.
const CONNECTED: &str = "the last known values are marked";

/// The findings that are not about these operations and samples.
pub(crate) fn unexpected(
    findings: Vec<String>,
    cases: &str,
    later: &[&str],
    also: &[&str],
) -> Vec<String> {
    let cases: serde_json::Value = serde_json::from_str(cases).unwrap();
    let cases = cases["cases"].as_array().unwrap();
    let of_later = cases.iter().filter_map(|case| {
        let operation = case["operation"].as_str().unwrap();
        later
            .contains(&operation)
            .then(|| case["name"].as_str().unwrap())
    });
    let names: Vec<&str> = of_later.chain(also.iter().copied()).collect();
    findings
        .into_iter()
        .filter(|finding| {
            let case = names
                .iter()
                .any(|name| finding.starts_with(&format!("{name}:")));
            let whole = later
                .iter()
                .any(|operation| finding.starts_with(&format!("wallet.{operation}:")));
            !case && !whole
        })
        .collect()
}

// Verifies: WAL-020, WAL-021.
// Verifies: VER-111.
#[tokio::test(flavor = "multi_thread")]
async fn the_wallets_pass_the_checks_of_their_interface() {
    let findings = Box::pin(wallets::suite::run(&Database::default())).await;
    let [latest, demanded] = NOT_STAGED;
    let also = [CONNECTED, latest, demanded];
    let mut wrong = unexpected(findings, wallets::CASES, &LATER, &also);
    // The sample is one of staff. A module that asks for this source is refused (§15.2).
    wrong.retain(|finding| {
        !(finding.starts_with("wallet.SetRestriction: the module ")
            && finding.ends_with("is declared and refused with WLT-0005"))
    });
    assert_eq!(wrong, Vec::<String>::new());
}

// Verifies: WAL-030, WAL-032.
#[tokio::test(flavor = "multi_thread")]
async fn a_module_sets_only_the_sources_that_are_its_own() {
    let door = Database::default().stage("").await;
    let operation = Operation::find(OPERATIONS, "SetRestriction").unwrap();
    let ask = |module: Module, source: &str| {
        let ask = Ask::new(operation, Caller::System).unwrap();
        let call = ask.from_module(module).call().unwrap();
        let request = Body::new(serde_json::json!({
            "walletId": sample("wal", "01"), "source": source,
            "side": "WALLET_RESTRICTION_SIDE_BOTH",
            "reasonCode": "relationship_ends", "reasonClass": "closing",
        }));
        (call, request)
    };
    let closing = "WALLET_RESTRICTION_SOURCE_CLOSING";
    let service = "WALLET_RESTRICTION_SOURCE_SERVICE";
    for (module, source) in [(Module::Payments, closing), (Module::Agents, service)] {
        let (call, request) = ask(module, source);
        let refused = door.call(&call, "SetRestriction", request).await;
        let Err(Halted::Refused(refused)) = refused else {
            panic!("a source of another module is accepted");
        };
        assert_eq!(refused.failure.code().to_string(), "WLT-0005");
    }
    let (call, request) = ask(Module::Onboarding, closing);
    assert!(door.call(&call, "SetRestriction", request).await.is_ok());
}

impl kit_contract::suite::Stops for Database {
    fn stop_at(&self, door: &Real, nth: u32) {
        door.world.stop.arm(nth);
    }

    async fn restart(&self, _: &Real) {}
}

// Verifies: VER-051, VER-053 (F).
#[tokio::test(flavor = "multi_thread")]
async fn every_change_survives_a_stop_at_each_of_its_boundaries() {
    let built = |operation: &&Operation| !LATER.contains(&operation.name);
    let table: Vec<Operation> = OPERATIONS.iter().filter(built).copied().collect();
    let bench = &Database::default();
    let run = kit_contract::suite::stops(bench, table.leak(), wallets::CASES);
    let mut stopped = Box::pin(run).await;
    stopped
        .findings
        .retain(|finding| !NOT_STAGED.iter().any(|name| finding.starts_with(name)));
    assert_eq!(stopped.findings, Vec::<String>::new());
    // Where a change runs in the transaction of its caller, that one is the boundary.
    assert!(stopped.stops >= 4, "{stopped:?}");
}

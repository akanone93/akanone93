// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module that hands on the pass of a person may open, and for whom (W-0037, A-01).

use kit_contract::{
    ActingFor, Admitted, Assurance, Call, Caller, Channel, Code, Device, EntityRef, Hash, Module,
    Principal, Session, Wire,
};
use kit_ids::{CellId, DeviceId, Instant, PartyId, SessionId, SystemClock, SystemRandom, WalletId};
use serde_json::{Value, json};
use wallets::{ListRequest, NativeWallets, OpenRequest, Place, WalletApi, WalletError, op};

use crate::world::{World, intent, key, lines};

const AGENT: &str = "agt_01jv000000e00800000000000a";
const SHOP: &str = "mer_01jv000000e00800000000000a";
const GROUP: &str = "grp_01jv000000e00800000000000a";
const FIRMS: &str = "biz_01jv000000e00800000000000a";
const GOAL: &str = "sav_01jv000000e00800000000000a";
const APPLICATION: &str = "app_01jv000000e00800000000000a";
const SIGNERS: [&str; 2] = [
    "stf_01jv000000e00800000000000a",
    "stf_01jv000000e00800000000000b",
];

/// A module with the pass of its operation; of this person, or of somebody of the staff.
fn module(by: Module, pass: Option<&str>, person: Option<PartyId>) -> Principal {
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let mut principal = Principal::module(cell, by, by.purposes()[0]).unwrap();
    if let Some(party) = person {
        #[allow(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let session = Session::proven(
            SessionId::new(&SystemClock, &SystemRandom),
            party,
            Hash::parse(&"1".repeat(64)).unwrap(),
        );
        principal = principal
            .for_person(session, Caller::Customer, None)
            .unwrap()
            .signed_in_at(Channel::App);
    }
    match pass {
        Some(operation) => principal.under(operation).unwrap(),
        None => principal,
    }
}

/// A customer in the app.
fn person(party: PartyId) -> Principal {
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    #[allow(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let session = Session::proven(
        SessionId::new(&SystemClock, &SystemRandom),
        party,
        Hash::parse(&"1".repeat(64)).unwrap(),
    );
    let principal = Principal::person(cell, Channel::App, Caller::Customer, session, None);
    principal.unwrap().on_device(Device {
        id: DeviceId::new(&SystemClock, &SystemRandom),
        assurance: Assurance::Al3,
    })
}

fn request((kind, purpose): (&str, &str), owner: &str, evidence: &[&str]) -> OpenRequest {
    OpenRequest::accept(json!({
        "kind": format!("WALLET_KIND_{kind}"), "purpose": format!("WALLET_PURPOSE_{purpose}"),
        "currency": "ETB", "ownerRef": owner, "ownerKind": "person", "level": "level1",
        "evidence": evidence,
    }))
    .unwrap()
}

struct Bench {
    world: World,
    api: NativeWallets,
}

impl Bench {
    async fn new() -> Self {
        let world = World::new().await;
        let api = NativeWallets::new(world.wallets.clone());
        Self { world, api }
    }

    async fn open(&self, by: Principal, nth: u32, asked: OpenRequest) -> Result<WalletId, String> {
        let deadline = Instant::parse("2100-01-01T00:00:00.000Z").unwrap();
        let admitted = Admitted::<op::Open>::check(&Call::new(by, deadline).with_key(key(nth)));
        let mut context = self.world.context();
        let answer = self.api.open(&mut context, &admitted.unwrap(), asked).await;
        answer
            .map(|answer| answer.wallet.id)
            .map_err(|halt| format!("{halt:?}"))
    }

    fn count(&self) -> String {
        self.world.db.ask("SELECT count(*) FROM wallet.wallet")
    }
}

const POT: (&str, &str) = ("POT", "GOAL");
const MAIN: (&str, &str) = ("CUSTOMER", "MAIN");
const FLOAT: (&str, &str) = ("AGENT_FLOAT", "FLOAT");
const DEPOSIT: (&str, &str) = ("AGENT_FLOAT", "DEPOSIT");
const SELLER: (&str, &str) = ("MERCHANT", "MAIN");
const SHARED: (&str, &str) = ("GROUP", "GROUP");
const COMPANY: (&str, &str) = ("COMPANY", "MAIN");

// Verifies: WAL-001, WAL-003, ARC-087.
#[allow(
    clippy::too_many_lines,
    reason = "the table of who may open what is one picture"
)]
#[tokio::test(flavor = "multi_thread")]
async fn a_module_opens_only_its_own_kinds_with_the_pass_and_the_evidence() {
    let bench = Bench::new().await;
    let (me, other) = (bench.world.party(), bench.world.party());
    let (mine, theirs) = (me.to_string(), other.to_string());
    let [one, two] = SIGNERS;
    let goal = Some("savings.CreateGoal");
    let (bind, decide) = (Some("agent.BindDevice"), Some("merchant.ApproveContract"));
    let step = Some("onboarding.SubmitStep");
    let refused: &[(Principal, _, &str, &[&str])] = &[
        // No pass: the word of a program.
        (module(Module::Savings, None, Some(me)), POT, &mine, &[GOAL]),
        (module(Module::Savings, None, None), POT, &mine, &[GOAL]),
        // No evidence, and the goal of another person.
        (module(Module::Savings, goal, Some(me)), POT, &mine, &[]),
        (
            module(Module::Savings, goal, Some(me)),
            POT,
            &theirs,
            &[GOAL],
        ),
        (module(Module::Savings, goal, None), POT, &mine, &[GOAL]),
        // A kind of another module.
        (
            module(Module::Savings, goal, Some(me)),
            MAIN,
            &mine,
            &[APPLICATION],
        ),
        (module(Module::Agents, bind, Some(me)), POT, &mine, &[GOAL]),
        (
            module(Module::Onboarding, step, Some(me)),
            FLOAT,
            AGENT,
            &[one, two],
        ),
        (
            module(Module::Payments, Some("payment.PrepareBill"), Some(me)),
            MAIN,
            &mine,
            &[APPLICATION],
        ),
        // A first wallet without the application, a contract with one signature or one twice.
        (
            module(Module::Onboarding, step, Some(me)),
            MAIN,
            &mine,
            &[GOAL],
        ),
        (module(Module::Agents, bind, Some(me)), FLOAT, AGENT, &[one]),
        (
            module(Module::Agents, bind, Some(me)),
            FLOAT,
            AGENT,
            &[one, one],
        ),
        (
            module(Module::Agents, bind, Some(me)),
            DEPOSIT,
            &mine,
            &[APPLICATION],
        ),
        (
            module(Module::Merchants, decide, None),
            SELLER,
            SHOP,
            &[one],
        ),
    ];
    for (nth, (by, what, owner, evidence)) in (0..).zip(refused) {
        let refusal = bench
            .open(by.clone(), nth, request(*what, owner, evidence))
            .await;
        let refusal = refusal.unwrap_err();
        assert!(refusal.contains("OPENING_REFUSED"), "{nth}: {refusal}");
    }
    assert_eq!(bench.count(), "0");

    for (nth, by, what, owner, evidence, code) in [
        (
            20,
            module(Module::Savings, goal, Some(me)),
            POT,
            &*mine,
            vec![GOAL],
            "2010",
        ),
        (
            21,
            module(Module::Onboarding, step, Some(me)),
            MAIN,
            &mine,
            vec![APPLICATION],
            "2000",
        ),
        (
            22,
            module(Module::Agents, bind, Some(me)),
            FLOAT,
            AGENT,
            vec![one, two],
            "2100",
        ),
        (
            23,
            module(Module::Agents, bind, Some(me)),
            DEPOSIT,
            &mine,
            vec![one, two],
            "2100",
        ),
        (
            24,
            module(Module::Merchants, decide, None),
            SELLER,
            SHOP,
            vec![one, two],
            "2200",
        ),
        (
            25,
            module(Module::Savings, Some("savings.CreateGroup"), Some(me)),
            SHARED,
            GROUP,
            vec![GROUP],
            "2020",
        ),
        (
            26,
            module(Module::Business, Some("business.ConfirmUsers"), Some(me)),
            COMPANY,
            FIRMS,
            vec![APPLICATION],
            "2300",
        ),
    ] {
        let asked = request(what, owner, &evidence);
        let made = bench.open(by.clone(), nth, asked.clone()).await.unwrap();
        // The same again is the same wallet.
        assert_eq!(bench.open(by, nth, asked).await.unwrap(), made, "{what:?}");
        let row = bench.world.db.ask(&format!(
            "SELECT concat(w.opening_class, ' ', a.code) FROM wallet.wallet AS w \
             JOIN ledger.account AS a ON a.id = w.account_id WHERE w.open_key = '{}'",
            key(nth)
        ));
        assert_eq!(row, format!("pass {code}"));
    }
    assert_eq!(bench.count(), "7");
    // A second deposit or float of the same owner is the one that is there.
    let float = request(FLOAT, AGENT, &SIGNERS);
    let by = module(Module::Agents, bind, Some(me));
    bench.open(by, 30, float).await.unwrap();
    assert_eq!(bench.count(), "7");
}

// Verifies: WAL-001, SAV-001 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_money_of_a_goal_stays_with_its_owner() {
    let bench = Bench::new().await;
    let world = &bench.world;
    let (me, other) = (world.party(), world.party());
    let by = module(Module::Savings, Some("savings.CreateGoal"), Some(me));
    let asked = request(POT, &me.to_string(), &[GOAL]);
    let saved = bench.open(by, 1, asked).await.unwrap();
    let main = world.open(&world.main(2, me)).await.unwrap().wallet_id;
    let foreign = world.open(&world.main(3, other)).await.unwrap().wallet_id;
    let bank = Place::Account(world.bank().await);
    let book = async |name: &str, from: Place, to: Place| {
        let (intent, posting, all) = (intent(name), world.posting(), lines(from, to, 100));
        let both = [me, other];
        let work = async |w: &wallets::Wallets, tx: &mut kit_db::Tx<'_>| {
            w.post(tx, &intent, posting.clone(), &all, &both).await
        };
        world.run(work).await.map(drop)
    };
    let (pot, main, foreign) = (
        Place::Wallet(saved),
        Place::Wallet(main),
        Place::Wallet(foreign),
    );
    book("fund", bank, main).await.unwrap();
    book("other", bank, foreign).await.unwrap();
    book("in", main, pot).await.unwrap();
    // Interest and what the institution gives back may come in from no wallet.
    book("interest", bank, pot).await.unwrap();
    for (name, from, to) in [
        ("away", pot, foreign),
        ("from", foreign, pot),
        ("bank", pot, bank),
    ] {
        let refused = book(name, from, to).await.unwrap_err();
        let wallets::Fault::Refused(WalletError::WalletRestricted { reason_class }) = refused
        else {
            panic!("{refused:?}");
        };
        assert_eq!(reason_class.as_str(), "own_wallets_only", "{name}");
    }
    book("out", pot, main).await.unwrap();
}

/// What the evidence of an opening looks like in the request is a list of IDs.
#[test]
fn the_evidence_is_a_list_of_ids() {
    let asked: Value = request(POT, AGENT, &[GOAL]).write();
    assert_eq!(asked["evidence"], json!([GOAL]));
}

// Verifies: PTY-121.
#[tokio::test(flavor = "multi_thread")]
async fn a_helper_sees_the_wallets_of_the_owner_and_others_see_their_own() {
    let bench = Bench::new().await;
    let world = &bench.world;
    let (owner, helper) = (world.party(), world.party());
    let theirs = world.open(&world.main(1, owner)).await.unwrap().wallet_id;
    let mine = world.open(&world.main(2, helper)).await.unwrap().wallet_id;
    let seen = async |right: &str| {
        let whom = EntityRef::parse(&owner.to_string()).unwrap();
        #[allow(
            clippy::disallowed_methods,
            reason = "the test stands for the request layer"
        )]
        let acting = ActingFor::proven(whom, [Code::parse(right).unwrap()]);
        let who = person(helper).acting(acting);
        let until = Instant::parse("2100-01-01T00:00:00.000Z").unwrap();
        let admitted = Admitted::<op::List>::check(&Call::new(who, until)).unwrap();
        let asked = |party: PartyId| ListRequest::accept(json!({"partyId": party.to_string()}));
        let mut found = Vec::new();
        for party in [owner, helper] {
            let mut context = world.context();
            let list = bench
                .api
                .list(&mut context, &admitted, asked(party).unwrap())
                .await;
            let ids = list.map(|list| list.wallets.iter().map(|one| one.id).collect::<Vec<_>>());
            found.push(ids.unwrap_or_default());
        }
        found
    };
    assert_eq!(seen("help.view").await, [vec![theirs], vec![]]);
    // Whoever acts for somebody with another right sees what is their own, as before.
    assert_eq!(seen("view").await, [vec![], vec![mine]]);
}

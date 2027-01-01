// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a relationship across the programs: `onboarding` runs as itself and asks every
//! module that can hold something of a customer. Silence is never "nothing is open".

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::similar_names,
    reason = "a test of a whole program may stop"
)]

mod harness;
#[path = "harness/neighbour.rs"]
mod neighbour;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::fmt::Write as _;
use std::time::Duration;

use harness::{CAUSE, HOUSE, Installation};
use kit_contract::shared::closure;
use kit_contract::{Module, Operation, Value};
use kit_testdb::TestDb;
use neighbour::Neighbour;
use serde_json::json;

/// Nothing is open.
const FREE: &str = "pty_01jv000000e00800000000000a";
/// `savings` still holds a goal.
const OWING: &str = "pty_01jv000000e00800000000000b";
/// `lending` gives no answer that can be read.
const UNKNOWN: &str = "pty_01jv000000e00800000000000c";

const SHARED: &[&[Operation]] = &[closure::OPERATIONS];

const ENDS: &str = "ClosureParticipant.Close";

/// The modules that can hold something, with the line of the file and their operations.
const HOLDING: &[(Module, &str, &str, &[Operation])] = &[
    (
        Module::Wallets,
        "wallets",
        "WalletService",
        wallets::OPERATIONS,
    ),
    (
        Module::Movement,
        "movement",
        "MovementService",
        movement::OPERATIONS,
    ),
    (
        Module::Transfers,
        "transfers",
        "TransferService",
        transfers::OPERATIONS,
    ),
    (
        Module::Payments,
        "payments",
        "PaymentService",
        payments::OPERATIONS,
    ),
    (Module::Cards, "cards", "CardService", cards::OPERATIONS),
    (
        Module::Lending,
        "lending",
        "LendingService",
        lending::OPERATIONS,
    ),
    (
        Module::Savings,
        "savings",
        "SavingsService",
        savings::OPERATIONS,
    ),
    (Module::Agents, "agents", "AgentService", agents::OPERATIONS),
    (
        Module::Merchants,
        "merchants",
        "MerchantService",
        merchants::OPERATIONS,
    ),
    (
        Module::Business,
        "business",
        "BusinessService",
        business::OPERATIONS,
    ),
    (
        Module::Marketplace,
        "marketplace",
        "MarketService",
        marketplace::OPERATIONS,
    ),
    (
        Module::Support,
        "support",
        "SupportService",
        support::OPERATIONS,
    ),
    (Module::Trust, "trust", "TrustService", trust::OPERATIONS),
    (Module::Reach, "reach", "ReachService", reach::OPERATIONS),
];

fn wallet_of(party: &str) -> String {
    party.replace("pty_", "wal_")
}

/// What a module answers; `wallets` also keeps the restrictions that it is told.
fn answer(module: Module, operation: &str, request: &Value) -> Value {
    let party = request["partyId"].as_str().unwrap_or_default();
    match operation {
        "ClosureParticipant.ListObligations" if module == Module::Savings && party == OWING => {
            json!({"obligations": [{"kind": "OBLIGATION_KIND_OTHER",
                "action": "savings.CloseGoal"}]})
        }
        "ClosureParticipant.ListObligations" if module == Module::Lending && party == UNKNOWN => {
            json!({"obligations": "none"})
        }
        "ClosureParticipant.ListObligations" => json!({"obligations": []}),
        ENDS | "SetRestriction" | "LiftRestriction" => json!({}),
        "List" => json!({"wallets": [{"id": wallet_of(party), "kind": "WALLET_KIND_CUSTOMER",
            "partyId": party, "currency": "ETB", "number": "1", "state": "WALLET_STATE_ACTIVE",
            "blockedSides": "WALLET_SIDES_NONE", "etag": "1"}]}),
        "Get" => json!({"restrictions": [
            {"id": "00000000-0000-7000-8000-000000000001", "state": "WALLET_RESTRICTION_STATE_ACTIVE",
                "source": "WALLET_RESTRICTION_SOURCE_SERVICE", "reasonCode": "relationship_closing",
                "orderRef": "cas_01jv000000e00800000000000z"}]}),
        other => panic!("{module:?} {other}"),
    }
}

fn people(operation: &str, request: &Value) -> Value {
    assert_eq!(operation, "SetStatus");
    json!({"partyId": request["partyId"], "state": request["state"]})
}

async fn until(what: &str, own: &Installation, done: impl Fn() -> bool) {
    for _ in 0..400 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = std::fs::read_to_string(own.folder.join("log")).unwrap();
    panic!("never: {what}\n{log}");
}

/// A request of a customer whose time of waiting is over.
fn asks_to_leave(party: &str) -> String {
    format!(
        "INSERT INTO onboarding.closure (cause_id, id, party_id, initiator, reason_class, state, \
         requested_by, notice_ms, effective_at) VALUES (kit.current_cause(), \
         ('00000000-0000-7000-8000-' || lpad(to_hex(ascii(right('{party}', 1))), 12, '0'))::uuid, \
         '{party}', 'customer', 'moved', 'waiting', '{party}', 0, transaction_timestamp())"
    )
}

// Verifies: ONB-071, ONB-072, ONB-074, ONB-075, ONB-081.
#[allow(
    clippy::too_many_lines,
    reason = "one story over every module that holds something"
)]
#[tokio::test(flavor = "multi_thread")]
async fn a_relationship_ends_at_every_module_and_only_if_all_of_them_have_answered() {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let all = kit
        .into_iter()
        .chain(onboarding::MIGRATIONS.iter().copied());
    let db = TestDb::new(&all.collect::<Vec<_>>()).await;
    let limit = "SELECT kit.set_record_limit('onboarding', 1000, 2000)";
    db.psql("postgres", &["BEGIN", CAUSE, limit, "COMMIT"])
        .unwrap();
    let binary = env!("CARGO_BIN_EXE_service");
    let own = Installation::new(&db, Module::Onboarding, binary, HOUSE).await;
    let at = (&*own.folder, &own.authority);
    let (_watch, orders, key) = watch::serve(&db, &own.folder.join("watch"), &own.authority);
    std::fs::write(own.folder.join("keys/watch"), key).unwrap();
    let mut more = format!("watch.address = {orders}\n");
    let mut holding = Vec::new();
    for (module, line, service, operations) in HOLDING {
        let service: &'static str = Box::leak(format!("wallet.v1.{service}").into_boxed_str());
        let of = (*module, service, *operations);
        let module = *module;
        let says = move |operation: &str, request: &Value| answer(module, operation, request);
        let one = Neighbour::sharing(at, of, SHARED, says).await;
        writeln!(more, "{line}.address = {}", one.address).unwrap();
        holding.push((module, one));
    }
    let parties = (
        Module::Parties,
        "wallet.v1.PartyService",
        parties::OPERATIONS,
    );
    let parties = Neighbour::new(at, parties, people).await;
    let access = (
        Module::Identity,
        "wallet.v1.IdentityService",
        identity::OPERATIONS,
    );
    let access = Neighbour::new(at, access, |_, _| json!({"access": {}})).await;
    let data = (
        Module::Consent,
        "wallet.v1.ConsentService",
        consent::OPERATIONS,
    );
    let data = Neighbour::new(at, data, |_, _| json!({})).await;
    writeln!(
        more,
        "parties.address = {}\nidentity.address = {}\nconsent.address = {}",
        parties.address, access.address, data.address
    )
    .unwrap();
    let conf = own.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, before + &more).unwrap();
    for party in [FREE, OWING, UNKNOWN] {
        let asks = asks_to_leave(party);
        db.psql("postgres", &["BEGIN", CAUSE, &asks, "COMMIT"])
            .unwrap();
    }
    // The sign-in also gives the lists of ended sessions; their key is not needed here.
    let key = format!("identity 04{}\n", "0a".repeat(64));
    std::fs::write(own.folder.join("keys/lists"), key).unwrap();
    let _child = own.start();

    let state = |party: &str| {
        db.ask(&format!(
            "SELECT concat(state, ':', finished) FROM onboarding.closure WHERE party_id = '{party}'"
        ))
    };
    until("the end", &own, || state(FREE) == "closed:t").await;
    until("the refusal", &own, || {
        state(OWING).starts_with("cancelled")
    })
    .await;
    // It is settled only once no stop can still be on its way: one interval later.
    let later = format!(
        "UPDATE onboarding.closure SET cause_id = kit.current_cause(), \
         restrict_asked_at = restrict_asked_at - interval '1 hour' WHERE party_id = '{OWING}'"
    );
    db.psql("postgres", &["BEGIN", CAUSE, &later, "COMMIT"])
        .unwrap();
    until("the settlement", &own, || state(OWING) == "cancelled:t").await;

    // Every module has ended what it kept, once, and only for the one who owes nothing.
    for (module, one) in &holding {
        let ended = one.asked(ENDS);
        assert_eq!(ended.len(), 1, "{module:?}");
        assert_eq!(ended[0]["partyId"], FREE, "{module:?}");
    }
    let closed = parties.asked("SetStatus");
    assert_eq!(closed.len(), 1);
    assert_eq!(closed[0]["partyId"], FREE);
    assert_eq!(closed[0]["state"], "PARTY_STATE_CLOSED");
    assert!(
        access
            .asked("BlockAccess")
            .iter()
            .all(|one| one["partyId"] == FREE)
    );
    assert_eq!(data.asked("ConfirmClosed"), [json!({"partyId": FREE})]);

    // The wallets were stopped in both directions for this closing alone, and the stop of
    // another closing was left standing.
    let pockets = &holding[0].1;
    let stopped = pockets.asked("SetRestriction");
    assert_ne!(stopped, [] as [Value; 0]);
    for stop in &stopped {
        assert_eq!(stop["side"], "WALLET_RESTRICTION_SIDE_BOTH");
        assert!(stop["orderRef"].as_str().unwrap().starts_with("cas_"));
    }
    assert_eq!(pockets.asked("LiftRestriction"), [] as [Value; 0]);

    // Nobody knows what `lending` holds for the third one: nothing of theirs is ended.
    let lending = &holding[5].1;
    until("the question", &own, || {
        let asked = lending.asked("ClosureParticipant.ListObligations");
        asked.iter().filter(|one| one["partyId"] == UNKNOWN).count() > 1
    })
    .await;
    assert_eq!(state(UNKNOWN), "waiting:f");
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Making, limiting and removing links: repeats, late events and refusals.

use accounts::*;
use kit_contract::Caller;
use kit_contract::testing::PERSON;

use crate::world::*;

const RELATION: &str = "rel_01m8qedc00e008000000000001";
const SECOND_WALLET: &str = "wal_01m8qedc00e008000000000002";
const LIVE: &str = "SELECT count(*) FROM accounts.link WHERE status <> 'removed'";

// The event path of a link; `ACC-013` stays open for bank accounts, which no operation links.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_link_however_often_and_however_at_once_it_is_asked_for() {
    let world = World::new().await;
    tokio::join!(world.wallet(), world.wallet(), world.wallet());
    world.wallet().await;
    assert_eq!(world.number(LIVE), 1);
    assert_eq!(world.events("linked"), 1);
}

// `ACC-011` and `ACC-012` stay refused: the approval cannot be compared with the request.
#[tokio::test(flavor = "multi_thread")]
async fn linking_by_number_stays_refused_and_stores_nothing() {
    let world = World::new().await;
    world.bank_core();
    for (at, number) in [NUMBER, "000000000000"].into_iter().enumerate() {
        let request = LinkBankAccountRequest {
            account_number: kit_class::Personal::new(number.to_owned()),
        };
        let admitted =
            keyed_call::<op::LinkBankAccount>(Caller::Customer, u32::try_from(at).unwrap());
        let mut context = world.context();
        let done = world
            .module
            .link_bank_account(&mut context, &admitted, request)
            .await;
        assert_eq!(refusal(done.unwrap_err()), "WLT-0013");
    }
    assert_eq!(world.number(LIVE), 0);
    // Nor does an event link a bank account.
    let new = NewLink {
        party: kit_ids::PartyId::parse(PERSON).unwrap(),
        kind: AccountKind::BankAccount,
        id: entity(BANK),
        right: AccountRight::Owner,
        relation: None,
        currency: kit_money::Currency::parse("XAF").unwrap(),
    };
    let mut context = world.context();
    let done = context
        .transaction_boxed::<_, Failed, _>(kit_db::Cause::event("account.Opened"), |tx| {
            let (module, new) = (&world.module, &new);
            Box::pin(async move { module.linked(tx, new).await.map_err(|r| Failed(refusal(r))) })
        })
        .await;
    assert_eq!(done.unwrap_err().0, "WLT-0002");
}

// Verifies: ACC-014, ACC-015.
#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_source_is_shown_and_not_offered_for_payment() {
    let world = World::new().await;
    world.wallet().await;
    world
        .status(AccountKind::Wallet, WALLET, Some("DORM"), 10)
        .await;
    let shown = world.get(WALLET).await.unwrap().account;
    assert_eq!(format!("{:?}", shown.status), "Limited");
    assert_eq!(shown.reason_class, Some(code("dormant")));
    assert_eq!(shown.next_step, Some(code("visit_branch")));
    assert!(!shown.payable);
    assert_eq!(shown.not_payable_reason, Some(code("WLT-1753")));
    // An event of before, delivered late, and one of the same time change nothing.
    world.status(AccountKind::Wallet, WALLET, None, 5).await;
    world.status(AccountKind::Wallet, WALLET, None, 10).await;
    assert!(!world.get(WALLET).await.unwrap().account.payable);
    // A link made while the source is blocked is blocked, too.
    let friend = kit_contract::testing::OTHER_PERSON;
    world
        .linked(friend, WALLET, AccountKind::Wallet, "XAF")
        .await;
    let limited = "SELECT count(*) FROM accounts.link WHERE status = 'limited'";
    assert_eq!(world.number(limited), 2);
    world.status(AccountKind::Wallet, WALLET, None, 20).await;
    assert!(world.get(WALLET).await.unwrap().account.payable);
    // A code that no table has: the general text, and staff are told.
    world
        .status(AccountKind::Wallet, WALLET, Some("X99"), 30)
        .await;
    let shown = world.get(WALLET).await.unwrap().account;
    assert_eq!(shown.reason_class, Some(code("other")));
    assert_eq!(shown.next_step, Some(code("contact_us")));
    assert_eq!(world.fakes.state().unknown, ["X99"]);
}

// Verifies: ACC-016.
#[tokio::test(flavor = "multi_thread")]
async fn an_unlinked_account_loses_its_index_and_keeps_its_documents() {
    let world = World::new().await;
    world.bank(1);
    world.bank(2);
    let mut items = vec![item("core_1", Some(1), AccountEntryState::Completed)];
    items[0].payee_name = Some("Jane Roe".to_owned());
    world.fakes.state().history = items;
    let repair = RebuildIndexRequest {
        account_id: entity(BANK),
        reason_code: Some(code("support")),
    };
    let admitted = ask::<op::RebuildIndex>(Caller::Staff);
    let mut context = world.context();
    let done = world
        .module
        .rebuild_index(&mut context, &admitted, repair)
        .await;
    assert!(done.is_ok());
    world.moves(1, AccountEntryState::Completed);
    let receipt = GetReceiptRequest {
        movement_id: movement_id(1),
        format: AccountFormat::Pdf,
        language: None,
        position: 0,
    };
    let admitted = ask::<op::GetReceipt>(Caller::Customer);
    let done = world
        .module
        .get_receipt(&mut context, &admitted, receipt)
        .await;
    assert!(done.is_ok());

    let unlink = |id: &str| UnlinkBankAccountRequest {
        account_id: entity(id),
    };
    let other = stranger::<op::UnlinkBankAccount>();
    let refused = change!(world, unlink_bank_account, other, unlink(BANK));
    assert_eq!(refused.unwrap_err(), "WLT-0004");
    for key in 1..=2 {
        let mine = keyed_call::<op::UnlinkBankAccount>(Caller::Customer, key);
        let answer = change!(world, unlink_bank_account, mine, unlink(BANK)).unwrap();
        assert_eq!(format!("{:?}", answer.account.status), "Removed");
        assert!(!answer.account.payable);
    }
    assert_eq!(world.events("unlinked"), 1);
    assert_eq!(world.number(LIVE), 1);
    assert_eq!(
        world.number(
            "SELECT count(*) FROM accounts.entry e JOIN accounts.link l \
        ON l.row_id = e.link WHERE l.status = 'removed'"
        ),
        0
    );
    assert_eq!(
        world.number(
            "SELECT count(*) FROM accounts.term t JOIN accounts.entry e \
        ON e.id = t.entry_id JOIN accounts.link l ON l.row_id = e.link WHERE l.status = 'removed'"
        ),
        0
    );
    assert_eq!(world.number("SELECT count(*) FROM accounts.document"), 1);
    assert_eq!(world.get(BANK).await.unwrap_err(), "WLT-0004");
    // A wallet is not unlinked this way.
    world.wallet().await;
    let mine = keyed_call::<op::UnlinkBankAccount>(Caller::Customer, 3);
    let refused = change!(world, unlink_bank_account, mine, unlink(WALLET));
    assert_eq!(refused.unwrap_err(), "WLT-0002");
}

// Verifies: ACC-022, ACC-031.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_ended_relation_takes_its_links_for_good() {
    let world = World::new().await;
    let joint = || {
        world.held(
            PERSON,
            WALLET,
            AccountKind::Wallet,
            "XAF",
            AccountRight::JointHolder,
            Some(RELATION),
        )
    };
    joint().await;
    world
        .seen(
            WALLET,
            &[item("line_1", Some(1), AccountEntryState::Completed)],
        )
        .await;
    assert!(world.get(WALLET).await.is_ok());
    tokio::join!(world.ended(RELATION), joint());
    world.ended(RELATION).await;
    assert_eq!(world.number(LIVE), 0);
    assert_eq!(world.number("SELECT count(*) FROM accounts.entry"), 0);
    // The event of the relation comes again, after its end.
    joint().await;
    assert_eq!(world.number(LIVE), 0);
    assert_eq!(world.get(WALLET).await.unwrap_err(), "WLT-0004");
    // The end comes first: the late beginning makes nothing.
    let second = "rel_01m8qedc00e008000000000002";
    world.ended(second).await;
    world
        .held(
            PERSON,
            SECOND_WALLET,
            AccountKind::Wallet,
            "XAF",
            AccountRight::Viewer,
            Some(second),
        )
        .await;
    assert_eq!(world.number(LIVE), 0);
}

// Verifies: ACC-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_source_is_removed_and_not_brought_back() {
    let world = World::new().await;
    world.wallet().await;
    // The connector's table has no word for closed here: the class is written as it would be.
    world
        .status(AccountKind::Wallet, WALLET, Some("X99"), 10)
        .await;
    world
        .as_role(
            "UPDATE accounts.link SET reason_class = 'closed', \
        limited_at = transaction_timestamp() - interval '1 day'",
        )
        .unwrap();
    let mut context = world.context();
    context
        .transaction_boxed::<_, Failed, _>(kit_db::Cause::job("account.RemoveClosed"), |tx| {
            let module = &world.module;
            Box::pin(async move {
                module
                    .remove_closed(tx)
                    .await
                    .map_err(|r| Failed(refusal(r)))
            })
        })
        .await
        .map_err(|f| f.0)
        .unwrap();
    assert_eq!(world.number(LIVE), 0);
    world.wallet().await;
    assert_eq!(world.number(LIVE), 0);
}

/// The ID of a wallet by a number.
fn wallet_id(end: u32) -> String {
    format!("wal_01m8qedc00e0080000000000{end:02}")
}

const NOT_LIMITED: &str = "SELECT count(*) FROM accounts.link WHERE status <> 'limited'";

// Verifies: ACC-014, ACC-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_status_before_the_first_link_is_not_lost() {
    let world = World::new().await;
    let wallet = AccountKind::Wallet;
    world.status(wallet, WALLET, Some("DORM"), 10).await;
    // An older event, and an active one of the same time, change nothing.
    world.status(wallet, WALLET, None, 5).await;
    world.status(wallet, WALLET, None, 10).await;
    world.wallet().await;
    let shown = world.get(WALLET).await.unwrap().account;
    assert_eq!(shown.reason_class, Some(code("dormant")));
    assert_eq!(shown.next_step, Some(code("visit_branch")));
    assert!(!shown.payable);
    // A source that was freed before its first link is active, and the older block stays old.
    let second = wallet_id(2);
    world.status(wallet, &second, None, 20).await;
    world.status(wallet, &second, Some("DORM"), 15).await;
    world.linked(PERSON, &second, wallet, "XAF").await;
    assert_eq!(world.number(NOT_LIMITED), 1);
}

// Verifies: ACC-014.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_status_that_arrives_with_the_link_is_not_lost() {
    let world = World::new().await;
    for end in 1..=20 {
        let id = wallet_id(end);
        tokio::join!(
            world.status(AccountKind::Wallet, &id, Some("DORM"), 10),
            world.linked(PERSON, &id, AccountKind::Wallet, "XAF"),
        );
    }
    assert_eq!(world.number(NOT_LIMITED), 0);
}

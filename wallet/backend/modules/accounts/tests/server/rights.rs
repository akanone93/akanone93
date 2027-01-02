// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who sees and changes what: another's things by ID, viewers, ended rights and hidden ones.

use accounts::*;
use kit_class::Personal;
use kit_contract::testing::PERSON;
use kit_contract::{Caller, UuidText};

use crate::world::*;

const RELATION: &str = "rel_01m8qedc00e008000000000001";
const ENTRY: &str = "SELECT id FROM accounts.entry";

/// The person holds the wallet with `right`; it has one entry and one receipt of the movement.
async fn held(right: AccountRight) -> (World, UuidText) {
    let world = World::new().await;
    let relation = (right != AccountRight::Owner).then_some(RELATION);
    world
        .held(PERSON, WALLET, AccountKind::Wallet, "XAF", right, relation)
        .await;
    let value = reading("XAF", 9900, 10_000);
    world
        .fakes
        .state()
        .balances
        .insert(WALLET.to_owned(), value);
    let mut one = item("line_1", Some(1), AccountEntryState::Completed);
    one.payee_name = Some("Jane Roe".to_owned());
    world.seen(WALLET, &[one]).await;
    world.moves(1, AccountEntryState::Completed);
    let entry = UuidText::parse(&world.db.ask(ENTRY)).unwrap();
    (world, entry)
}

fn note(entry: &UuidText, text: &str) -> SetNoteRequest {
    SetNoteRequest {
        entry_id: entry.clone(),
        note: Some(Personal::new(text.to_owned())),
    }
}

fn entries(id: &str) -> ListEntriesRequest {
    ListEntriesRequest {
        account_id: entity(id),
        r#type: None,
        counterparty_ref: None,
        min_amount: None,
        max_amount: None,
        from_date: None,
        to_date: None,
        direction: None,
        state: None,
        category: None,
        page_size: None,
        page_token: None,
    }
}

fn receipt() -> GetReceiptRequest {
    GetReceiptRequest {
        movement_id: movement_id(1),
        format: AccountFormat::Pdf,
        language: None,
        position: 0,
    }
}

fn search(words: &str) -> SearchRequest {
    SearchRequest {
        query: Personal::new(words.to_owned()),
        page_size: None,
        page_token: None,
    }
}

/// What every operation answers to somebody without a right: the same as for nothing.
async fn refused_all(world: &World, entry: &UuidText, caller: impl Fn() -> bool) {
    let another = caller();
    macro_rules! as_them {
        ($op:ty, $number:expr) => {
            if another {
                stranger::<$op>()
            } else {
                keyed_call::<$op>(Caller::Customer, $number)
            }
        };
    }
    let mut context = world.context();
    let get = GetRequest {
        account_id: entity(WALLET),
    };
    let done = world
        .module
        .get(&mut context, &as_them!(op::Get, 1), get)
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-0004");
    let admitted = as_them!(op::ListEntries, 2);
    let done = world
        .module
        .list_entries(&mut context, &admitted, entries(WALLET))
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-0004");
    let get = GetEntryRequest {
        entry_id: entry.clone(),
    };
    let done = world
        .module
        .get_entry(&mut context, &as_them!(op::GetEntry, 3), get)
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-0004");
    let admitted = as_them!(op::GetReceipt, 4);
    let done = world
        .module
        .get_receipt(&mut context, &admitted, receipt())
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-0004");
    let admitted = as_them!(op::ListDocuments, 5);
    let request = ListDocumentsRequest {
        account_id: entity(WALLET),
        page_size: None,
        page_token: None,
    };
    let done = world
        .module
        .list_documents(&mut context, &admitted, request)
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-0004");
    let admitted = as_them!(op::SetNote, 6);
    let done = world
        .module
        .set_note(&mut context, &admitted, note(entry, "mine"));
    assert_eq!(refusal(done.await.unwrap_err()), "WLT-0004");
    let admitted = as_them!(op::Search, 7);
    let found = world
        .module
        .search(&mut context, &admitted, search("jane"))
        .await;
    assert!(found.unwrap().entries.is_empty());
    let request = SetNicknameRequest {
        account_id: entity(WALLET),
        nickname: None,
    };
    let done = change!(world, set_nickname, as_them!(op::SetNickname, 8), request);
    assert_eq!(done.unwrap_err(), "WLT-0004");
    let request = SetHiddenRequest {
        account_id: entity(WALLET),
        hidden: true,
    };
    let done = change!(world, set_hidden, as_them!(op::SetHidden, 9), request);
    assert_eq!(done.unwrap_err(), "WLT-0004");
    let request = SetOrderRequest {
        account_ids: vec![entity(WALLET)],
        on_start_ids: Vec::new(),
    };
    let done = change!(world, set_order, as_them!(op::SetOrder, 10), request);
    assert_eq!(done.unwrap_err(), "WLT-0004");
}

// Verifies: ACC-020, ACC-021.
// Example: ACC-021/a.
#[tokio::test(flavor = "multi_thread")]
async fn another_persons_account_and_entry_do_not_exist() {
    let (world, entry) = held(AccountRight::Owner).await;
    refused_all(&world, &entry, || true).await;
    let stored = "SELECT (SELECT count(*) FROM accounts.note WHERE note IS NOT NULL) \
        + (SELECT count(*) FROM accounts.document)";
    assert_eq!(world.number(stored), 0);
}

// Verifies: ACC-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_joint_holder_sees_nothing_after_the_right_has_ended() {
    let (world, entry) = held(AccountRight::JointHolder).await;
    assert!(world.get(WALLET).await.is_ok());
    let mut context = world.context();
    let admitted = ask::<op::GetReceipt>(Caller::Customer);
    let done = world
        .module
        .get_receipt(&mut context, &admitted, receipt())
        .await;
    assert!(done.is_ok());
    world.ended(RELATION).await;
    refused_all(&world, &entry, || false).await;
    let list = world.list(true).await;
    assert!(list.accounts.is_empty() && list.totals.is_empty());
}

// Verifies: ACC-020, ACC-023.
#[tokio::test(flavor = "multi_thread")]
async fn a_viewer_reads_and_changes_nothing() {
    let (world, entry) = held(AccountRight::Viewer).await;
    let shown = world.get(WALLET).await.unwrap().account;
    assert!(!shown.payable);
    assert_eq!(shown.not_payable_reason, Some(code("WLT-1754")));
    assert!(world.list(false).await.totals.is_empty());
    let mut context = world.context();
    let admitted = ask::<op::SetNote>(Caller::Customer);
    let done = world
        .module
        .set_note(&mut context, &admitted, note(&entry, "mine"))
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-1754");
    let request = SetNicknameRequest {
        account_id: entity(WALLET),
        nickname: Some(Personal::new("theirs".to_owned())),
    };
    let done = change!(
        world,
        set_nickname,
        ask::<op::SetNickname>(Caller::Customer),
        request
    );
    assert_eq!(done.unwrap_err(), "WLT-1754");
    let request = SetHiddenRequest {
        account_id: entity(WALLET),
        hidden: true,
    };
    let done = change!(
        world,
        set_hidden,
        ask::<op::SetHidden>(Caller::Customer),
        request
    );
    assert_eq!(done.unwrap_err(), "WLT-1754");
    let request = SetOrderRequest {
        account_ids: vec![entity(WALLET)],
        on_start_ids: Vec::new(),
    };
    let done = change!(
        world,
        set_order,
        ask::<op::SetOrder>(Caller::Customer),
        request
    );
    assert_eq!(done.unwrap_err(), "WLT-1754");
    let request = RequestStatementRequest {
        account_id: entity(WALLET),
        ..kit_contract::suite::request::<op::RequestStatement>(CASES, "a statement is asked for")
            .unwrap()
    };
    let admitted = ask::<op::RequestStatement>(Caller::Customer);
    let mut context = world.context();
    let done = world
        .module
        .request_statement(&mut context, &admitted, request)
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-1754");
}

// Verifies: ACC-023.
#[tokio::test(flavor = "multi_thread")]
async fn notes_and_names_stay_with_their_party() {
    let (world, entry) = held(AccountRight::Owner).await;
    let mut context = world.context();
    let admitted = ask::<op::SetNote>(Caller::Customer);
    let done = world
        .module
        .set_note(&mut context, &admitted, note(&entry, "rent"))
        .await;
    assert!(done.is_ok());
    let request = SetNicknameRequest {
        account_id: entity(WALLET),
        nickname: Some(Personal::new("home".to_owned())),
    };
    change!(
        world,
        set_nickname,
        ask::<op::SetNickname>(Caller::Customer),
        request
    )
    .unwrap();
    let get = GetEntryRequest {
        entry_id: entry.clone(),
    };
    let admitted = ask::<op::GetEntry>(Caller::Customer);
    let mine = world
        .module
        .get_entry(&mut context, &admitted, get.clone())
        .await
        .unwrap();
    assert!(mine.note.is_some() && mine.entry.counterparty_name.is_some());
    // Staff read the entry without the own words and names.
    let admitted = ask::<op::GetEntry>(Caller::Staff);
    let theirs = world
        .module
        .get_entry(&mut context, &admitted, get)
        .await
        .unwrap();
    assert!(theirs.note.is_none() && theirs.entry.counterparty_name.is_none());
    let get = GetRequest {
        account_id: entity(WALLET),
    };
    let admitted = ask::<op::Get>(Caller::Staff);
    let account = world
        .module
        .get(&mut context, &admitted, get)
        .await
        .unwrap()
        .account;
    assert!(account.nickname.is_none());
    // Nor do staff search: a search is over the words of one party.
    let admitted = ask::<op::Search>(Caller::Staff);
    let done = world
        .module
        .search(&mut context, &admitted, search("rent"))
        .await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-0004");
}

// Verifies: ACC-025.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_account_leaves_the_totals_and_stays_reachable() {
    let (world, _) = held(AccountRight::Owner).await;
    let request = SetHiddenRequest {
        account_id: entity(WALLET),
        hidden: true,
    };
    change!(
        world,
        set_hidden,
        ask::<op::SetHidden>(Caller::Customer),
        request
    )
    .unwrap();
    let list = world.list(false).await;
    assert!(list.accounts.is_empty() && list.totals.is_empty() && list.next_page_token.is_none());
    let all = world.list(true).await;
    assert_eq!(all.accounts.len(), 1);
    assert!(all.accounts[0].hidden);
    assert!(world.get(WALLET).await.is_ok());
}

// Verifies: ACC-001.
#[tokio::test(flavor = "multi_thread")]
async fn an_order_names_each_account_once_and_only_own_ones() {
    let (world, _) = held(AccountRight::Owner).await;
    let request = SetOrderRequest {
        account_ids: vec![entity(WALLET), entity(WALLET)],
        on_start_ids: Vec::new(),
    };
    let done = change!(
        world,
        set_order,
        ask::<op::SetOrder>(Caller::Customer),
        request
    );
    assert_eq!(done.unwrap_err(), "WLT-0002");
    let request = SetOrderRequest {
        account_ids: vec![entity(WALLET)],
        on_start_ids: vec![entity(BANK)],
    };
    let done = change!(
        world,
        set_order,
        ask::<op::SetOrder>(Caller::Customer),
        request
    );
    assert_eq!(done.unwrap_err(), "WLT-0004");
}

// Verifies: ARC-062.
#[tokio::test(flavor = "multi_thread")]
async fn a_foreign_and_an_unknown_account_are_refused_alike() {
    let (world, entry) = held(AccountRight::Owner).await;
    let none = "wal_01jv000000e00800000000000z";
    let count = "SELECT count(*) FROM accounts.kit_outbox";
    let before = world.number(count);
    let mut context = world.context();
    let mut told = Vec::new();
    for id in [WALLET, none] {
        let get = GetRequest {
            account_id: entity(id),
        };
        let admitted = stranger::<op::Get>();
        let done = world.module.get(&mut context, &admitted, get).await;
        let one = format!("{:?}", done.unwrap_err());
        let admitted = stranger::<op::ListEntries>();
        let done = world
            .module
            .list_entries(&mut context, &admitted, entries(id))
            .await;
        told.push((one, format!("{:?}", done.unwrap_err())));
    }
    let unknown = UuidText::parse("00000000-0000-4000-8000-00000000dead").unwrap();
    let mut third = Vec::new();
    for entry_id in [entry, unknown] {
        let admitted = stranger::<op::GetEntry>();
        let done = world
            .module
            .get_entry(&mut context, &admitted, GetEntryRequest { entry_id })
            .await;
        third.push(format!("{:?}", done.unwrap_err()));
    }
    assert_eq!(told.first(), told.last());
    assert_eq!(third.first(), third.last());
    assert_eq!(world.number(count), before);
}

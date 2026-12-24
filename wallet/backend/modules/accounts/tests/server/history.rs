// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The history index: one entry for one item, pages, filters, search and take-over.

use accounts::*;
use kit_class::Personal;
use kit_contract::{Caller, Token};

use crate::world::*;

fn entries() -> ListEntriesRequest {
    ListEntriesRequest {
        account_id: entity(WALLET),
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

async fn list(world: &World, request: ListEntriesRequest) -> Result<ListEntriesResponse, String> {
    let admitted = ask::<op::ListEntries>(Caller::Customer);
    let mut context = world.context();
    let done = world
        .module
        .list_entries(&mut context, &admitted, request)
        .await;
    done.map_err(refusal)
}

async fn search(world: &World, words: &str) -> usize {
    let request = SearchRequest {
        query: Personal::new(words.to_owned()),
        page_size: None,
        page_token: None,
    };
    let admitted = ask::<op::Search>(Caller::Customer);
    let mut context = world.context();
    let found = world.module.search(&mut context, &admitted, request).await;
    found.unwrap().entries.len()
}

async fn world() -> World {
    let world = World::new().await;
    world.wallet().await;
    world
}

/// An item booked `second` seconds before [`NOW`].
fn booked(source: &str, movement: u8, second: i64) -> Item {
    let mut one = item(source, Some(movement), AccountEntryState::Completed);
    let time = kit_ids::Instant::from_unix_millis(at(NOW).unix_millis() - second * 1000);
    one.booked_at = Some(time.unwrap());
    one
}

const COUNT: &str = "SELECT count(*) FROM accounts.entry";

// Verifies: ACC-030, ACC-031.
// Example: ACC-030/a, ACC-031/a.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_item_known_twice_is_one_entry_and_never_goes_back() {
    let world = world().await;
    let movement = item("line_1", Some(1), AccountEntryState::Completed);
    let mut core = item("core_1", Some(1), AccountEntryState::Completed);
    core.network_ref = Some("N1".to_owned());
    let mut again = item("core_2", None, AccountEntryState::Completed);
    again.network_ref = Some("N1".to_owned());
    tokio::join!(
        world.seen(WALLET, std::slice::from_ref(&movement)),
        world.seen(WALLET, std::slice::from_ref(&movement)),
    );
    world.seen(WALLET, &[core]).await;
    world.seen(WALLET, &[again]).await;
    assert_eq!(world.number(COUNT), 1);
    assert_eq!(world.events("entryAdded"), 1);
    // An older pending event, a failure and a redelivery change nothing.
    for state in [AccountEntryState::Pending, AccountEntryState::Failed] {
        world.seen(WALLET, &[item("line_1", Some(1), state)]).await;
    }
    world.seen(WALLET, std::slice::from_ref(&movement)).await;
    let listed = list(&world, entries()).await.unwrap().entries;
    assert_eq!(listed[0].state, AccountEntryState::Completed);
    assert_eq!(world.events("entryAdded"), 1);
    // A reversal goes forward and is told; the completion does not come back.
    world
        .seen(
            WALLET,
            &[item("line_1", Some(1), AccountEntryState::Reversed)],
        )
        .await;
    world.seen(WALLET, &[movement]).await;
    let listed = list(&world, entries()).await.unwrap().entries;
    assert_eq!(listed[0].state, AccountEntryState::Reversed);
    assert_eq!(world.events("entryAdded"), 2);
}

// Verifies: ACC-030.
#[tokio::test(flavor = "multi_thread")]
async fn references_that_cross_two_entries_stop_nothing() {
    let world = world().await;
    let by_movement = item("line_1", Some(1), AccountEntryState::Completed);
    let mut by_network = item("core_1", None, AccountEntryState::Completed);
    by_network.network_ref = Some("N1".to_owned());
    world.seen(WALLET, &[by_movement, by_network]).await;
    let mut both = item("core_1", Some(1), AccountEntryState::Completed);
    both.network_ref = Some("N1".to_owned());
    world.seen(WALLET, &[both]).await;
    assert_eq!(world.number(COUNT), 2);
}

// Verifies: ACC-032.
// Example: ACC-032/a.
#[tokio::test(flavor = "multi_thread")]
async fn pages_have_no_gap_and_no_repeat_while_items_arrive() {
    let world = world().await;
    let mut pending = item("line_p", Some(9), AccountEntryState::Pending);
    pending.booked_at = None;
    let mut first: Vec<Item> = (1..=4)
        .map(|n| booked(&format!("line_{n}"), n, i64::from(n)))
        .collect();
    first.push(pending);
    world.seen(WALLET, &first).await;
    let page = |token: Option<Token>| ListEntriesRequest {
        page_size: Some(2),
        page_token: token,
        ..entries()
    };
    let one = list(&world, page(None)).await.unwrap();
    assert_eq!(one.entries[0].state, AccountEntryState::Pending);
    let newer = booked("line_new", 20, 0);
    world.seen(WALLET, &[newer]).await;
    let mut seen: Vec<_> = one.entries.iter().map(|e| e.id.to_string()).collect();
    let mut token = one.next_page_token.clone();
    while let Some(mark) = token {
        let next = list(&world, page(Some(mark))).await.unwrap();
        seen.extend(next.entries.iter().map(|e| e.id.to_string()));
        token = next.next_page_token;
    }
    let all = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(
        (all, seen.len()),
        (5, 5),
        "the newer item belongs to a new first page"
    );
    // A mark that was changed, or taken to other filters, is refused.
    let mark = one.next_page_token.unwrap();
    let changed = format!("0{}", &mark.as_str()[1..]);
    let changed = if changed == mark.as_str() {
        format!("1{}", &mark.as_str()[1..])
    } else {
        changed
    };
    let refused = list(&world, page(Some(Token::parse(&changed).unwrap()))).await;
    assert_eq!(refused.unwrap_err(), "WLT-0002");
    let filtered = ListEntriesRequest {
        direction: Some(AccountDirection::In),
        ..page(Some(mark))
    };
    assert_eq!(list(&world, filtered).await.unwrap_err(), "WLT-0002");
}

// Verifies: ACC-033.
#[tokio::test(flavor = "multi_thread")]
async fn filters_combine() {
    let world = world().await;
    let mut one = booked("line_1", 1, 1);
    one.counterparty_ref = Some(entity("pty_01jv000000e00800000000000g"));
    let mut two = booked("line_2", 2, 2);
    two.amount = money("XAF", 7000);
    two.direction = AccountDirection::In;
    two.r#type = code("cash_in");
    world.seen(WALLET, &[one, two]).await;
    let count = |request| async { list(&world, request).await.unwrap().entries.len() };
    let both = ListEntriesRequest {
        r#type: Some(code("cash_in")),
        direction: Some(AccountDirection::In),
        min_amount: Some(money("XAF", 6000)),
        max_amount: Some(money("XAF", 7000)),
        state: Some(AccountEntryState::Completed),
        category: Some(code("other")),
        ..entries()
    };
    assert_eq!(count(both.clone()).await, 1);
    let none = ListEntriesRequest {
        direction: Some(AccountDirection::Out),
        ..both
    };
    assert_eq!(count(none).await, 0);
    let by = ListEntriesRequest {
        counterparty_ref: Some(entity("pty_01jv000000e00800000000000g")),
        ..entries()
    };
    assert_eq!(count(by).await, 1);
    let wrong = ListEntriesRequest {
        min_amount: Some(money("USD", 1)),
        ..entries()
    };
    assert_eq!(list(&world, wrong).await.unwrap_err(), "WLT-0002");
}

// Verifies: ACC-034.
#[tokio::test(flavor = "multi_thread")]
async fn search_finds_words_without_keeping_them_in_the_clear() {
    let world = world().await;
    let mut one = booked("line_1", 1, 1);
    one.payee_name = Some("Jane Roe".to_owned());
    world.seen(WALLET, &[one, booked("line_2", 2, 2)]).await;
    assert_eq!(search(&world, "jan").await, 1);
    assert_eq!(search(&world, "ROE jane").await, 1);
    assert_eq!(search(&world, "jane other").await, 0);
    for command in [
        "%",
        "' OR 1=1 --",
        "x'; DROP TABLE accounts.entry; --",
        "j_ne",
    ] {
        assert_eq!(search(&world, command).await, 0, "{command}");
    }
    assert_eq!(world.number(COUNT), 2);
    let clear = "SELECT count(*) FROM (SELECT concat(e.*) AS row FROM accounts.entry e \
        UNION ALL SELECT concat(n.*) FROM accounts.note n \
        UNION ALL SELECT concat(t.*) FROM accounts.term t) AS all_rows \
        WHERE row ILIKE '%jane%' OR row LIKE '%4a616e65%'";
    assert_eq!(world.number(clear), 0);
}

// Verifies: ACC-036.
#[tokio::test(flavor = "multi_thread")]
async fn a_lagging_index_says_how_far_it_is_complete_and_is_repaired() {
    let world = world().await;
    world.fakes.state().history = vec![booked("line_1", 1, 3600)];
    world.fakes.state().down = true;
    let shown = list(&world, entries()).await.unwrap();
    assert!(shown.entries.is_empty());
    assert_eq!(
        shown.as_of.unix_millis(),
        0,
        "nothing is known, and it is said"
    );
    world.fakes.state().down = false;
    // What happened before the link was made is taken in by the first list.
    let shown = list(&world, entries()).await.unwrap();
    assert_eq!(shown.entries.len(), 1);
    assert_eq!(shown.as_of, at(NOW));
}

// Verifies: ACC-035.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_period_is_produced_on_request() {
    let world = world().await;
    let mut old = booked("line_old", 1, 1);
    old.booked_at = Some(at("2024-01-15T10:00:00.000Z"));
    world.seen(WALLET, &[booked("line_new", 2, 1)]).await;
    world.fakes.state().history = vec![old];
    let day = |text: &str| Some(kit_ids::BusinessDate::parse(text).unwrap());
    let older = ListEntriesRequest {
        to_date: day("2024-01-31"),
        ..entries()
    };
    assert_eq!(list(&world, older.clone()).await.unwrap_err(), "WLT-1759");
    world.fakes.state().down = true;
    let mut context = world.context();
    world.module.prepare_older(&mut context).await.unwrap();
    assert_eq!(list(&world, older.clone()).await.unwrap_err(), "WLT-1759");
    world.fakes.state().down = false;
    world.module.prepare_older(&mut context).await.unwrap();
    assert_eq!(list(&world, older).await.unwrap().entries.len(), 1);
}

// Verifies: ACC-037.
#[tokio::test(flavor = "multi_thread")]
async fn an_entry_shows_its_movement_and_no_other() {
    let world = world().await;
    world.seen(WALLET, &[booked("line_1", 1, 1)]).await;
    let entry = list(&world, entries()).await.unwrap().entries[0].id.clone();
    let mut reversed = movement(1, AccountEntryState::Reversed);
    reversed.related = Some(movement_id(2));
    world
        .fakes
        .state()
        .movements
        .insert(MOVEMENT.to_owned(), reversed);
    let get = GetEntryRequest { entry_id: entry };
    let admitted = ask::<op::GetEntry>(Caller::Customer);
    let mut context = world.context();
    let shown = world
        .module
        .get_entry(&mut context, &admitted, get.clone())
        .await
        .unwrap();
    assert_eq!(shown.related_movement_id, Some(movement_id(2)));
    assert_eq!(shown.timeline.len(), 1);
    let other = movement(3, AccountEntryState::Completed);
    world
        .fakes
        .state()
        .movements
        .insert(MOVEMENT.to_owned(), other);
    let done = world.module.get_entry(&mut context, &admitted, get).await;
    assert_eq!(refusal(done.unwrap_err()), "WLT-0010");
}

// Verifies: ACC-038.
#[tokio::test(flavor = "multi_thread")]
async fn history_taken_over_is_marked_read_only_and_hides_nothing() {
    let world = world().await;
    let request: ImportEntriesRequest =
        kit_contract::suite::request::<op::ImportEntries>(CASES, "a batch is taken over").unwrap();
    let request = ImportEntriesRequest {
        account_id: entity(WALLET),
        ..request
    };
    let sent = request.entries.len();
    for key in 1..=2 {
        let admitted = keyed_call::<op::ImportEntries>(Caller::System, key);
        change!(world, import_entries, admitted, request.clone()).unwrap();
    }
    assert_eq!(world.number(COUNT), sent);
    assert_eq!(world.events("entryAdded"), 0, "old history is no news");
    let marked = "SELECT count(*) FROM accounts.entry WHERE taken_over \
        AND source_system IS NOT NULL AND movement_id IS NULL";
    assert_eq!(world.number(marked), sent);
    // A live entry with a reference of the old system is not swallowed.
    let source = request.entries[0].source_ref.as_str().to_owned();
    world.seen(WALLET, &[booked(&source, 5, 1)]).await;
    assert_eq!(world.number(COUNT), sent + 1);
    assert_eq!(world.events("entryAdded"), 1);
}

/// The wallet, seen by its owner and by a viewer: two links of one source.
async fn two_links() -> World {
    let world = world().await;
    let friend = kit_contract::testing::OTHER_PERSON;
    let kind = AccountKind::Wallet;
    world.linked(friend, WALLET, kind, "XAF").await;
    world
}

// Verifies: ACC-030, ACC-031.
#[tokio::test(flavor = "multi_thread")]
async fn one_call_gives_what_its_items_one_after_another_would_give() {
    use AccountEntryState::{Completed, Pending, Reversed};
    let world = two_links().await;
    let mut first = item("line_a", Some(1), Pending);
    first.payee_name = Some("Ann".to_owned());
    let mut by_movement = item("core_a", Some(1), Completed);
    by_movement.network_ref = Some("N1".to_owned());
    by_movement.payee_name = Some("Bob".to_owned());
    let mut by_network = item("core_b", None, Completed);
    by_network.network_ref = Some("N1".to_owned());
    let mut foreign = item("line_usd", Some(2), Completed);
    foreign.amount = money("USD", 5000);
    let batch = [
        first,
        item("line_a", Some(1), Completed),
        by_movement,
        by_network,
        item("line_a", Some(1), Pending),
        item("line_a", Some(1), Reversed),
        item("line_a", Some(1), Completed),
        foreign,
        item("line_c", Some(3), Completed),
        item("line_c", Some(3), Completed),
    ];
    for _ in 0..2 {
        world.seen(WALLET, &batch).await;
        // line_a: pending, completed, reversed. line_c: once. For each of the two links.
        assert_eq!(world.number(COUNT), 4);
        assert_eq!(world.events("entryAdded"), 8);
    }
    let whole = "SELECT count(*) FROM accounts.entry WHERE state = 'reversed' \
        AND source_ref = 'line_a' AND network_ref = 'N1' AND movement_id IS NOT NULL \
        AND booked_at IS NOT NULL";
    assert_eq!(world.number(whole), 2);
    // The last name counts, and the words of both are found.
    let named = "SELECT count(*) FROM accounts.note WHERE payee_from = 'core_a'";
    assert_eq!(world.number(named), 2);
    assert_eq!(search(&world, "ann").await, 1);
    assert_eq!(search(&world, "bob").await, 1);
}

// Verifies: ACC-030, ACC-031.
#[tokio::test(flavor = "multi_thread")]
async fn five_hundred_items_are_taken_into_two_links() {
    let world = two_links().await;
    let batch = |late: AccountEntryState| -> Vec<Item> {
        (1..=500)
            .map(|n| {
                let done = AccountEntryState::Completed;
                let state = if n <= 250 { done } else { late };
                let mut one = item(&format!("line_{n}"), None, state);
                let id = format!("mov_01m8qedc00e00800000000{n:04}");
                one.movement_id = Some(kit_ids::MovementId::parse(&id).unwrap());
                one
            })
            .collect()
    };
    world.seen(WALLET, &batch(AccountEntryState::Pending)).await;
    assert_eq!(world.number(COUNT), 1000);
    assert_eq!(world.events("entryAdded"), 1000);
    world
        .seen(WALLET, &batch(AccountEntryState::Completed))
        .await;
    assert_eq!(world.number(COUNT), 1000);
    assert_eq!(world.events("entryAdded"), 1500);
    let done = "SELECT count(*) FROM accounts.entry WHERE state = 'completed'";
    assert_eq!(world.number(done), 1000);
}

// Verifies: ACC-035.
#[tokio::test]
async fn a_silent_source_holds_up_no_other_and_no_run_beyond_older_wait() {
    let world = world().await;
    let second = "wal_01m8qedc00e008000000000002";
    let owner = kit_contract::testing::PERSON;
    world
        .linked(owner, second, AccountKind::Wallet, "XAF")
        .await;
    let older = |id: &str| ListEntriesRequest {
        account_id: entity(id),
        to_date: Some(kit_ids::BusinessDate::parse("2024-01-31").unwrap()),
        ..entries()
    };
    for id in [WALLET, second] {
        assert_eq!(list(&world, older(id)).await.unwrap_err(), "WLT-1759");
    }
    let mut old = booked("line_old", 1, 1);
    old.booked_at = Some(at("2024-01-15T10:00:00.000Z"));
    world.fakes.state().history = vec![old];
    // The first in the queue is the one that never answers.
    world.fakes.state().silent = Some(WALLET.to_owned());
    let mut context = world.context();
    let mut run = Box::pin(world.module.prepare_older(&mut context));
    let other_is_ready = async {
        let ready = "SELECT count(*) FROM accounts.older WHERE ready";
        while world.number(ready) == 0 {
            tokio::time::sleep(core::time::Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        biased;
        () = other_is_ready => {}
        _ = &mut run => panic!("the silent source was given up before its time"),
    }
    assert_eq!(list(&world, older(second)).await.unwrap().entries.len(), 1);
    tokio::time::pause();
    tokio::time::advance(core::time::Duration::from_secs(301)).await;
    tokio::time::resume();
    run.await.unwrap();
    assert_eq!(list(&world, older(WALLET)).await.unwrap_err(), "WLT-1759");
    let tried = "SELECT count(*) FROM accounts.older WHERE NOT ready AND tried_at IS NOT NULL";
    assert_eq!(world.number(tried), 1);
}

// Verifies: ACC-035, ACC-036.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_is_not_whole_is_not_shown_as_the_history() {
    let world = world().await;
    let older = ListEntriesRequest {
        to_date: Some(kit_ids::BusinessDate::parse("2024-01-31").unwrap()),
        ..entries()
    };
    assert_eq!(list(&world, older.clone()).await.unwrap_err(), "WLT-1759");
    let mut foreign = booked("line_usd", 1, 1);
    foreign.amount = money("USD", 5000);
    world.fakes.state().history = vec![foreign];
    let mut context = world.context();
    world.module.prepare_older(&mut context).await.unwrap();
    assert_eq!(list(&world, older).await.unwrap_err(), "WLT-1759");
    let shown = list(&world, entries()).await.unwrap();
    assert_eq!(
        shown.as_of.unix_millis(),
        0,
        "nothing is known to be complete"
    );
}

/// A pending item made `ago` seconds before [`NOW`], with the name `Jane`.
fn pending(number: u8, ago: i64) -> Item {
    let mut one = item(
        &format!("line_p{number}"),
        Some(number),
        AccountEntryState::Pending,
    );
    let made = kit_ids::Instant::from_unix_millis(at(NOW).unix_millis() - ago * 1000);
    one.created_at = made.unwrap();
    one.payee_name = Some("Jane".to_owned());
    one
}

/// The IDs of all pages of one entry each; `between` is taken in after the page it names.
async fn walk(
    world: &World,
    state: Option<AccountEntryState>,
    between: &[(usize, Item)],
) -> Vec<String> {
    let mut seen = Vec::new();
    let mut token = None;
    for page in 1.. {
        let request = ListEntriesRequest {
            state,
            page_size: Some(1),
            page_token: token,
            ..entries()
        };
        let next = list(world, request).await.unwrap();
        seen.extend(next.entries.iter().map(|e| e.id.to_string()));
        for (after, one) in between {
            if *after == page {
                world.seen(WALLET, std::slice::from_ref(one)).await;
            }
        }
        token = next.next_page_token;
        if token.is_none() {
            break;
        }
    }
    seen
}

fn distinct(seen: &[String]) -> (usize, usize) {
    let set: std::collections::BTreeSet<_> = seen.iter().collect();
    (seen.len(), set.len())
}

// Verifies: ACC-032.
// Example: ACC-032/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_entry_that_completes_between_two_pages_is_listed_once() {
    let world = world().await;
    let old = [booked("line_1", 11, 100), booked("line_2", 12, 200)];
    world.seen(WALLET, &old).await;
    let waiting = [pending(1, 10), pending(2, 20), pending(3, 30)];
    world.seen(WALLET, &waiting).await;
    // The one shown completes with an earlier time; the next one with a time after page 1.
    let done = [
        (1, booked("line_p1", 1, 300)),
        (1, booked("line_p2", 2, -5)),
        (2, booked("line_p3", 3, 150)),
    ];
    assert_eq!(distinct(&walk(&world, None, &done).await), (5, 5));
    // A new first page has them where they are now.
    let now = list(&world, entries()).await.unwrap().entries;
    assert!(now.iter().all(|e| e.state == AccountEntryState::Completed));
    // A filter of state holds for what the first page saw.
    world.seen(WALLET, &[pending(4, 40), pending(5, 50)]).await;
    let done = [(1, booked("line_p5", 5, 1))];
    let waiting = walk(&world, Some(AccountEntryState::Pending), &done).await;
    assert_eq!(distinct(&waiting), (2, 2));
}

// Verifies: ACC-032, ACC-034.
#[tokio::test(flavor = "multi_thread")]
async fn search_pages_give_an_entry_that_completes_once() {
    let world = world().await;
    let mut old = booked("line_1", 11, 100);
    old.payee_name = Some("Jane".to_owned());
    old.created_at = old.booked_at.unwrap();
    world
        .seen(WALLET, &[old, pending(1, 10), pending(2, 20)])
        .await;
    let mut seen = Vec::new();
    let mut token = None;
    loop {
        let request = SearchRequest {
            query: Personal::new("jane".to_owned()),
            page_size: Some(1),
            page_token: token,
        };
        let admitted = ask::<op::Search>(Caller::Customer);
        let mut context = world.context();
        let found = world.module.search(&mut context, &admitted, request).await;
        let found = found.unwrap();
        seen.extend(found.entries.iter().map(|e| e.id.to_string()));
        world.seen(WALLET, &[booked("line_p1", 1, 300)]).await;
        token = found.next_page_token;
        if token.is_none() {
            break;
        }
    }
    assert_eq!(distinct(&seen), (3, 3));
}

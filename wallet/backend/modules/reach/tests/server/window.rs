// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Joining and leaving a window, blocked categories, approvals and the report of the board.

use kit_contract::{Caller, Code, Refusal};
use kit_db::{Cause, DbError, RowId};
use kit_errors::codes::general::General;
use kit_errors::codes::reach::Reach;
use kit_ids::CalendarDate;
use kit_money::{Currency, Money};
use reach::window::check_approvals;
use reach::{
    CheckMerchantCategoryRequest, GetBoardReportRequest, GetBoardReportResponse,
    LeaveWindowRequest, ReachApi, ReachContractType, ReachError, ReachWindowState,
    SwitchWindowRequest, op,
};

use crate::world::{PERSON, Products, Settings, World, call_of, module, module_with, product};

/// The terms that the person is shown for the usual window.
fn terms(settings: Settings) -> Code {
    let admitted = call_of::<op::GetWindowOffer>(Caller::Customer, 1, false);
    let module = module(settings);
    let runtime = tokio::runtime::Handle::current();
    let world = tokio::task::block_in_place(|| runtime.block_on(World::new()));
    let answer = tokio::task::block_in_place(|| {
        runtime.block_on(module.get_window_offer(
            &mut world.context(),
            &admitted,
            reach::GetWindowOfferRequest {},
        ))
    });
    answer.unwrap().products[0].terms.clone()
}

macro_rules! change {
    ($world:expr, $module:expr, $op:ty, $method:ident, $key:expr, $request:expr) => {{
        let module = &$module;
        let admitted = call_of::<$op>(Caller::Customer, $key, false);
        let admitted = &admitted;
        let request = $request;
        let mut context = $world.context();
        context
            .transaction_boxed(Cause::operation("reach.SwitchWindow"), |tx| {
                let request = request.clone();
                Box::pin(async move {
                    let answer = module.$method(tx, admitted, request).await;
                    Ok::<_, DbError>(answer.map(|a| a.state).map_err(|e| format!("{e:?}")))
                })
            })
            .await
            .unwrap()
    }};
}

fn switch(window: &str, terms: &Code) -> SwitchWindowRequest {
    SwitchWindowRequest {
        window_code: Code::parse(window).unwrap(),
        terms: terms.clone(),
    }
}

fn leave(window: &str) -> LeaveWindowRequest {
    LeaveWindowRequest {
        window_code: Code::parse(window).unwrap(),
    }
}

const EVENTS: &str = "SELECT count(*) FROM reach.kit_outbox";
const STATE: &str = "SELECT coalesce(max(state), 'no') FROM reach.membership";

// Verifies: RCH-076.
// Example: RCH-076/a.
#[tokio::test(flavor = "multi_thread")]
async fn open_interest_keeps_a_person_out_and_is_listed() {
    let world = World::new().await;
    let terms = terms(Settings::usual());
    let open = Products {
        bearing: Some(vec!["deposit"]),
        ..Products::default()
    };
    let module_open = module_with(Settings::usual(), open);
    let admitted = call_of::<op::SwitchWindow>(Caller::Customer, 1, false);
    let (module_open, admitted, request) = (&module_open, &admitted, switch("islamic", &terms));
    let refused = world
        .context()
        .transaction_boxed(Cause::operation("reach.SwitchWindow"), |tx| {
            let request = request.clone();
            Box::pin(async move {
                Ok::<_, DbError>(module_open.switch_window(tx, admitted, request).await)
            })
        })
        .await
        .unwrap();
    let Err(Refusal::Module(ReachError::WindowSwitchBlocked { products })) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(products, [Code::parse("deposit").unwrap()]);
    // What cannot be told keeps the person out too.
    let silent = Products {
        bearing: None,
        ..Products::default()
    };
    let module_silent = module_with(Settings::usual(), silent);
    let request = switch("islamic", &terms);
    let unknown = change!(
        world,
        module_silent,
        op::SwitchWindow,
        switch_window,
        2,
        request
    );
    assert!(unknown.is_err());
    assert_eq!(world.db.ask(STATE), "no");
    assert_eq!(world.count(EVENTS), 0);
}

// Verifies: RCH-076, RCH-077. Only the exact terms are joined, once; a person leaves, stays
// leaving while a product is open, and can come back.
#[tokio::test(flavor = "multi_thread")]
async fn a_window_is_joined_once_and_left_when_nothing_is_open() {
    let world = World::new().await;
    let terms = terms(Settings::usual());
    let usual = module(Settings::usual());
    let other = Code::parse("abc").unwrap();
    let request = switch("islamic", &other);
    let stale = change!(world, usual, op::SwitchWindow, switch_window, 1, request);
    let moved = General::CHANGED_MEANWHILE.code().to_string();
    assert!(stale.unwrap_err().contains(&moved));
    let absent = switch("second", &terms);
    let absent = change!(world, usual, op::SwitchWindow, switch_window, 2, absent);
    assert!(absent.is_err());
    let join = switch("islamic", &terms);
    let (first, second) = tokio::join!(
        async {
            change!(
                world,
                usual,
                op::SwitchWindow,
                switch_window,
                3,
                join.clone()
            )
        },
        async {
            change!(
                world,
                usual,
                op::SwitchWindow,
                switch_window,
                4,
                join.clone()
            )
        },
    );
    assert_eq!(first, Ok(ReachWindowState::Member));
    assert_eq!(second, Ok(ReachWindowState::Member));
    assert_eq!(world.count(EVENTS), 1);
    let open = module_with(
        Settings::usual(),
        Products {
            in_window: Some(vec!["keep"]),
            ..Products::default()
        },
    );
    let left = change!(
        world,
        open,
        op::LeaveWindow,
        leave_window,
        5,
        leave("islamic")
    );
    assert_eq!(left, Ok(ReachWindowState::Leaving));
    let again = change!(
        world,
        open,
        op::LeaveWindow,
        leave_window,
        6,
        leave("islamic")
    );
    assert_eq!(again, Ok(ReachWindowState::Leaving));
    assert_eq!(world.count(EVENTS), 2);
    let back = change!(
        world,
        usual,
        op::SwitchWindow,
        switch_window,
        7,
        join.clone()
    );
    assert_eq!(back, Ok(ReachWindowState::Member));
    let elsewhere = change!(
        world,
        usual,
        op::LeaveWindow,
        leave_window,
        8,
        leave("second")
    );
    assert_eq!(elsewhere, Ok(ReachWindowState::None));
    assert_eq!(world.db.ask(STATE), "member");
    let gone = change!(
        world,
        usual,
        op::LeaveWindow,
        leave_window,
        9,
        leave("islamic")
    );
    assert_eq!(gone, Ok(ReachWindowState::None));
    assert_eq!(world.db.ask(STATE), "none");
}

// Verifies: RCH-076, RCH-077. A person in a window opens nothing with interest; a leaving one
// is let go once the last product is closed; the database takes no other change.
#[tokio::test]
async fn a_member_opens_no_interest_and_the_states_are_held() {
    let world = World::new().await;
    world.join(PERSON, "islamic");
    for statement in [
        "UPDATE reach.membership SET state = 'none'",
        "UPDATE reach.membership SET window_code = 'second'",
        "DELETE FROM reach.membership",
        "INSERT INTO reach.membership (party_id, window_code, state) \
         VALUES (gen_random_uuid(), 'islamic', 'leaving')",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
    world
        .as_module("UPDATE reach.membership SET state = 'leaving'")
        .unwrap();
    let usual = module(Settings::usual());
    let usual = &usual;
    let party: kit_ids::PartyId = PERSON.parse().unwrap();
    let mut context = world.context();
    let (bearing, plain) = context
        .transaction_boxed(Cause::operation("reach.Open"), |tx| {
            Box::pin(async move {
                let bearing = usual.may_open(tx, party, true).await.is_err();
                let plain = usual.may_open(tx, party, false).await.is_ok();
                usual.settle_leaving(tx, party).await.unwrap();
                Ok::<_, DbError>((bearing, plain))
            })
        })
        .await
        .unwrap();
    assert!(bearing && plain);
    assert_eq!(world.db.ask(STATE), "none");
}

async fn category(world: &World, settings: Settings, code: &str) -> Result<(), String> {
    let admitted = call_of::<op::CheckMerchantCategory>(Caller::System, 1, false);
    let request = CheckMerchantCategoryRequest {
        party_id: PERSON.parse().unwrap(),
        category_code: Code::parse(code).unwrap(),
    };
    let module = module(settings);
    let ctx = &mut world.context();
    let answer = module
        .check_merchant_category(ctx, &admitted, request)
        .await;
    answer.map(drop).map_err(|refusal| format!("{refusal:?}"))
}

async fn report(world: &World, from: &str, to: &str) -> Result<GetBoardReportResponse, String> {
    let admitted = call_of::<op::GetBoardReport>(Caller::Staff, 1, false);
    let day = |text: &str| CalendarDate::parse(text).unwrap();
    let request = GetBoardReportRequest {
        window_code: Code::parse("islamic").unwrap(),
        from: day(from),
        to: day(to),
    };
    let module = module(Settings::usual());
    let ctx = &mut world.context();
    let answer = module.get_board_report(ctx, &admitted, request).await;
    answer.map_err(|refusal| format!("{refusal:?}"))
}

// Verifies: RCH-075, RCH-078. A blocked or unknown category is refused for a window and
// counted without the person; settings that cannot be told refuse.
#[tokio::test]
async fn blocked_and_unknown_categories_are_refused_and_counted() {
    let world = World::new().await;
    assert_eq!(category(&world, Settings::usual(), "casino").await, Ok(()));
    world.join(PERSON, "islamic");
    assert_eq!(category(&world, Settings::usual(), "food").await, Ok(()));
    let blocked = Reach::CATEGORY_NOT_PERMITTED.code().to_string();
    for code in ["alcohol", "casino"] {
        let refused = category(&world, Settings::usual(), code).await.unwrap_err();
        assert!(refused.contains("CategoryNotPermitted") || refused.contains(&blocked));
    }
    let mut empty = Settings::usual();
    empty.window.products.clear();
    assert!(category(&world, empty, "food").await.is_err());
    let today = "SELECT current_date::text";
    let today = world.db.ask(today);
    let found = report(&world, &today, &today).await.unwrap();
    assert_eq!((found.blocked_attempts, found.refused_sales), (3, 0));
    assert_eq!((found.balances_known, found.products), (false, 1));
    assert!(report(&world, "2026-12-02", "2026-12-01").await.is_err());
    let none = report(&world, "2000-01-01", "2000-01-02").await.unwrap();
    assert_eq!(none.blocked_attempts, 0);
}

// Verifies: RCH-074, RCH-078.
// Example: RCH-074/a.
#[tokio::test]
async fn an_expired_approval_stops_sales_and_the_release() {
    let world = World::new().await;
    let day = |text: &str| CalendarDate::parse(text).unwrap();
    let mut late = Settings::usual();
    late.window.today = day("2027-01-02");
    assert_eq!(
        check_approvals(&late.window.products, late.window.today),
        Err(ReachError::ContractApprovalMissing)
    );
    let products = &Settings::usual().window.products;
    assert_eq!(check_approvals(products, day("2027-01-01")), Ok(()));
    let mut none = product("keep", ReachContractType::Safekeeping);
    none.approval = None;
    assert!(check_approvals(&[none], day("2026-12-01")).is_err());
    let stopped = module(late.clone());
    let ctx = &mut world.context();
    let sale = stopped
        .check_new_sale(ctx, "keep", ReachContractType::Safekeeping)
        .await;
    assert!(sale.is_err());
    let admitted = call_of::<op::GetWindowOffer>(Caller::Customer, 1, false);
    let offer = stopped
        .get_window_offer(ctx, &admitted, reach::GetWindowOfferRequest {})
        .await;
    assert!(offer.is_err());
    let today = world.db.ask("SELECT current_date::text");
    let found = report(&world, &today, &today).await.unwrap();
    assert_eq!(found.refused_sales, 1);
}

// Verifies: RCH-072, RCH-078. The report sums late amounts for charity and shows profit.
#[tokio::test]
async fn the_board_sees_charity_and_profit_without_persons() {
    let world = World::new().await;
    let mut settings = Settings::usual();
    settings.window.products = vec![
        product("goods", ReachContractType::SaleWithMarkup),
        product("share", ReachContractType::ProfitSharing),
    ];
    let selling = module(settings);
    let selling = &selling;
    let money = |minor| Money::new(Currency::parse("ETB").unwrap(), minor);
    let day = |text: &str| CalendarDate::parse(text).unwrap();
    let period = reach::window::Period {
        from: day("2026-01-01"),
        to: day("2026-03-31"),
    };
    let sale = RowId::new([1; 16]);
    let mut context = world.context();
    context
        .transaction_boxed(Cause::operation("reach.Contract"), |tx| {
            Box::pin(async move {
                selling
                    .sign_sale(tx, sale, "goods", money(1_000))
                    .await
                    .unwrap();
                for n in [2, 3] {
                    let charge = RowId::new([n; 16]);
                    selling
                        .book_late(tx, charge, sale, money(25))
                        .await
                        .unwrap();
                }
                let expected = money(70);
                selling
                    .record_profit(tx, "share", period, expected, Some(money(60)))
                    .await
                    .unwrap();
                Ok::<_, DbError>(())
            })
        })
        .await
        .unwrap();
    let today = world.db.ask("SELECT current_date::text");
    let found = report(&world, "2026-01-01", &today).await.unwrap();
    assert_eq!(found.charity, vec![money(50)]);
    assert_eq!(found.profit.len(), 1);
    let line = &found.profit[0];
    assert_eq!((line.expected, line.actual), (money(70), Some(money(60))));
}

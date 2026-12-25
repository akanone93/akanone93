// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Contracts of the window: one type per product, no word for interest, a price that stays, no
//! mixing, and profit that is written once.

use std::collections::BTreeMap;

use kit_db::{Cause, DbError, RowId};
use kit_errors::codes::general::General;
use kit_errors::codes::reach::Reach;
use kit_ids::CalendarDate;
use kit_money::{Currency, Money};
use reach::ReachContractType;
use reach::texts::{Text, TextPack};
use reach::window::{
    Holding, Period, Terms, TermsFault, check_products, check_terms, forbidden_in_texts, may_move,
};

use crate::world::{Settings, World, module, product};

fn money(minor: i64) -> Money {
    Money::new(Currency::parse("ETB").unwrap(), minor)
}

fn id(n: u8) -> RowId {
    RowId::new([n; 16])
}

/// Settings with a sale with mark-up and a sharing product.
fn settings() -> Settings {
    let mut settings = Settings::usual();
    settings.window.products = vec![
        product("goods", ReachContractType::SaleWithMarkup),
        product("share", ReachContractType::ProfitSharing),
    ];
    settings
}

macro_rules! in_tx {
    ($world:expr, |$module:ident, $tx:ident| $work:expr) => {{
        let $module = module(settings());
        let $module = &$module;
        let mut context = $world.context();
        context
            .transaction_boxed(Cause::operation("reach.Contract"), |$tx| {
                Box::pin(async move {
                    Ok::<_, DbError>($work.await.map_err(|refusal| format!("{refusal:?}")))
                })
            })
            .await
            .unwrap()
    }};
}

// Verifies: RCH-072.
// Example: RCH-072/a.
#[tokio::test]
async fn a_late_amount_goes_to_charity_and_the_price_stays() {
    let world = World::new().await;
    in_tx!(world, |module, tx| module.sign_sale(
        tx,
        id(1),
        "goods",
        money(1_200_000)
    ))
    .unwrap();
    in_tx!(world, |module, tx| module.sign_sale(
        tx,
        id(1),
        "goods",
        money(1_200_000)
    ))
    .unwrap();
    let raised = in_tx!(world, |module, tx| module.sign_sale(
        tx,
        id(1),
        "goods",
        money(1_220_000)
    ));
    assert!(
        raised
            .unwrap_err()
            .contains(&General::KEY_REUSED.code().to_string())
    );
    in_tx!(world, |module, tx| module.may_demand(
        tx,
        id(1),
        money(1_200_000)
    ))
    .unwrap();
    let more = in_tx!(world, |module, tx| module.may_demand(
        tx,
        id(1),
        money(1_200_001)
    ));
    assert!(more.is_err());
    for _ in 0..2 {
        let account = in_tx!(world, |module, tx| module.book_late(
            tx,
            id(2),
            id(1),
            money(20_000)
        ));
        assert_eq!(account.unwrap(), "2510");
    }
    let other = in_tx!(world, |module, tx| module.book_late(
        tx,
        id(2),
        id(1),
        money(1)
    ));
    assert!(other.is_err());
    let unsigned = in_tx!(world, |module, tx| module.book_late(
        tx,
        id(3),
        id(9),
        money(1)
    ));
    assert!(unsigned.is_err());
    let nothing = in_tx!(world, |module, tx| module.book_late(
        tx,
        id(3),
        id(1),
        money(0)
    ));
    assert!(nothing.is_err());
    assert_eq!(
        world.count("SELECT sum(price_minor) FROM reach.sale"),
        1_200_000
    );
    assert_eq!(
        world.count("SELECT sum(amount_minor) FROM reach.late_amount"),
        20_000
    );
}

// Verifies: RCH-072, RCH-073. The database keeps the price, the account for charity and the
// figures of profit, whoever writes.
#[tokio::test]
async fn the_database_keeps_price_account_and_profit() {
    let world = World::new().await;
    in_tx!(world, |module, tx| module.sign_sale(
        tx,
        id(1),
        "goods",
        money(100)
    ))
    .unwrap();
    let day = |text: &str| CalendarDate::parse(text).unwrap();
    let period = Period {
        from: day("2026-01-01"),
        to: day("2026-03-31"),
    };
    let expected = in_tx!(world, |module, tx| module.record_profit(
        tx,
        "share",
        period,
        money(500),
        None
    ))
    .unwrap();
    assert_eq!((expected.expected, expected.actual), (money(500), None));
    for statement in [
        "UPDATE reach.sale SET price_minor = 200",
        "DELETE FROM reach.sale",
        "INSERT INTO reach.late_amount (charge_id, sale_id, currency, amount_minor, account) \
         SELECT gen_random_uuid(), sale_id, currency, 1, '4000' FROM reach.sale",
        "INSERT INTO reach.late_amount (charge_id, sale_id, currency, amount_minor) \
         SELECT gen_random_uuid(), sale_id, 'USD', 1 FROM reach.sale",
        "UPDATE reach.profit SET expected_minor = 600",
        "DELETE FROM reach.profit",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
    let actual = in_tx!(world, |module, tx| module.record_profit(
        tx,
        "share",
        period,
        money(500),
        Some(money(-20))
    ))
    .unwrap();
    assert_eq!(actual.actual, Some(money(-20)));
    let changed = in_tx!(world, |module, tx| module.record_profit(
        tx,
        "share",
        period,
        money(500),
        Some(money(30))
    ));
    assert!(changed.is_err());
    assert!(
        world
            .as_module("UPDATE reach.profit SET actual_minor = 1")
            .is_err()
    );
    let unshared = in_tx!(world, |module, tx| module.record_profit(
        tx,
        "goods",
        period,
        money(1),
        None
    ));
    assert!(unshared.is_err());
}

// Verifies: RCH-072, RCH-074. No sale without a valid approval of the board.
#[tokio::test]
async fn no_sale_without_a_valid_approval() {
    let world = World::new().await;
    let mut late = settings();
    late.window.today = CalendarDate::parse("2027-01-02").unwrap();
    let module = module(late);
    let module = &module;
    let mut context = world.context();
    let refused = context
        .transaction_boxed(Cause::operation("reach.Contract"), |tx| {
            Box::pin(async move {
                Ok::<_, DbError>(module.sign_sale(tx, id(1), "goods", money(1)).await)
            })
        })
        .await
        .unwrap();
    let code = Reach::CONTRACT_APPROVAL_MISSING.code().to_string();
    assert!(
        format!("{refused:?}").contains("ContractApprovalMissing")
            || format!("{refused:?}").contains(&code)
    );
    assert_eq!(world.count("SELECT count(*) FROM reach.sale"), 0);
}

// Verifies: RCH-070.
#[test]
fn a_text_of_the_window_has_no_word_for_interest() {
    let products = [product("goods", ReachContractType::SaleWithMarkup)];
    let pack = |key: &str, language: &str, written: &str| TextPack {
        texts: BTreeMap::from([(
            key.to_owned(),
            BTreeMap::from([(
                language.to_owned(),
                Text {
                    text: written.to_owned(),
                    draft: false,
                },
            )]),
        )]),
        ..TextPack::default()
    };
    for (language, written) in [
        ("en", "No Interest."),
        ("en", "inter\u{200b}est-free"),
        ("fr", "Intérêts mensuels"),
        ("es", "Sin interés"),
        ("pt", "Juros"),
        ("ar", "بدون الفائدة"),
        ("am", "የወለድ መጠን"),
        ("zh", "没有利息"),
        ("hi", "ब्याज दर"),
        ("de", "Aufschlag"),
    ] {
        let found = forbidden_in_texts(&pack("product.goods.name", language, written), &products);
        assert_eq!(found.len(), 1, "{written}");
    }
    let good = pack("window.title", "en", "A sale with mark-up");
    assert_eq!(forbidden_in_texts(&good, &products), []);
    let elsewhere = pack("loan.name", "en", "Interest rate");
    assert_eq!(forbidden_in_texts(&elsewhere, &products), []);
    let twice = [
        products[0].clone(),
        product("goods", ReachContractType::Lease),
    ];
    assert!(check_products(&twice).is_err());
    assert!(check_products(&products).is_ok());
}

// Verifies: RCH-071, RCH-072. Window money meets no interest; terms with interest, a price that
// can rise or a late amount as income are refused.
#[test]
fn window_money_is_not_mixed_and_terms_keep_the_price() {
    use Holding::{InterestBearing, Ordinary, Window};
    for from in [Window, InterestBearing, Ordinary] {
        for to in [Window, InterestBearing, Ordinary] {
            let window = from == Window || to == Window;
            let bearing = from == InterestBearing || to == InterestBearing;
            assert_eq!(
                may_move(from, to, false),
                !(window && bearing),
                "{from:?} {to:?}"
            );
            assert_eq!(may_move(from, to, true), !window, "{from:?} {to:?}");
        }
    }
    assert_eq!(check_terms(Terms::default()), []);
    let terms = Terms {
        interest: true,
        price_can_rise: true,
        late_amount_is_income: true,
    };
    assert_eq!(
        check_terms(terms),
        [
            TermsFault::Interest,
            TermsFault::PriceCanRise,
            TermsFault::LateAmountIsIncome
        ]
    );
}

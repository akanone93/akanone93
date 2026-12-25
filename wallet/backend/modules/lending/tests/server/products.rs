// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Products: the checks of a version, the app stores, versions, limits and conditions.

use kit_db::{Cause, DbError};
use kit_ids::{ApplicationId, PartyId};
use kit_money::Money;
use lending::modes::{Capability, Mode, offered};
use lending::product::{Fee, FeeValue, Product, check};
use lending::{LendingError, Reservation};
use lending::{LendingInterestMethod, LendingProductKind, LendingRhythm, LendingTermUnit};
use serde_json::json;

use crate::fakes::{COMPANY, PERSON, ppm, product, terms, xaf};
use crate::world::World;

fn failed(product: &Product) -> Vec<String> {
    match check(product, &terms()) {
        Ok(()) => Vec::new(),
        Err(LendingError::ProductInvalid { failed, .. }) => {
            failed.iter().map(|c| c.as_str().to_owned()).collect()
        }
        Err(other) => vec![other.to_string()],
    }
}

// Verifies: LND-002, LND-014.
#[test]
fn a_version_that_breaks_a_rule_is_refused_with_every_failed_check() {
    let good = product("classic");
    assert_eq!(failed(&good), Vec::<String>::new());
    let short = Product {
        kind: LendingProductKind::Short,
        rhythm: LendingRhythm::Single,
        term_unit: LendingTermUnit::Days,
        term_min: 7,
        term_max: 90,
        ..good.clone()
    };
    assert!(failed(&short).contains(&"short_term".to_owned()));
    let rate = Product {
        interest: LendingInterestMethod::None,
        ..good.clone()
    };
    assert_eq!(failed(&rate), ["rate_without_method"]);
    let marked = Product {
        markup: ppm(1),
        ..good.clone()
    };
    assert_eq!(failed(&marked), ["markup"]);
    let fee = Fee {
        value: FeeValue::Share(ppm(200_000)),
        with_instalment: false,
    };
    let dear = Product {
        fees: vec![fee],
        ..good.clone()
    };
    assert_eq!(failed(&dear), ["fees_cap"]);
    let many = Product {
        penalty_daily: ppm(5_001),
        cancellation_days: 6,
        interest_on_penalty: true,
        amount_min: 0,
        levels: Vec::new(),
        channels: Vec::new(),
        questions: vec!["phone_contacts".to_owned()],
        ..good.clone()
    };
    let found = failed(&many);
    for name in [
        "penalty_cap",
        "cancellation_days",
        "interest_on_penalty",
        "amount_range",
        "levels_segments",
        "channels",
        "phone_data",
    ] {
        assert!(found.contains(&name.to_owned()), "{name}: {found:?}");
    }
    // Largest numbers have no yearly cost and are refused, not shown.
    let huge = Product {
        amount_min: i64::MAX,
        amount_max: i64::MAX,
        exposure_max: i64::MAX,
        ..good
    };
    assert!(failed(&huge).contains(&"yearly_cost".to_owned()));
}

// Verifies: LND-002.
#[test]
fn the_cap_of_the_yearly_cost_is_named_with_an_example() {
    let mut capped = terms();
    capped.caps.yearly_cost_max = Some(ppm(100_000));
    let refused = check(&product("classic"), &capped).unwrap_err();
    let LendingError::ProductInvalid {
        failed,
        example_amount,
        example_term,
    } = refused
    else {
        panic!("{refused}");
    };
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].as_str(), "yearly_cost_cap");
    assert_eq!(example_amount.currency(), xaf());
    assert!((3..=12).contains(&example_term));
}

/// The loan of the worked example: 36.21% a year.
fn worked() -> Product {
    let fee = Fee {
        value: FeeValue::Share(ppm(20_000)),
        with_instalment: false,
    };
    Product {
        amount_min: 1_200_000,
        amount_max: 1_200_000,
        term_min: 6,
        term_max: 6,
        fees: vec![fee],
        channels: ["app", "ussd"].map(str::to_owned).to_vec(),
        ..product("worked")
    }
}

// Verifies: LND-004.
// Example: LND-004/a.
// Example: LND-004/b.
#[tokio::test]
async fn a_store_rule_keeps_a_product_off_the_app_of_that_store() {
    let world = World::empty().await;
    let month = Product {
        rhythm: LendingRhythm::Single,
        term_unit: LendingTermUnit::Days,
        term_min: 30,
        term_max: 30,
        yearly_rate: ppm(10_000),
        ..product("month")
    };
    world
        .outside
        .change_terms(|t| t.products = vec![worked(), month]);
    let ask = json!({"productCode": "worked"});
    for (store, listed) in [
        (Some("android"), vec!["month", "worked"]),
        (Some("iphone"), vec![]),
        // A store that is not known has the conditions of every store.
        (None, vec![]),
    ] {
        world.outside.get().store = store.map(str::to_owned);
        assert_eq!(world.listed().await, listed, "{store:?}");
        let direct = world.call("CheckEligibility", ask.clone()).await;
        assert_eq!(direct.is_err(), listed.is_empty(), "{store:?}: {direct:?}");
    }
    let direct = world.call("CheckEligibility", ask).await;
    assert_eq!(direct.unwrap_err(), "WLT-1971");
    assert!(worked().allowed_in_store(&terms(), Some("android")));
    assert_eq!(worked().other_channels("app"), ["ussd"]);
}

// Verifies: LND-005.
#[test]
fn an_older_version_stays_and_a_withdrawn_product_takes_no_new_application() {
    let mut all = terms();
    let newer = Product {
        version: 2,
        amount_max: 500,
        ..product("classic")
    };
    all.products.push(newer);
    assert_eq!(all.current("classic").unwrap().version, 2);
    assert_eq!(all.version("classic", 1).unwrap().amount_max, 1_000_000);
    all.products.last_mut().unwrap().open = false;
    assert!(all.current("classic").is_none());
    assert!(all.version("classic", 2).is_some());
    assert!(all.offered().iter().all(|p| p.code != "classic"));
}

/// One thing that a party lacks.
type Change = fn(&mut lending::ports::Facts);

// Verifies: LND-017.
#[tokio::test]
async fn each_condition_of_the_party_is_named() {
    let world = World::empty().await;
    let ask = || json!({"productCode": "classic"});
    let cases: [(&str, Change); 6] = [
        ("active", |f| f.active = false),
        ("age", |f| f.age = Some(17)),
        ("age", |f| f.age = None),
        ("level", |f| f.level = 0),
        ("segment", |f| f.segments = vec!["other".to_owned()]),
        ("segment", |f| f.segments = Vec::new()),
    ];
    for (condition, change) in cases {
        let before = world.outside.get().facts.get(PERSON).unwrap().clone();
        world.outside.change_facts(PERSON, change);
        let answer = world.call("CheckEligibility", ask()).await.unwrap();
        assert_eq!(answer["reasonCodes"], json!([condition]));
        assert_eq!(answer.get("eligible"), None);
        assert_eq!(answer.get("amountMax"), None);
        assert_eq!(world.listed().await, Vec::<String>::new());
        world.outside.get().facts.insert(PERSON.to_owned(), before);
    }
    // Silence of another part is never a yes.
    world.outside.get().facts.remove(PERSON);
    let silent = world.call("CheckEligibility", ask()).await;
    assert_eq!(silent.unwrap_err(), "WLT-0010");
    world.outside.get().terms = None;
    assert_eq!(
        world.call("ListProducts", json!({})).await.unwrap_err(),
        "WLT-0010"
    );
}

async fn reserve(
    world: &World,
    borrower: &str,
    wanted: i64,
    minimum: i64,
) -> Result<Money, String> {
    let (module, terms) = (world.module.clone(), terms());
    let mut limited = product("classic");
    limited.exposure_max = 5_000_000;
    let application = ApplicationId::new(
        &kit_ids::SystemClock,
        &kit_ids::SeededRandom::new(u64::try_from(wanted.wrapping_add(minimum)).unwrap()),
    );
    let borrower = PartyId::parse(borrower).unwrap();
    let mut context = world.context();
    let done: Result<_, Failed> = context
        .transaction_boxed(Cause::operation("lending.Test"), |tx| {
            let (module, terms, product) = (module.clone(), terms.clone(), limited.clone());
            Box::pin(async move {
                let ask = Reservation {
                    application,
                    borrower,
                    product: &product,
                    wanted,
                    minimum,
                };
                module
                    .reserve(tx, &terms, ask)
                    .await
                    .map_err(|e| Failed(format!("{e:?}")))
            })
        })
        .await;
    done.map_err(|e| e.0)
}

struct Failed(String);

impl From<DbError> for Failed {
    fn from(error: DbError) -> Self {
        Self(error.to_string())
    }
}

// Verifies: LND-006, LND-007.
// Example: LND-006/a.
// Example: LND-007/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_limits_across_loans_are_never_exceeded() {
    let world = World::empty().await;
    // 45,000.00 of 50,000.00 is taken: of 10,000.00 only 5,000.00 is left.
    assert_eq!(
        reserve(&world, PERSON, 4_500_000, 10_000)
            .await
            .unwrap()
            .minor_units(),
        4_500_000
    );
    let (one, two) = tokio::join!(
        reserve(&world, PERSON, 400_000, 400_000),
        reserve(&world, PERSON, 400_001, 400_001),
    );
    assert_ne!(one.is_ok(), two.is_ok(), "{one:?} {two:?}");
    let refused = one.err().or(two.err()).unwrap();
    assert!(refused.contains("WLT-1953"), "{refused}");
    let rest = reserve(&world, PERSON, 1_000_000, 10_000).await.unwrap();
    assert!((99_999..=100_000).contains(&rest.minor_units()), "{rest:?}");
    let none = reserve(&world, PERSON, 20_000, 10_000).await.unwrap_err();
    assert!(none.contains("WLT-1953"), "{none}");
    // Another borrower has its own limit.
    assert!(reserve(&world, COMPANY, 20_000, 10_000).await.is_ok());
    let sum = "SELECT sum(amount_minor) FROM lending.exposure WHERE borrower = ";
    assert_eq!(world.db.ask(&format!("{sum}'{PERSON}'")), "5000000");
}

// Verifies: LND-007.
#[tokio::test]
async fn the_role_of_the_module_cannot_write_exposure_itself() {
    let world = World::empty().await;
    reserve(&world, PERSON, 20_000, 10_000).await.unwrap();
    for statement in [
        "UPDATE lending.exposure SET amount_minor = 1",
        "DELETE FROM lending.exposure",
        "INSERT INTO lending.exposure VALUES ('app_01m8qedc00e008000000000007', \
         'pty_01jv000000e00800000000000a', 'personal', 'XAF', 1, 'loan', gen_random_uuid())",
    ] {
        let refused = world.by_the_module(statement);
        assert!(
            refused.contains("permission denied"),
            "{statement}: {refused}"
        );
    }
    // Who owns the table is held by the guard as well.
    let grown = world.by_owner_refused("UPDATE lending.exposure SET amount_minor = 20001");
    assert!(grown.contains("does not change so"), "{grown}");
}

// Verifies: LND-001.
#[test]
fn an_operation_without_its_capability_is_not_offered() {
    assert!(offered(Mode::Native, &[], "CancelLoan"));
    assert!(!offered(Mode::Connected, &[], "CancelLoan"));
    assert!(offered(
        Mode::Connected,
        &[Capability::Cancellation],
        "CancelLoan"
    ));
    assert!(offered(
        Mode::Connected,
        &[Capability::EarlySettlementQuote],
        "PrepareRepayment"
    ));
    assert!(!offered(
        Mode::Connected,
        &[Capability::Schedule],
        "RequestHardship"
    ));
    assert!(offered(Mode::Connected, &[], "GetLoan"));
}

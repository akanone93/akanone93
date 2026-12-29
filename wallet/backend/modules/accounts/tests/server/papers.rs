// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements and letters: only with sums that agree, one paper for one request, one fee.

use std::sync::Arc;

use accounts::*;
use kit_class::Personal;
use kit_contract::testing::PERSON;
use kit_contract::{Caller, Language, Token};
use kit_ids::{BusinessDate, MovementId, QuoteId, ReportId};

use crate::desk::{Look, QUOTE};
use crate::world::*;

const FEE_MOVEMENT: &str = "mov_01m8qedc00e008000000000077";

fn day(text: &str) -> BusinessDate {
    BusinessDate::parse(text).unwrap()
}

fn november(format: AccountFormat) -> RequestStatementRequest {
    RequestStatementRequest {
        account_id: entity(WALLET),
        from_date: day("2026-11-01"),
        to_date: day("2026-11-30"),
        language: Language::parse("en").unwrap(),
        format,
        password: None,
        reason_code: None,
    }
}

async fn asked(
    world: &World,
    key: u32,
    request: RequestStatementRequest,
) -> Result<AccountDocument, String> {
    let admitted = keyed_call::<op::RequestStatement>(Caller::Customer, key);
    let mut context = world.context();
    let done = world
        .module
        .request_statement(&mut context, &admitted, request)
        .await;
    done.map(|done| done.document).map_err(refusal)
}

async fn fetched(
    world: &World,
    id: ReportId,
    position: Option<u32>,
) -> Result<GetStatementResponse, String> {
    let request = GetStatementRequest {
        document_id: id,
        position,
        reason_code: None,
    };
    let admitted = ask::<op::GetStatement>(Caller::Customer);
    let mut context = world.context();
    let done = world
        .module
        .get_statement(&mut context, &admitted, request)
        .await;
    done.map_err(refusal)
}

async fn letter(world: &World, key: u32) -> Result<PrepareDocumentResponse, String> {
    let request = PrepareDocumentRequest {
        account_id: entity(WALLET),
        kind: AccountDocumentKind::BalanceCertificate,
        language: Language::parse("en").unwrap(),
    };
    let admitted = keyed_call::<op::PrepareDocument>(Caller::Customer, key);
    let mut context = world.context();
    let done = world
        .module
        .prepare_document(&mut context, &admitted, request)
        .await;
    done.map_err(refusal)
}

async fn paid(world: &World) {
    let mut context = world.context();
    let quote = QuoteId::parse(QUOTE).unwrap();
    let paid = world.module.letter_paid(&mut context, quote).await;
    paid.unwrap();
}

/// A wallet whose November holds two entries: 50.00 in, 20.00 and a charge of 1.19 out.
async fn active() -> World {
    let world = World::new().await;
    world.wallet().await;
    let mut came = item("line_1", Some(1), AccountEntryState::Completed);
    came.direction = AccountDirection::In;
    came.payee_name = Some("=HYPERLINK(1)".to_owned());
    let mut went = item("line_2", Some(2), AccountEntryState::Returned);
    (went.amount, went.fee) = (money("XAF", 2000), Some(money("XAF", 100)));
    went.tax = Some(money("XAF", 19));
    let mut later = item("line_3", Some(3), AccountEntryState::Completed);
    for (entry, when) in [
        (&mut came, "2026-11-01T00:00:00.000Z"),
        (&mut went, "2026-11-30T23:59:59.999Z"),
        (&mut later, "2026-12-01T00:00:00.000Z"),
    ] {
        (entry.booked_at, entry.created_at) = (Some(at(when)), at(when));
    }
    world.seen(WALLET, &[came, went, later]).await;
    world.desk.state().closing = 100_000 + 5000 - 2119;
    world
}

// Verifies: ACC-051 (I), ACC-053 (S), ACC-054 (I).
#[tokio::test]
async fn a_statement_holds_its_period_and_its_file_is_whole() {
    let world = active().await;
    let begun = asked(&world, 1, november(AccountFormat::Csv))
        .await
        .unwrap();
    assert_eq!(begun.state, AccountDocumentState::Producing);
    assert!(
        fetched(&world, begun.id, Some(0))
            .await
            .unwrap()
            .part
            .is_none()
    );
    assert_eq!(world.make().await, 1);
    assert_eq!(world.events("statementReady"), 1);
    let part = fetched(&world, begun.id, Some(0)).await.unwrap().part;
    let hash = part.unwrap().sha256.unwrap().to_string();
    let file = world.desk.state().files.values().next().unwrap().clone();
    let text = String::from_utf8(file.clone()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[1].contains(",\"in\",5000,0,0,\"XAF\",\"'=HYPERLINK(1)\",105000"));
    assert!(lines[2].contains(",\"out\",2000,100,19,\"XAF\",\"\",102881"));
    assert_eq!(world.of_paper("file_hash"), hash);
    // Nothing of a person stands in the row.
    assert_eq!(
        world.of_paper("content::text"),
        "{\"to\": \"2026-11-30\", \"from\": \"2026-11-01\", \"number\": null}"
    );
    // Bytes that were changed in the store are not given out.
    world.desk.state().files.values_mut().next().unwrap()[0] ^= 1;
    assert_eq!(
        fetched(&world, begun.id, Some(0)).await.unwrap_err(),
        "WLT-0010"
    );
}

// Verifies: ACC-051 (P), ACC-051 (I).
// Example: ACC-051/a (I).
#[tokio::test]
async fn sums_that_do_not_agree_issue_nothing() {
    for (off, currency) in [(1, "XAF"), (-1, "XAF"), (0, "KWD")] {
        let world = active().await;
        world.desk.state().closing += off;
        world.desk.state().currency = currency;
        let begun = asked(&world, 1, november(AccountFormat::Csv))
            .await
            .unwrap();
        // Staff learn of it, also when they cannot be told at once.
        world.desk.state().down = vec!["alert"];
        world.make().await;
        assert_eq!(world.of_paper("state"), "failed");
        world.desk.state().down.clear();
        world.wait(61);
        world.make().await;
        let told = world.desk.state().done.clone();
        assert_eq!(told, [format!("alert {}", begun.id)]);
        assert!(world.desk.state().files.is_empty());
        assert_eq!(world.events("statementReady"), 0);
        assert_eq!(
            fetched(&world, begun.id, None).await.unwrap_err(),
            "WLT-1758"
        );
    }
}

// Verifies: ACC-050 (U), ACC-050 (I).
#[tokio::test]
async fn a_period_is_at_most_a_year_and_has_begun() {
    let world = active().await;
    let period = |from: &str, to: &str| RequestStatementRequest {
        from_date: day(from),
        to_date: day(to),
        ..november(AccountFormat::Pdf)
    };
    for (key, from, to, fits) in [
        (1, "2025-12-01", "2026-11-30", true),
        (2, "2025-11-30", "2026-11-30", false),
        (3, "2026-12-01", "2026-12-01", true),
        (4, "2026-12-01", "2026-12-02", false),
        (5, "2026-11-30", "2026-11-29", false),
    ] {
        let done = asked(&world, key, period(from, to)).await;
        assert_eq!(done.is_ok(), fits, "{from} {to}");
        if let Err(code) = done {
            assert_eq!(code, "WLT-1756");
        }
    }
    let spoken = |language: &str| RequestStatementRequest {
        language: Language::parse(language).unwrap(),
        ..november(AccountFormat::Pdf)
    };
    assert!(asked(&world, 6, spoken("fr")).await.is_ok());
    assert_eq!(
        asked(&world, 7, spoken("de")).await.unwrap_err(),
        "WLT-0002"
    );
    let picture = asked(&world, 8, november(AccountFormat::Picture)).await;
    assert_eq!(picture.unwrap_err(), "WLT-0002");
}

// Verifies: ACC-052 (S), ACC-052 (I), ACC-042 (S).
#[tokio::test]
async fn a_password_is_stored_nowhere_and_the_address_names_nobody() {
    let world = active().await;
    let secret = "open sesame 77";
    let request = RequestStatementRequest {
        password: Some(Personal::new(secret.to_owned())),
        ..november(AccountFormat::Pdf)
    };
    let begun = asked(&world, 1, request.clone()).await.unwrap();
    world.make().await;
    let dump = world.db.ask(
        "SELECT (SELECT string_agg(p::text, '') FROM accounts.paper AS p) || \
        (SELECT string_agg(r::text, '') FROM accounts.request AS r)",
    );
    let hex: String = secret.bytes().map(|b| format!("{b:02x}")).collect();
    assert!(!dump.contains(secret) && !dump.contains(&hex) && !dump.contains("made of"));
    let (content, address, protection) = world.desk.state().pages.remove(0);
    assert_eq!(protection.unwrap(), b"made of 14");
    assert_eq!(content["holder"], "Test Person");
    // 128 bits in the address, and nothing else.
    let token = address.strip_prefix("https://check.example/").unwrap();
    assert_eq!(token.len(), 22);
    let printed = format!("{begun:?}");
    assert!(!printed.contains("582930471655"));
    // A file with values cannot carry a password.
    let values = RequestStatementRequest {
        format: AccountFormat::Csv,
        ..request
    };
    assert_eq!(asked(&world, 2, values).await.unwrap_err(), "WLT-0002");
}

// Verifies: ACC-052 (I), ACC-042 (S).
#[tokio::test]
async fn a_paper_that_is_not_whole_is_not_given_out() {
    for (base, pdf) in [
        ("http://check.example", "%PDF-1"),
        ("https://check.example?a=", "%PDF-1"),
        ("https://check.example", "<html>"),
        ("https://check.example", ""),
    ] {
        let world = active().await;
        base.clone_into(&mut world.desk.state().base);
        world.desk.state().pdf = pdf.as_bytes().to_vec();
        asked(&world, 1, november(AccountFormat::Pdf))
            .await
            .unwrap();
        for _ in 0..3 {
            assert_eq!(world.of_paper("state"), "producing");
            world.make().await;
            world.wait(600);
        }
        assert_eq!(world.of_paper("state"), "failed", "{base}");
        assert!(world.desk.state().files.is_empty());
    }
}

// Verifies: ACC-057 (I), ACC-057 (P).
// Example: ACC-057/a (I).
#[tokio::test]
async fn the_same_request_is_one_paper_and_one_fee() {
    let world = active().await;
    let first = letter(&world, 1).await.unwrap();
    let again = letter(&world, 2).await.unwrap();
    assert_eq!(first.document.id, again.document.id);
    assert_eq!((first.quote_id, first.fee), (again.quote_id, again.fee));
    world.desk.state().charged = Charged::Reserved(MovementId::parse(FEE_MOVEMENT).unwrap());
    paid(&world).await;
    paid(&world).await;
    let making = letter(&world, 3).await.unwrap();
    assert_eq!(making.document.id, first.document.id);
    assert_eq!(making.document.state, AccountDocumentState::Producing);
    assert!(making.quote_id.is_none() && making.fee.is_none());
    // Two at one moment, with keys of their own.
    let statement = || november(AccountFormat::Pdf);
    let (one, two) = tokio::join!(asked(&world, 4, statement()), asked(&world, 5, statement()));
    assert_eq!(one.unwrap().id, two.unwrap().id);
    assert_eq!(world.number("SELECT count(*) FROM accounts.paper"), 2);
    let charges = world
        .desk
        .state()
        .done
        .iter()
        .filter(|d| *d == "charge")
        .count();
    assert_eq!(charges, 1);
}

// Verifies: ACC-056 (I), ACC-056 (F).
#[tokio::test]
async fn a_fee_is_booked_only_when_the_letter_is_made() {
    let world = active().await;
    let begun = letter(&world, 1).await.unwrap();
    assert_eq!(begun.fee.unwrap(), money("XAF", 500));
    world.make().await;
    assert_eq!(world.of_paper("state"), "awaiting_payment");
    world.desk.state().charged = Charged::Reserved(MovementId::parse(FEE_MOVEMENT).unwrap());
    paid(&world).await;
    // The letter is made, but the fee is not known to be booked: it is not ready.
    world.desk.state().down = vec!["settle"];
    world.make().await;
    assert_eq!(
        world.of_paper("state || ' ' || (file_hash IS NOT NULL)"),
        "producing true"
    );
    assert_eq!(world.events("statementReady"), 0);
    world.desk.state().down.clear();
    world.wait(61);
    world.make().await;
    world.wait(61);
    world.make().await;
    assert_eq!(world.of_paper("state"), "ready");
    assert_eq!(world.events("statementReady"), 1);
    let settled = [format!("Book {FEE_MOVEMENT}")];
    let done = world.desk.state().done.clone();
    assert_eq!(done[1..], settled);
    assert_eq!(world.desk.state().pages.len(), 1);
}

// Verifies: ACC-056 (F).
#[tokio::test]
async fn a_letter_that_is_not_made_costs_nothing() {
    let world = active().await;
    letter(&world, 1).await.unwrap();
    world.desk.state().charged = Charged::Reserved(MovementId::parse(FEE_MOVEMENT).unwrap());
    world.desk.state().down = vec!["make", "settle"];
    paid(&world).await;
    for tries in 1..=3 {
        world.make().await;
        assert_eq!(world.of_paper("attempts"), tries.to_string());
        world.wait(600);
    }
    assert_eq!(
        world.of_paper("state || ' ' || fee_order || ' ' || fee_done"),
        "failed release false"
    );
    world.desk.state().down.clear();
    world.make().await;
    world.wait(600);
    world.make().await;
    assert_eq!(world.of_paper("fee_done"), "t");
    let done = world.desk.state().done.clone();
    assert_eq!(done.iter().filter(|d| d.starts_with("Release")).count(), 1);
    assert!(!done.iter().any(|d| d.starts_with("Book")));

    // A reservation that `movement` has ended by itself: the letter is not given out.
    let world = active().await;
    letter(&world, 1).await.unwrap();
    world.desk.state().charged = Charged::Reserved(MovementId::parse(FEE_MOVEMENT).unwrap());
    paid(&world).await;
    world.desk.state().settles = false;
    world.make().await;
    assert_eq!(world.of_paper("state"), "failed");
    assert_eq!(world.events("statementReady"), 0);
}

// Verifies: ACC-056 (I).
// Example: ACC-056/a (I).
#[tokio::test]
async fn a_quote_that_ends_unapproved_cancels_the_letter() {
    let world = active().await;
    let first = letter(&world, 1).await.unwrap();
    world.wait(301);
    // No answer is no end.
    world.desk.state().down = vec!["charged"];
    world.make().await;
    assert_eq!(world.of_paper("state"), "awaiting_payment");
    world.desk.state().down.clear();
    // A new request settles the old quote and gets one of its own.
    world.desk.state().ends = at("2026-12-01T10:00:00.000Z");
    let second = letter(&world, 2).await.unwrap();
    assert_ne!(first.document.id, second.document.id);
    assert_ne!(first.quote_id, second.quote_id);
    let states = "SELECT string_agg(state, ',' ORDER BY state) FROM accounts.paper";
    assert_eq!(world.db.ask(states), "awaiting_payment,cancelled");
    // A fee that turns out to be reserved after all is given back.
    world.desk.state().charged = Charged::Reserved(MovementId::parse(FEE_MOVEMENT).unwrap());
    paid(&world).await;
    let states = "SELECT string_agg(state || ' ' || fee_order, ',') FROM accounts.paper";
    assert_eq!(world.db.ask(states), "cancelled release");
}

// Verifies: ACC-055 (I), ACC-055 (F).
#[tokio::test]
async fn a_month_has_one_statement_also_after_a_restart() {
    let world = active().await;
    world.linked(PERSON, BANK, AccountKind::Card, "XAF").await;
    world.clock.set(at("2027-01-01T00:00:00.000Z"));
    for expected in [1, 0, 0] {
        let mut context = world.context();
        assert_eq!(
            world.module.begin_monthly(&mut context).await.unwrap(),
            expected
        );
    }
    let period = world.of_paper("from_date || ' ' || to_date || ' ' || monthly || ' ' || format");
    assert_eq!(period, "2026-12-01 2026-12-31 true pdf");
    // An own request for the same month is a paper of its own.
    let request = RequestStatementRequest {
        from_date: day("2026-12-01"),
        to_date: day("2026-12-31"),
        ..november(AccountFormat::Pdf)
    };
    asked(&world, 1, request).await.unwrap();
    assert_eq!(world.number("SELECT count(*) FROM accounts.paper"), 2);
}

// Verifies: ACC-042 (S), ACC-054 (I).
#[tokio::test]
async fn an_expired_paper_can_still_be_checked() {
    let world = active().await;
    world.desk.state().fee = 0;
    let begun = letter(&world, 1).await.unwrap();
    assert!(begun.quote_id.is_none());
    world.make().await;
    let ready = fetched(&world, begun.document.id, Some(0)).await.unwrap();
    let short = ready.document.short_code.clone().unwrap();
    let check = async || {
        let request = VerifyDocumentRequest {
            token: None,
            short_code: Some(Token::parse(short.as_str()).unwrap()),
        };
        let admitted = ask::<op::VerifyDocument>(Caller::Public);
        let mut context = world.context();
        let done = world
            .module
            .verify_document(&mut context, &admitted, request);
        done.await.unwrap()
    };
    let first = check().await;
    assert_eq!(first.verdict, AccountVerdict::Genuine);
    assert_eq!(first.balance.unwrap(), money("XAF", 10_000));
    assert_eq!(
        first.masked_number.as_ref().unwrap().reveal_for(&Look),
        "•••• 1655"
    );
    // By its token too.
    let address = world.desk.state().pages[0].1.clone();
    let request = VerifyDocumentRequest {
        token: Some(Token::parse(address.rsplit('/').next().unwrap()).unwrap()),
        short_code: None,
    };
    let mut context = world.context();
    let admitted = ask::<op::VerifyDocument>(Caller::Public);
    let by_token = world
        .module
        .verify_document(&mut context, &admitted, request);
    assert_eq!(by_token.await.unwrap().verdict, AccountVerdict::Genuine);

    world.wait(90 * 86_400 - 1);
    assert_eq!(world.module.expire_papers(&mut context).await.unwrap(), 0);
    world.wait(1);
    world.desk.state().down = vec!["remove"];
    assert_eq!(world.module.expire_papers(&mut context).await.unwrap(), 0);
    world.desk.state().down.clear();
    assert_eq!(world.module.expire_papers(&mut context).await.unwrap(), 1);
    assert!(world.desk.state().files.is_empty());
    let gone = fetched(&world, begun.document.id, Some(0)).await.unwrap();
    assert_eq!(gone.document.state, AccountDocumentState::Expired);
    assert!(gone.part.is_none());
    assert_eq!(check().await.verdict, AccountVerdict::Genuine);
}

// Verifies: ACC-056 (I), ACC-057 (I).
#[tokio::test]
async fn the_table_lets_no_paper_go_another_way() {
    let world = active().await;
    letter(&world, 1).await.unwrap();
    for change in [
        "state = 'ready'",
        "state = 'producing'",
        "fee = 1",
        "quote_id = NULL, fee = NULL, fee_currency = NULL, quote_ends = NULL",
        "party_id = 'pty_01m8qedc00e008000000000009'",
        "fee_order = 'book'",
        "state = 'expired'",
    ] {
        let done = world.as_role(&format!("UPDATE accounts.paper SET {change}"));
        assert!(done.is_err(), "{change}");
    }
    assert!(world.as_role("DELETE FROM accounts.paper").is_err());
    let reserved = "movement_id = 'mov_1', state = 'producing'";
    let set = |what: &str| format!("UPDATE accounts.paper SET {what}");
    world.as_role(&set(reserved)).unwrap();
    for change in [
        "movement_id = 'mov_2'",
        "state = 'ready'",
        "state = 'failed'",
        "state = 'awaiting_payment', movement_id = NULL",
    ] {
        assert!(world.as_role(&set(change)).is_err(), "{change}");
    }
}

// Verifies: ACC-054 (I).
#[tokio::test]
async fn a_large_file_comes_in_parts_that_an_answer_can_carry() {
    let world = active().await;
    let file: Vec<u8> = b"%PDF-".iter().copied().cycle().take(100_000).collect();
    world.desk.state().pdf = file;
    let begun = asked(&world, 1, november(AccountFormat::Pdf))
        .await
        .unwrap();
    world.make().await;
    let mut letters = Vec::new();
    for position in 0..3 {
        let part = fetched(&world, begun.id, Some(position))
            .await
            .unwrap()
            .part;
        let part = part.unwrap();
        assert_eq!(part.size, Some(100_000));
        letters.push(part.content.as_str().len());
    }
    assert_eq!(letters, [65_536, 65_536, 2_264]);
    let past = fetched(&world, begun.id, Some(3)).await;
    assert_eq!(past.unwrap_err(), "WLT-0002");
}

/// A letter from the request to the file.
async fn whole_letter(world: &World) {
    letter(world, 1).await.unwrap();
    world.desk.state().charged = Charged::Reserved(MovementId::parse(FEE_MOVEMENT).unwrap());
    paid(world).await;
    for _ in 0..4 {
        world.make().await;
        world.wait(61);
    }
}

// Verifies: ACC-056 (F), ACC-057 (I), ACC-052 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_call_outside_leaves_one_letter_and_one_fee() {
    for stop in 1..60 {
        let world = Arc::new(active().await);
        world.desk.state().stop = Some(stop);
        let mut first = tokio::task::JoinSet::new();
        let running = Arc::clone(&world);
        first.spawn(async move { whole_letter(&running).await });
        let done = first.join_next().await.unwrap();
        world.desk.state().stop = None;
        world.wait(61);
        whole_letter(&world).await;
        let end =
            "count(*) || ' ' || min(state) || ' ' || min(fee_order) || ' ' || bool_and(fee_done)";
        assert_eq!(world.of_paper(end), "1 ready book true", "stop {stop}");
        assert_eq!(world.events("statementReady"), 1, "stop {stop}");
        let table = world.desk.state();
        let orders = table.done.iter().filter(|d| *d != "charge");
        // A repeat of the order names the same movement.
        for order in orders {
            assert_eq!(*order, format!("Book {FEE_MOVEMENT}"), "stop {stop}");
        }
        // The one file that is given out is the one whose hash is kept.
        assert_eq!(table.files.len(), 1, "stop {stop}");
        drop(table);
        if done.is_ok() {
            assert!(stop > 10, "too few calls");
            return;
        }
    }
    panic!("never ran through");
}

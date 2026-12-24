// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Journals: what is stored, what is refused, and what a repeat gets.

use kit_ids::{HoldId, JournalId, LedgerAccountId};
use kit_money::{Currency, Money};
use ledger::LedgerSide::{Credit, Debit};
use ledger::{
    Fault, GetJournalRequest, LedgerError, LedgerHoldCapture, LedgerPosting, PostRequest,
};

use crate::world::{DAY, World, code, date, money, refusal, settings};

// Verifies: LED-011, LED-015, LED-016, LED-017, LED-018, LED-020.
#[tokio::test(flavor = "multi_thread")]
async fn a_journal_is_stored_whole_with_positions_and_balances() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let fees = world.account("4000").await;
    let posting = world.posting(
        "pay",
        &[(wallet, Debit, 30), (bank, Credit, 20), (fees, Credit, 10)],
    );
    let journal = world.post(&posting).await.unwrap();
    let places: Vec<_> = journal
        .lines
        .iter()
        .map(|line| {
            let balance = line.balance_after.map(Money::minor_units);
            (line.line_no, line.account_id, line.account_seq, balance)
        })
        .collect();
    let expected = [
        (1, wallet, Some(2), Some(470)),
        (2, bank, Some(2), Some(480)),
        (3, fees, Some(1), Some(10)),
    ];
    assert_eq!(places, expected);
    assert_eq!(
        (journal.movement_id, &journal.rule),
        (posting.movement_id, &posting.rule)
    );
    assert_eq!(
        (journal.business_date, journal.value_date),
        (date(DAY), date(DAY))
    );
    let clock = world.db.ask(&format!(
        "SELECT to_timestamp({}::numeric / 1000) BETWEEN now() - interval '1 min' AND now()",
        journal.posted_at.unix_millis()
    ));
    assert_eq!(
        clock, "t",
        "the time is that of the database, not that of the program"
    );
    let request = GetJournalRequest {
        journal_id: journal.id,
    };
    let read = world
        .context()
        .read(async |rx| world.ledger.get_journal(rx, &request).await)
        .await;
    assert_eq!(read.unwrap(), journal);
    assert_eq!(world.events("journalPosted"), "2");
    world.agrees();
}

// Verifies: LED-010, LED-011.
// Example: LED-010/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_journal_that_does_not_balance_stores_nothing() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let before = world.stored();
    let posting = world.posting("a", &[(wallet, Debit, 100), (bank, Credit, 99)]);
    assert_eq!(
        refusal(world.post(&posting).await),
        "WLT-1000 JOURNAL_UNBALANCED"
    );
    assert_eq!(world.stored(), before);
}

// Verifies: LED-010, LED-021.
// Example: LED-010/b.
#[tokio::test(flavor = "multi_thread")]
async fn each_currency_balances_on_its_own() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let naira = Money::new(Currency::parse("NGN").unwrap(), 100);
    let mut posting = world.transfer("b", wallet, bank, 100);
    posting.lines[1].amount = naira;
    let before = world.stored();
    assert_eq!(
        refusal(world.post(&posting).await),
        "WLT-1000 JOURNAL_UNBALANCED"
    );
    assert_eq!(world.stored(), before);
}

// Verifies: LED-021.
#[tokio::test(flavor = "multi_thread")]
async fn an_exchange_goes_through_the_positions_of_both_currencies() {
    let world = World::new().await;
    let (wallet, _) = world.funded(5800).await;
    let dollars = Currency::parse("USD").unwrap();
    let in_dollars = |chart| ledger::OpenAccountRequest {
        currency: dollars,
        ..world.request(chart)
    };
    let target = world.open(in_dollars("2000")).await.unwrap().id;
    let position = world.account("1400").await;
    let other_position = world.open(in_dollars("1400")).await.unwrap().id;
    let mut posting = world.posting(
        "exchange",
        &[
            (wallet, Debit, 5750),
            (position, Credit, 5750),
            (other_position, Debit, 100),
            (target, Credit, 100),
        ],
    );
    for line in &mut posting.lines[2..] {
        line.amount = Money::new(dollars, 100);
    }
    world.post(&posting).await.unwrap();
    assert_eq!(world.amounts(target).await, (100, 0, 100));
    assert_eq!(world.amounts(position).await, (-5750, 0, -5750));
    world.agrees();
}

// Verifies: LED-012, LED-018, LED-020, LED-022, LED-031.
#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_have_the_form_of_a_journal_is_refused() {
    let world = World::with(settings().with_max_lines(10).unwrap()).await;
    let (wallet, bank) = world.funded(500).await;
    let good = || world.transfer("good", wallet, bank, 5);
    let with = |change: &dyn Fn(&mut LedgerPosting)| {
        let mut posting = good();
        change(&mut posting);
        posting
    };
    let unknown = LedgerAccountId::new(&*world.clock, &*world.random);
    let invalid = |field: &str| format!("InvalidRequest {{ field: \"{field}\" }}");
    let mut too_long = vec![(wallet, Debit, 1); 10];
    too_long.push((bank, Credit, 10));
    let cases = [
        (with(&|p| p.lines.clear()), invalid("lines")),
        (with(&|p| p.lines.truncate(1)), invalid("lines")),
        (
            with(&|p| p.lines.iter_mut().for_each(|l| l.amount = money(0))),
            invalid("lines"),
        ),
        (
            with(&|p| p.lines.iter_mut().for_each(|l| l.amount = money(-5))),
            invalid("lines"),
        ),
        (
            world.posting("long", &too_long),
            "WLT-1012 TOO_MANY_LINES".to_owned(),
        ),
        (
            with(&|p| p.lines[0].account_id = unknown),
            "WLT-1001 ACCOUNT_NOT_FOUND".to_owned(),
        ),
        (with(&|p| p.kind = code("Not/a-word")), invalid("kind")),
        (with(&|p| p.kind = code("reversal")), invalid("kind")),
        (
            with(&|p| p.reverses = Some(JournalId::new(&*world.clock, &*world.random))),
            invalid("kind"),
        ),
        (
            with(&|p| p.value_date = Some(date("2026-03-11"))),
            invalid("value_date"),
        ),
        (
            with(&|p| p.value_date = Some(date("2026-02-07"))),
            invalid("value_date"),
        ),
        (
            with(&|p| p.business_date = Some(date("2026-03-09"))),
            "WLT-1008 DAY_CLOSED".to_owned(),
        ),
        (
            with(&|p| p.business_date = Some(date("2026-03-11"))),
            "WLT-1008 DAY_CLOSED".to_owned(),
        ),
        (
            with(&|p| {
                p.captures.push(LedgerHoldCapture {
                    hold_id: HoldId::new(&*world.clock, &*world.random),
                    amount: money(5),
                    release_rest: false,
                });
            }),
            "NotFound".to_owned(),
        ),
    ];
    let before = world.stored();
    for (posting, expected) in cases {
        assert_eq!(refusal(world.post(&posting).await), expected);
    }
    assert_eq!(world.stored(), before);
    let currency = with(&|p| {
        let dollars = Money::new(Currency::parse("USD").unwrap(), 5);
        p.lines.iter_mut().for_each(|line| line.amount = dollars);
    });
    assert_eq!(
        refusal(world.post(&currency).await),
        "WLT-1005 CURRENCY_MISMATCH"
    );
    let earliest = with(&|p| p.value_date = Some(date("2026-02-08")));
    let journal = world.post(&earliest).await.unwrap();
    assert_eq!(journal.value_date, date("2026-02-08"));
    assert_eq!(journal.business_date, date(DAY));
}

// Verifies: LED-013.
// Example: LED-013/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_gets_the_same_journal_and_changes_nothing() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let posting = world.transfer("once", wallet, bank, 100);
    let first = world.post(&posting).await.unwrap();
    let before = world.stored();
    assert_eq!(world.post(&posting).await.unwrap(), first);
    world.turn("2026-03-11").await;
    let events = world.stored();
    assert_eq!(
        world.post(&posting).await.unwrap(),
        first,
        "also on the next day"
    );
    let mut expecting = posting.clone();
    expecting.business_date = Some(date(DAY));
    assert_eq!(world.post(&expecting).await.unwrap(), first);
    assert_eq!(world.stored(), events);
    assert_eq!(world.amounts(wallet).await, (400, 0, 400));
    assert_ne!(events, before, "the new day has its event");
}

// Verifies: LED-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_known_key_with_any_other_content_is_refused() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let posting = world.transfer("once", wallet, bank, 100);
    world.post(&posting).await.unwrap();
    let before = world.stored();
    let other = |change: &dyn Fn(&mut LedgerPosting)| {
        let mut posting = posting.clone();
        change(&mut posting);
        posting
    };
    let changed = [
        other(&|p| p.lines.iter_mut().for_each(|line| line.amount = money(101))),
        other(&|p| p.lines.swap(0, 1)),
        other(&|p| (p.lines[0].side, p.lines[1].side) = (Credit, Debit)),
        other(&|p| p.lines[0].amount = money(1)),
        other(&|p| p.movement_id = world.movement()),
        other(&|p| p.rule = code("transfer:2")),
        other(&|p| p.kind = code("fee")),
        other(&|p| p.value_date = Some(date("2026-03-09"))),
        other(&|p| p.business_date = Some(date("2026-03-11"))),
        other(&|p| {
            p.kind = code("reversal");
            p.reverses = Some(JournalId::new(&*world.clock, &*world.random));
        }),
        other(&|p| {
            p.captures.push(LedgerHoldCapture {
                hold_id: HoldId::new(&*world.clock, &*world.random),
                amount: money(5),
                release_rest: false,
            });
        }),
    ];
    for posting in changed {
        assert_eq!(refusal(world.post(&posting).await), "KeyReused");
    }
    assert_eq!(world.stored(), before);
}

// Verifies: LED-024.
#[tokio::test(flavor = "multi_thread")]
async fn too_little_money_names_the_account_and_what_it_has() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let before = world.stored();
    let refused = world.post(&world.transfer("much", wallet, bank, 501)).await;
    let Err(Fault::Refused(LedgerError::InsufficientFunds {
        account_id,
        available,
    })) = refused
    else {
        panic!("another answer");
    };
    assert_eq!((account_id, available), (wallet, money(500)));
    assert_eq!(world.stored(), before);
    // Two lines of one account count together, whatever their order.
    let both = world.posting(
        "both",
        &[
            (wallet, Debit, 900),
            (wallet, Credit, 400),
            (bank, Credit, 500),
        ],
    );
    let journal = world.post(&both).await.unwrap();
    assert_eq!(journal.lines[0].balance_after, Some(money(-400)));
    assert_eq!(world.amounts(wallet).await, (0, 0, 0));
    world.agrees();
}

// Verifies: LED-022.
// Example: LED-022/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_journal_is_reversed_once_with_its_own_lines() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let tax = world.account("2500").await;
    let fee = world.posting(
        "fee",
        &[(wallet, Debit, 30), (bank, Credit, 25), (tax, Credit, 5)],
    );
    let first = world.post(&fee).await.unwrap();
    let mirror = |key: &str, lines: [i64; 3]| {
        let lines = [
            (wallet, Credit, lines[0]),
            (bank, Debit, lines[1]),
            (tax, Debit, lines[2]),
        ];
        let mut posting = world.posting(key, &lines);
        posting.kind = code("reversal");
        posting.reverses = Some(first.id);
        posting
    };
    let other = refusal(world.post(&mirror("r0", [20, 15, 5])).await);
    assert_eq!(other, "InvalidRequest { field: \"lines\" }");
    let reversal = mirror("r1", [30, 25, 5]);
    let done = world.post(&reversal).await.unwrap();
    assert_eq!(done.reverses, Some(first.id));
    assert_eq!(world.amounts(wallet).await, (500, 0, 500));
    let before = world.stored();
    let second = refusal(world.post(&mirror("r2", [30, 25, 5])).await);
    assert_eq!(second, "WLT-1009 ALREADY_REVERSED");
    assert_eq!(
        world.post(&reversal).await.unwrap(),
        done,
        "a repeat is no second one"
    );
    let mut unknown = mirror("r3", [30, 25, 5]);
    unknown.reverses = Some(JournalId::new(&*world.clock, &*world.random));
    assert_eq!(refusal(world.post(&unknown).await), "NotFound");
    assert_eq!(world.stored(), before);
    world.agrees();
}

// Verifies: LED-011, LED-013.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_leaves_the_transaction_of_the_caller_usable() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let request = |key, units| PostRequest {
        posting: world.transfer(key, wallet, bank, units),
    };
    let (much, little) = (request("much", 501), request("little", 499));
    let stored = world
        .change("ledger.Post", async |ledger, tx| {
            let refused = ledger.post(tx, &much).await;
            assert!(matches!(refused, Err(Fault::Refused(_))));
            ledger.post(tx, &little).await
        })
        .await;
    assert!(stored.is_ok());
    assert_eq!(world.amounts(wallet).await, (1, 0, 1));
}

// Verifies: LED-020, LED-063.
#[tokio::test(flavor = "multi_thread")]
async fn a_rule_without_version_and_an_adjustment_without_two_staff_are_refused() {
    let world = World::new().await;
    let (wallet, bank) = world.funded(500).await;
    let before = world.stored();
    for rule in ["transfer", "transfer:0", "transfer/1", "transfer:01", ":1"] {
        let mut posting = world.transfer(rule.trim_start_matches(':'), wallet, bank, 1);
        posting.rule = code(rule);
        assert_eq!(
            refusal(world.post(&posting).await),
            "InvalidRequest { field: \"rule\" }",
            "{rule}"
        );
    }
    let mut posting = world.transfer("adjust", wallet, bank, 1);
    posting.kind = code("adjustment");
    assert_eq!(refusal(world.post(&posting).await), "NotAllowed");
    assert_eq!(world.stored(), before);
}

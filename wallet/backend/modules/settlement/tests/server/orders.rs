// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What two people sign, and what no signature can open: payments, the booking of the day, the end
//! of exceptions, positions and proposals, and the levels of the platform.

use kit_contract::{Caller, Code, Halt};
use kit_money::{Currency, Money};
use settlement::*;

use crate::far::{ACCOUNT_1000, BANK, DAY, crossing, entry, statement};
use crate::faults::{events, resume};
use crate::state;
use crate::world::{MERCHANT, World, admitted, line};

const BILLER: &str = "bil_01m8qedc00e008000000000001";

fn etb(units: i64) -> Money {
    Money::new(Currency::parse("ETB").unwrap(), units)
}

fn code(text: &str) -> Code {
    Code::parse(text).unwrap()
}

fn registered(world: &World) {
    let mut parts = world.parts.state();
    for (id, whose) in [("dst-7", BILLER), ("dst-8", "institution")] {
        let account = crate::world::entry(id, whose, "pty_1");
        parts.accounts.insert(id.to_owned(), account);
    }
}

fn payment(purpose: SettlementPaymentPurpose, units: i64) -> PayCounterpartyRequest {
    let whom = purpose == SettlementPaymentPurpose::NetPayment;
    PayCounterpartyRequest {
        purpose,
        counterparty: whom.then(|| code(BILLER)),
        amount: Some(etb(units)),
        account_id: Some(ACCOUNT_1000.parse().unwrap()),
        destination_id: Some(code(if whom { "dst-7" } else { "dst-8" })),
        run_id: None,
        reason_code: code("agreement"),
    }
}

async fn pay(world: &World, key: u32, request: PayCounterpartyRequest) -> Result<usize, String> {
    let admitted = admitted::<op::PayCounterparty>(Caller::Staff, key);
    let mut context = world.context();
    let paid = world
        .module
        .pay_counterparty(&mut context, &admitted, request);
    told(paid.await.map(|paid| paid.movement_ids.len()))
}

fn told<A>(answer: Result<A, Halt<SettlementError>>) -> Result<A, String> {
    answer.map_err(|no| {
        let text = format!("{no:?}");
        let at = text.find("WLT-").unwrap();
        text[at..at + 8].to_owned()
    })
}

fn moved(world: &World) -> usize {
    world.parts.state().far.movements.len()
}

/// One compared day with a line that nothing explains; the ID of the run.
async fn compared(world: &World, lines: Vec<Entry>, crossings: Vec<Crossing>) -> String {
    {
        let far = &mut world.parts.state().far;
        far.statements = vec![statement(100_000_000, lines)];
        far.crossings = crossings;
    }
    let mut context = world.context();
    let done = world.module.compare(&mut context, BANK, DAY).await;
    assert_eq!(done, Ok(()));
    world.ask("SELECT id FROM settlement.run")
}

fn exception(world: &World) -> String {
    world.ask(
        "SELECT id FROM settlement.exception WHERE state <> 'resolved' ORDER BY row_id LIMIT 1",
    )
}

async fn resolve(world: &World, key: u32, id: &str, how: &str) -> Result<String, String> {
    let request = serde_json::json!({"exceptionId": id, "resolution": how, "evidence": ["FT1"],
        "reasonCode": "checked"});
    let request: ResolveExceptionRequest = kit_contract::Wire::accept(request).unwrap();
    let admitted = admitted::<op::ResolveException>(Caller::Staff, key);
    let mut context = world.context();
    let done = world
        .module
        .resolve_exception(&mut context, &admitted, request);
    told(done.await.map(|done| format!("{:?}", done.exception.state)))
}

// Verifies: STL-045 (I), STL-046 (I).
// Example: STL-046/a (I).
#[tokio::test]
async fn a_payment_is_never_more_than_ledger_report_and_proof_allow() {
    use SettlementPaymentPurpose::{IncomeWithdrawal, NetPayment};
    let world = World::new().await;
    registered(&world);
    world.parts.state().far.owed = (1000, 900);
    world.parts.state().far.own.own_money = 10_000_000;
    let refused = |code: &str| Err(code.to_owned());
    assert_eq!(
        pay(&world, 1, payment(NetPayment, 901)).await,
        refused("WLT-0002")
    );
    assert_eq!(
        pay(&world, 2, payment(IncomeWithdrawal, 12_000_000)).await,
        refused("WLT-1263")
    );
    // Two together are more than the own money, whatever the order of the keys.
    let (one, two) = (
        payment(IncomeWithdrawal, 6_000_000),
        payment(IncomeWithdrawal, 6_000_000),
    );
    let both = futures(pay(&world, 3, one), pay(&world, 4, two)).await;
    let good = [&both.0, &both.1]
        .into_iter()
        .filter(|r| **r == Ok(1))
        .count();
    assert_eq!(good, 1, "{both:?}");
    world.parts.state().far.own.covered = false;
    assert_eq!(
        pay(&world, 5, payment(IncomeWithdrawal, 1)).await,
        refused("WLT-1263")
    );
    // Neither an account that is not registered nor one of somebody else.
    let mut other = payment(NetPayment, 10);
    other.destination_id = Some(code("dst-8"));
    assert_eq!(pay(&world, 6, other).await, refused("WLT-1264"));
    world.parts.state().far.refuses_signing = true;
    assert_eq!(
        pay(&world, 7, payment(NetPayment, 10)).await,
        refused("WLT-0012")
    );
    assert_eq!(moved(&world), 1);
}

async fn futures<A, B>(a: impl Future<Output = A>, b: impl Future<Output = B>) -> (A, B) {
    tokio::join!(a, b)
}

// Verifies: STL-045 (F), STL-091 (F).
#[tokio::test]
async fn an_unknown_answer_leaves_one_order_that_is_asked_again() {
    use SettlementPaymentPurpose::NetPayment;
    let world = World::new().await;
    registered(&world);
    world.parts.state().far.script = [Payment::Unknown, Payment::Unknown].into();
    let answer = pay(&world, 1, payment(NetPayment, 1_200_000)).await;
    assert_eq!(answer, Err("WLT-0010".to_owned()));
    // It is under way: a second one would be more than what is owed.
    let second = pay(&world, 2, payment(NetPayment, 1_200_000)).await;
    assert_eq!(second, Err("WLT-0002".to_owned()));
    world.module.tend(&mut world.context()).await.unwrap();
    world.module.tend(&mut world.context()).await.unwrap();
    assert_eq!(pay(&world, 1, payment(NetPayment, 1_200_000)).await, Ok(1));
    let names: Vec<_> = {
        let far = &world.parts.state().far;
        far.posted.iter().map(|p| p.name.clone()).collect()
    };
    assert!(names.len() >= 2 && names.iter().all(|name| *name == names[0]));
    assert_eq!(moved(&world), 1);
}

// Verifies: STL-068 (P), STL-085 (S).
#[tokio::test]
async fn the_booking_of_the_day_is_signed_once_and_reaches_the_statement() {
    let world = World::new().await;
    registered(&world);
    let lines = vec![entry(1, "R", 7000), entry(2, "", -300)];
    let run = compared(&world, lines, vec![crossing("R", 7000)]).await;
    let book = |run: &str| PayCounterpartyRequest {
        purpose: SettlementPaymentPurpose::BookingOfTheDay,
        counterparty: None,
        amount: None,
        account_id: None,
        destination_id: None,
        run_id: Some(run.parse().unwrap()),
        reason_code: code("statement"),
    };
    assert_eq!(pay(&world, 1, book(&run)).await, Ok(2));
    assert_eq!(pay(&world, 1, book(&run)).await, Ok(2));
    let sum = |world: &World| -> i64 {
        let far = &world.parts.state().far;
        let signed = |p: &Posting| if p.debit { -p.amount } else { p.amount };
        far.posted.iter().map(signed).sum()
    };
    assert_eq!(sum(&world), 6700);
    let unclear =
        world.ask("SELECT side, amount FROM settlement.posting WHERE purpose = 'unclear'");
    assert_eq!(unclear, "debit|300");
    // Money left this account without a movement: it pays nothing, and nothing is proposed.
    let no = pay(&world, 3, payment(SettlementPaymentPurpose::NetPayment, 10)).await;
    assert_eq!(no, Err("WLT-0018".to_owned()));
    world.parts.state().far.needs = vec![needed(Need::Net {
        ledger: 10,
        reported: 10,
    })];
    world.module.tend(&mut world.context()).await.unwrap();
    assert_eq!(world.ask("SELECT count(*) FROM settlement.proposal"), "0");
    let told = world.parts.state().far.errands.clone();
    let highest = |e: &&(String, Errand)| matches!(&e.1, Errand::Alert { highest: true, .. });
    assert_eq!(told.iter().filter(highest).count(), 1);
    // The statement goes to the watch with the item that nothing explains.
    let items = told.iter().find_map(|e| match &e.1 {
        Errand::PutStatement { items, .. } => Some(items.clone()),
        _ => None,
    });
    assert_eq!(items, Some(vec![(2, true, 300)]));
}

fn needed(need: Need) -> Needed {
    Needed {
        counterparty: BILLER.to_owned(),
        currency: "ETB".to_owned(),
        account_id: ACCOUNT_1000.to_owned(),
        destination_id: "dst-7".to_owned(),
        need,
    }
}

// Verifies: STL-080 (I), STL-080 (F), STL-082 (I), STL-083 (F).
#[tokio::test]
async fn an_exception_ends_once_and_only_as_its_kind_allows() {
    let world = World::new().await;
    compared(&world, vec![entry(1, "", 5000)], Vec::new()).await;
    let id = exception(&world);
    for how in ["reversal", "return", "network_cost", "nothing"] {
        assert_eq!(
            resolve(&world, 1, &id, how).await,
            Err("WLT-1259".to_owned()),
            "{how}"
        );
    }
    // The movement certainly fails: the exception is open again.
    world.parts.state().far.script = [Payment::Failed {
        movement_id: None,
        reason: "refused".to_owned(),
    }]
    .into();
    let failed = resolve(&world, 2, &id, "network_settlement").await;
    assert_eq!(failed, Err("WLT-0006".to_owned()));
    let state = "SELECT state FROM settlement.exception";
    assert_eq!(world.ask(state), "open");
    // While nobody knows it stays proposed, and the worker finishes it.
    world.parts.state().far.script = [Payment::Unknown].into();
    let unknown = resolve(&world, 3, &id, "network_settlement").await;
    assert_eq!(unknown, Ok("Proposed".to_owned()));
    let other = resolve(&world, 4, &id, "adjustment").await;
    assert_eq!(other, Err("WLT-1261".to_owned()));
    world.module.tend(&mut world.context()).await.unwrap();
    assert_eq!(world.ask(state), "resolved");
    let late = resolve(&world, 5, &id, "adjustment").await;
    assert_eq!(late, Err("WLT-1261".to_owned()));
    assert_eq!(events(&world, "exceptionOpened"), "1");
    assert_eq!(events(&world, "exceptionResolved"), "1");
    world.module.tend(&mut world.context()).await.unwrap();
    let far = &world.parts.state().far;
    let queue: Vec<_> = far
        .errands
        .iter()
        .map(|e| &e.0)
        .filter(|n| n.starts_with("queue"))
        .collect();
    assert_eq!(
        queue,
        [&format!("queue_put/{id}"), &format!("queue_withdraw/{id}")]
    );
    assert_eq!(far.movements.len(), 2);
}

// Verifies: STL-083 (F).
#[tokio::test]
async fn a_signature_and_a_later_statement_never_both_act() {
    for round in 0..4 {
        let world = World::new().await;
        // The payment is missing outside; the next statement will show it.
        compared(&world, Vec::new(), vec![crossing("R", -5000)]).await;
        let id = exception(&world);
        let (mut head, lines) = statement(100_000_000, vec![entry(1, "R", -5000)]);
        "2026-335".clone_into(&mut head.number);
        "2026-12-01".clone_into(&mut head.business_date);
        head.covers_from = crate::far::at("2026-11-30T21:00:00.000Z");
        head.covers_to = crate::far::at("2026-12-01T21:00:00.000Z");
        world.parts.state().far.statements = vec![(head, lines)];
        world.parts.state().far.crossings = Vec::new();
        let mut context = world.context();
        let compare = async {
            tokio::time::sleep(std::time::Duration::from_millis(round * 15)).await;
            world.module.compare(&mut context, BANK, "2026-12-01").await
        };
        let (signed, compared) = futures(resolve(&world, 1, &id, "reversal"), compare).await;
        assert_eq!(compared, Ok(()));
        let how = world.ask("SELECT resolution FROM settlement.exception ORDER BY row_id LIMIT 1");
        match signed {
            Ok(_) => assert_eq!((how.as_str(), moved(&world)), ("reversal", 1)),
            Err(no) => {
                assert_eq!((no.as_str(), how.as_str()), ("WLT-1261", "match"));
                assert_eq!(moved(&world), 0);
            }
        }
    }
}

// Verifies: STL-040 (I), STL-041 (F), STL-041 (E), STL-042 (E).
// Example: STL-041/a (I).
#[tokio::test]
async fn a_position_is_cut_off_at_its_cap_and_opens_below_the_first_share() {
    let world = World::new().await;
    let mut seen = 0;
    let mut look = async |owed_to_us: i64| {
        seen += 1;
        world.parts.state().far.facts = Some(Facts {
            owed_to_us,
            owed_by_us: 0,
            in_flight: 0,
            daily: 200_000_000,
            refill_days: 2,
            seen,
        });
        let mut context = world.context();
        let done = world.module.moved(&mut context, BILLER, "ETB").await;
        assert_eq!(done, Ok(()));
        world.ask("SELECT state, exposure FROM settlement.position")
    };
    assert_eq!(look(400_000_000).await, "normal|400000000");
    assert_eq!(look(599_800_000).await, "warned|599800000");
    assert_eq!(look(600_200_000).await, "cut_off|600200000");
    // Between the first share and the cap it stays closed.
    assert_eq!(look(500_000_000).await, "cut_off|500000000");
    assert_eq!(look(300_200_000).await, "normal|300200000");
    assert_eq!(events(&world, "positionChanged"), "3");
    let told = world.parts.state().far.errands.clone();
    let worst = |e: &&(String, Errand)| matches!(&e.1, Errand::Alert { highest: true, .. });
    assert_eq!(told.iter().filter(worst).count(), 1);
    // Old news never replaces new news, and without an answer nothing changes.
    world.parts.state().far.facts = Some(Facts {
        owed_to_us: 0,
        owed_by_us: 0,
        in_flight: 0,
        daily: 1,
        refill_days: 0,
        seen: 2,
    });
    let mut context = world.context();
    let moved = world.module.moved(&mut context, BILLER, "ETB").await;
    assert_eq!(moved, Ok(()));
    let now = "SELECT state, exposure FROM settlement.position";
    assert_eq!(world.ask(now), "normal|300200000");
    world.parts.state().far.facts = None;
    assert!(
        world
            .module
            .moved(&mut context, BILLER, "ETB")
            .await
            .is_err()
    );
}

// Verifies: STL-043 (I), STL-044 (E), STL-044 (I).
// Example: STL-044/a (I).
#[tokio::test]
async fn what_is_too_much_is_told_every_day_and_proposed_once() {
    let world = World::new().await;
    registered(&world);
    let mut unregistered = needed(Need::Advance {
        rest: 0,
        expected_use: 10,
    });
    unregistered.destination_id = "dst-8".to_owned();
    let supply = needed(Need::Supply {
        held: 900_000_000,
        need: 300_000_000,
        reserve: 50_000_000,
    });
    world.parts.state().far.needs = vec![unregistered, supply];
    for day in ["2026-12-01", "2026-12-01", "2026-12-02"] {
        day.clone_into(&mut world.parts.state().today);
        world.module.tend(&mut world.context()).await.unwrap();
    }
    let rows = world.ask("SELECT day, purpose, amount FROM settlement.proposal ORDER BY day");
    let row = |day| format!("{day}|supply|550000000");
    assert_eq!(rows, [row("2026-12-01"), row("2026-12-02")].join("\n"));
    let told = world.parts.state().far.errands.len();
    assert_eq!(told, 2);
}

// Verifies: STL-092 (F), STL-093 (F), STL-093 (S).
// Example: STL-092/a (I).
#[tokio::test]
async fn a_stop_and_a_level_keep_the_money_in_and_lose_nothing() {
    let world = World::agreed(100, 0).await;
    world.parts.state().far.exit_closed = true;
    let mut ids = Vec::new();
    for (seq, amount) in [(1, 1_000_000), (2, 2_000_000), (3, 3_000_000)] {
        world.parts.state().lines.push(line(seq, amount, 0, 0));
        let id = world.cut().await.unwrap();
        // Nothing was paid yet, so that each waits for people as a first one.
        if state(&world, &id) == "held" {
            crate::approve(
                &world,
                &id,
                90 + u32::try_from(seq).unwrap(),
                SettlementBatchDecision::Release,
            )
            .await;
        }
        ids.push(id);
    }
    resume(&world).await;
    for id in &ids {
        assert_eq!(state(&world, id), "approved");
    }
    world.parts.state().far.exit_closed = false;
    for level in [Some(Level::ReadOnly), Some(Level::Closed), None] {
        world.parts.state().far.level = level;
        resume(&world).await;
        assert!(world.parts.state().submitted.is_empty(), "{level:?}");
    }
    // In `safe` staff pays nothing; the way into the wallet stays open.
    world.parts.state().far.level = Some(Level::Safe);
    registered(&world);
    let staff = pay(&world, 1, payment(SettlementPaymentPurpose::NetPayment, 10)).await;
    assert_eq!(staff, Err("WLT-0017".to_owned()));
    for _ in 0..2 {
        resume(&world).await;
    }
    let sent: Vec<i64> = world.parts.state().submitted.iter().map(|s| s.1).collect();
    assert_eq!(sent, [1_000_000, 2_000_000, 3_000_000]);
}

// Verifies: STL-093 (F).
#[tokio::test]
async fn in_safe_only_an_account_used_before_is_paid() {
    let world = World::new().await;
    let mut agreed = crate::world::agreement(100, 0);
    (agreed.to_wallet, agreed.destination_id) = (false, None);
    let mut context = world.context();
    let put = world.module.put_agreement(&mut context, &agreed).await;
    put.unwrap().unwrap();
    let account = format!(
        "INSERT INTO settlement.payout_account (cause_id, counterparty, destination_id, party_id) \
         VALUES (gen_random_uuid(), '{MERCHANT}', 'dst-1', '{}')",
        crate::world::PARTY
    );
    crate::database::owner(&world, "payout_account", &account);
    world.parts.state().far.level = Some(Level::Safe);
    world.parts.state().lines.push(line(1, 1_000_000, 0, 0));
    let first = world.cut().await.unwrap();
    crate::approve(&world, &first, 1, SettlementBatchDecision::Release).await;
    resume(&world).await;
    assert_eq!(state(&world, &first), "approved");
    world.parts.state().far.level = Some(Level::Normal);
    resume(&world).await;
    assert_eq!(state(&world, &first), "paid");
    world.parts.state().far.level = Some(Level::Safe);
    world.parts.state().lines.push(line(2, 1_000_000, 0, 0));
    let second = world.cut().await.unwrap();
    resume(&world).await;
    assert_eq!(state(&world, &second), "paid");
}

// Verifies: STL-094 (I), STL-094 (F).
#[tokio::test]
async fn an_item_that_is_due_is_transferred_exactly_once() {
    let world = World::new().await;
    world.parts.state().far.item = Some(Item {
        amount: 4200,
        currency: "ETB".to_owned(),
    });
    world.parts.state().far.script = [Payment::Unknown].into();
    let mut context = world.context();
    for _ in 0..3 {
        world.module.item_due(&mut context, "drm_1").await.unwrap();
    }
    world.module.tend(&mut context).await.unwrap();
    assert_eq!(moved(&world), 1);
    let far = &world.parts.state().far;
    assert!(
        far.posted
            .iter()
            .all(|p| p.name == "dormancy/drm_1" && p.amount == 4200)
    );
    let row = "SELECT state, count(*) FROM settlement.posting GROUP BY state";
    assert_eq!(world.ask(row), "done|1");
}

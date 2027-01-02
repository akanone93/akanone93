// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A payment that waits for a service: who asks, who reports, and what each report may do.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use kit_contract::{Admitted, Call, EntityRef, Module, Principal};
use kit_db::{Cause, Work};
use kit_errors::GeneralError;
use kit_ids::{CellId, Clock as _, Instant, MovementId};
use movement::{
    Asked, Fault, Movement, MovementAmountMode, MovementEndpoint, MovementEndpointKind,
    MovementError, MovementQuote, MovementResult, MovementState, NoAnswer, QuoteRequest,
    ReportResultRequest, Service, ServiceHandle, op,
};

use crate::sea::uuid;
use crate::world::{CELL, Person, World, code, key, money};

struct Shown;

impl kit_class::Purpose for Shown {
    fn name(&self) -> &'static str {
        "movement.test"
    }
}

/// The port of the module: what it was asked, and whether it answers.
#[derive(Default)]
pub(crate) struct Desk {
    pub(crate) asked: Mutex<Vec<(MovementId, Asked)>>,
    pub(crate) deaf: AtomicBool,
}

impl Service for Desk {
    fn ask(&self, movement: MovementId, why: Asked) -> Work<'_, (), NoAnswer> {
        self.asked.lock().unwrap().push((movement, why));
        let deaf = self.deaf.load(Ordering::SeqCst);
        Box::pin(async move { if deaf { Err(NoAnswer) } else { Ok(()) } })
    }
}

pub(crate) struct Shop {
    pub(crate) world: World,
    pub(crate) savings: ServiceHandle,
    pub(crate) desk: Arc<Desk>,
}

pub(crate) async fn shop() -> Shop {
    let world = World::new().await;
    let desk = Arc::new(Desk::default());
    let savings = world.engine.service(Module::Savings, desk.clone()).unwrap();
    Shop {
        world,
        savings,
        desk,
    }
}

fn request(who: &Person, kind: &str, units: i64, service_step: bool) -> QuoteRequest {
    let endpoint = |kind, reference: String| MovementEndpoint {
        kind,
        reference: Some(EntityRef::parse(&reference).unwrap()),
        account_id: None,
        account_code: None,
    };
    QuoteRequest {
        movement_type: code(kind),
        source: endpoint(MovementEndpointKind::Wallet, who.wallet.to_string()),
        destination: endpoint(
            MovementEndpointKind::Partner,
            crate::fixtures::PARTNER.to_owned(),
        ),
        amount_mode: MovementAmountMode::Send,
        amount: money(units),
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        service_step,
        parent_id: None,
        relation: None,
        mandate: None,
        counter: None,
        counter_receiver: None,
    }
}

impl Shop {
    async fn quote(&self, who: &Person, units: i64) -> Result<MovementQuote, Fault> {
        let of_key = key(self.world.next());
        let admitted = self.world.admitted::<op::Quote>(who, None, of_key).unwrap();
        let asked = request(who, "partner_payment", units, true);
        let mut context = self.world.context();
        let answer = self.savings.quote(&mut context, &admitted, asked).await?;
        Ok(answer.quote)
    }

    /// A premium that the person has confirmed and that waits for the insurer.
    pub(crate) async fn reserved(&self, who: &Person, units: i64) -> Movement {
        let quote = self.quote(who, units).await.unwrap();
        let of_key = key(self.world.next());
        self.world.submit(who, &quote, of_key, true).await.unwrap()
    }

    async fn says(
        &self,
        handle: &ServiceHandle,
        (module, of): (Module, &Movement),
        (result, units, last): (MovementResult, i64, bool),
        of_key: u32,
    ) -> Result<(), Fault> {
        let principal =
            Principal::module(CellId::parse(CELL).unwrap(), module, module.purposes()[0]).unwrap();
        let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
        let call = Call::new(principal, deadline).with_key(key(of_key));
        let admitted: Admitted<op::ReportResult> = Admitted::check(&call).unwrap();
        let request = ReportResultRequest {
            movement_id: of.movement_id,
            result,
            amount: Some(money(units)),
            last,
            reason_code: None,
            network_ref: None,
            statement: None,
        };
        let mut context = self.world.context();
        let (admitted, request) = (&admitted, &request);
        context
            .transaction_boxed(Cause::operation("movement.ReportResult"), |tx| {
                Box::pin(async move { handle.report(tx, admitted, request.clone()).await })
            })
            .await
            .map(|_| ())
    }

    pub(crate) async fn report(
        &self,
        of: &Movement,
        result: MovementResult,
        units: i64,
        last: bool,
    ) -> Result<(), Fault> {
        let of_key = self.world.next();
        let what = (result, units, last);
        self.says(&self.savings, (Module::Savings, of), what, of_key)
            .await
    }

    pub(crate) fn held(&self, of: &Movement) -> (i64, i64, String) {
        let id = uuid(of.movement_id);
        let row = self.world.db.ask(&format!(
            "SELECT captured || ' ' || released || ' ' || state FROM ledger.hold \
             WHERE movement_id = '{id}'"
        ));
        let mut parts = row.split_whitespace();
        let mut next = || parts.next().unwrap().to_owned();
        (next().parse().unwrap(), next().parse().unwrap(), next())
    }

    /// What the journals of the movement have credited to an account of the institution.
    pub(crate) fn credited(&self, of: &Movement, account: &str) -> i64 {
        let id = uuid(of.movement_id);
        self.world.number(&format!(
            "SELECT coalesce(sum(e.amount), 0) FROM ledger.line AS e \
             JOIN ledger.journal AS j ON j.id = e.journal_id \
             JOIN ledger.account AS a ON a.id = e.account_id \
             WHERE j.movement_id = '{id}' AND e.side = 'credit' AND a.code = '{account}'"
        ))
    }
}

// Verifies: MOV-100, MOV-105, MOV-003. Only the handle of the module asks for such a quote, it (S).
// is the quote of the person, and the money is reserved when the movement starts to wait.
#[tokio::test(flavor = "multi_thread")]
async fn a_premium_is_asked_by_the_module_submitted_by_the_person_and_only_reserved() {
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(100_000).await;
    let again = world.engine.service(Module::Savings, shop.desk.clone());
    assert!(again.is_none());
    let other = world.engine.service(Module::Transfers, shop.desk.clone());
    assert!(other.is_none());
    // Without the handle there is no such quote, and there is no fee at all: it has no act.
    let of_key = key(world.next());
    let admitted = world.admitted::<op::Quote>(&alice, None, of_key).unwrap();
    for (kind, step) in [("partner_payment", true), ("partner_payment", false)] {
        let asked = request(&alice, kind, 30_000, step);
        let mut context = world.context();
        let refused = world.engine.quote(&mut context, &admitted, asked).await;
        assert!(refused.is_err(), "{kind} {step}");
    }
    for (kind, step) in [("fee", true), ("partner_payment", false)] {
        let asked = request(&alice, kind, 30_000, step);
        let mut context = world.context();
        let refused = shop.savings.quote(&mut context, &admitted, asked).await;
        assert!(refused.is_err(), "{kind} {step}");
    }
    // A module that may not charge for this partner.
    let cards = world
        .engine
        .service(Module::Cards, shop.desk.clone())
        .unwrap();
    let asked = request(&alice, "partner_payment", 30_000, true);
    let mut context = world.context();
    let refused = cards.quote(&mut context, &admitted, asked).await;
    assert!(matches!(
        refused,
        Err(Fault::Refused(MovementError::DestinationNotUsable))
    ));
    let quote = shop.quote(&alice, 30_000).await.unwrap();
    assert!(quote.service_step);
    let shown = quote.content.as_ref().unwrap();
    assert_eq!(shown.act.as_str(), "payment_partner");
    assert_eq!(
        shown.rows[2].value.reveal_for(&Shown),
        "Insurer One Cooperat*"
    );
    let total = quote.total.minor_units();
    let of_key = key(world.next());
    let waits = world.submit(&alice, &quote, of_key, true).await.unwrap();
    assert_eq!(waits.state, MovementState::Authorised);
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
    assert_eq!(shop.held(&waits), (0, 0, "active".to_owned()));
    assert_eq!(waits.destination.kind, MovementEndpointKind::Partner);
    let id = uuid(waits.movement_id);
    let journals = format!("SELECT count(*) FROM ledger.journal WHERE movement_id = '{id}'");
    assert_eq!(world.number(&journals), 0);
}

// Verifies: MOV-101, MOV-105, MOV-027. Captures in parts never go above the amount, a repeat (I).
// has no second effect, and the parts carry exactly the charges together.
#[tokio::test(flavor = "multi_thread")]
async fn parts_are_captured_once_and_together_book_exactly_what_was_approved() {
    use MovementResult::{Captured, Released};
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(100_000).await;
    let waits = shop.reserved(&alice, 30_000).await;
    let total = waits.total.unwrap().minor_units();
    let first = (Captured, 10_001, false);
    let from = (Module::Savings, &waits);
    shop.says(&shop.savings, from, first, 900).await.unwrap();
    shop.says(&shop.savings, from, first, 900).await.unwrap();
    let reused = shop
        .says(&shop.savings, from, (Captured, 10_002, false), 900)
        .await;
    assert!(matches!(
        reused,
        Err(Fault::General(GeneralError::KeyReused))
    ));
    world.work().await;
    world.work().await;
    assert_eq!(world.state_of(&waits), "authorised");
    let (captured, released, state) = shop.held(&waits);
    assert_eq!((released, state.as_str()), (0, "active"));
    assert_eq!(shop.credited(&waits, "2420"), 10_001);
    assert_eq!(
        captured,
        10_001 + shop.credited(&waits, "4000") + shop.credited(&waits, "2500.service")
    );
    // Above the rest, a part of the rest released, and another module.
    for (result, units) in [(Captured, 20_000), (Released, 1), (Captured, 0)] {
        assert!(shop.report(&waits, result, units, true).await.is_err());
    }
    let cards = world
        .engine
        .service(Module::Cards, shop.desk.clone())
        .unwrap();
    let of_key = world.next();
    let foreign = shop
        .says(
            &cards,
            (Module::Cards, &waits),
            (Captured, 1, false),
            of_key,
        )
        .await;
    assert!(matches!(
        foreign,
        Err(Fault::General(GeneralError::NotFound))
    ));
    let of_key = world.next();
    let posing = shop
        .says(
            &cards,
            (Module::Savings, &waits),
            (Captured, 1, false),
            of_key,
        )
        .await;
    assert!(posing.is_err());
    shop.report(&waits, Captured, 19_999, false).await.unwrap();
    // Before the job has booked it, the whole amount is taken and nothing more is heard.
    let late = shop.report(&waits, Released, 1, true).await;
    assert!(matches!(
        late,
        Err(Fault::General(GeneralError::NotAllowed))
    ));
    let (mut one, mut two) = (world.context(), world.context());
    let (a, b) = tokio::join!(
        world.engine.resume(&mut one, i64::MAX / 2, 50),
        world.engine.resume(&mut two, i64::MAX / 2, 50),
    );
    a.unwrap();
    b.unwrap();
    world.work().await;
    assert_eq!(world.state_of(&waits), "completed");
    assert_eq!(shop.held(&waits), (total, 0, "captured".to_owned()));
    assert_eq!(shop.credited(&waits, "2420"), 30_000);
    let charges = shop.credited(&waits, "4000") + shop.credited(&waits, "2500.service");
    assert_eq!(charges, total - 30_000);
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
}

// Verifies: MOV-102, MOV-107. Example: MOV-105/a. A cancellation goes to the module; only its (I).
// report frees the money, and after a captured part only the rest.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancellation_goes_to_the_module_and_only_its_report_frees_the_money() {
    use MovementResult::{Captured, Released};
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(100_000).await;
    let waits = shop.reserved(&alice, 30_000).await;
    let total = waits.total.unwrap().minor_units();
    let answer = crate::cancel::cancel(world, &alice, &waits).await.unwrap();
    assert_eq!(answer.state, MovementState::Authorised);
    let asked = shop.desk.asked.lock().unwrap().clone();
    assert_eq!(asked, [(waits.movement_id, Asked::Cancellation)]);
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
    shop.desk.deaf.store(true, Ordering::SeqCst);
    let unheard = crate::cancel::cancel(world, &alice, &waits).await;
    assert!(matches!(unheard, Err(Fault::Unsettled(..))));
    shop.report(&waits, Released, 30_000, true).await.unwrap();
    // Both kinds at once: the release is stored, so no capture follows it.
    assert!(shop.report(&waits, Captured, 30_000, true).await.is_err());
    world.work().await;
    assert_eq!(world.state_of(&waits), "cancelled");
    assert_eq!(world.available(alice.wallet).await, 100_000);
    assert_eq!(shop.held(&waits), (0, total, "released".to_owned()));
    assert!(shop.report(&waits, Captured, 1, true).await.is_err());

    let partly = shop.reserved(&alice, 20_000).await;
    shop.report(&partly, Captured, 5_000, false).await.unwrap();
    shop.report(&partly, Released, 15_000, true).await.unwrap();
    world.work().await;
    assert_eq!(world.state_of(&partly), "completed");
    assert_eq!(shop.credited(&partly, "2420"), 5_000);
    let booked = 5_000 + shop.credited(&partly, "4000") + shop.credited(&partly, "2500.service");
    assert_eq!(world.available(alice.wallet).await, 100_000 - booked);
    let events = format!(
        "SELECT count(*) FROM movement.kit_outbox WHERE subject::text = '{}'",
        partly.movement_id
    );
    assert_eq!(world.number(&events), 1);
}

// Verifies: MOV-106. At the end of its lifetime the module is asked, the hold is prolonged and (F).
// staff are told; nothing ends by time, and a silent module changes nothing of that.
#[tokio::test(flavor = "multi_thread")]
async fn at_the_end_of_the_lifetime_the_module_is_asked_and_the_hold_stays() {
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(100_000).await;
    let waits = shop.reserved(&alice, 30_000).await;
    let id = uuid(waits.movement_id);
    let until = format!("SELECT expires_at FROM ledger.hold WHERE movement_id = '{id}'");
    let before = world.db.ask(&until);
    world.work().await;
    assert!(shop.desk.asked.lock().unwrap().is_empty());
    shop.desk.deaf.store(true, Ordering::SeqCst);
    world.at("2027-05-10T11:00:00.000Z");
    let mut context = world.context();
    let resumed = world.engine.resume(&mut context, i64::MAX / 2, 50).await;
    assert!(resumed.is_err());
    let asked = shop.desk.asked.lock().unwrap().clone();
    assert_eq!(asked, [(waits.movement_id, Asked::Lifetime)]);
    assert_eq!(world.state_of(&waits), "authorised");
    assert_eq!(shop.held(&waits), (0, 0, "active".to_owned()));
    assert_ne!(world.db.ask(&until), before);
    let alarms = format!(
        "SELECT count(*) FROM movement.alert WHERE movement_id = '{id}' AND kind = 'deadline'"
    );
    assert_eq!(world.number(&alarms), 1);
}

// Verifies: MOV-012, MOV-101. The program ends at each step of the booking of a report (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_at_any_step_of_a_report_books_it_once() {
    use MovementResult::{Captured, Released};
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(10_000_000).await;
    let mut spent = 0;
    for nth in 1..=8 {
        let waits = shop.reserved(&alice, 1_000).await;
        shop.report(&waits, Captured, 400, false).await.unwrap();
        let rest = if nth % 2 == 0 { Captured } else { Released };
        shop.report(&waits, rest, 600, true).await.unwrap();
        world.engine.stop_at(nth);
        let mut context = world.context();
        let _ = world.engine.resume(&mut context, i64::MAX / 2, 50).await;
        world.engine.stop_at(0);
        world.work().await;
        assert_eq!(world.state_of(&waits), "completed", "{nth}");
        let part = if nth % 2 == 0 { 1_000 } else { 400 };
        assert_eq!(shop.credited(&waits, "2420"), part, "{nth}");
        let (captured, released, _) = shop.held(&waits);
        assert_eq!(
            captured + released,
            waits.total.unwrap().minor_units(),
            "{nth}"
        );
        spent += captured;
    }
    assert_eq!(world.available(alice.wallet).await, 10_000_000 - spent);
}

// Verifies: MOV-105, MOV-107, MOV-016. The role of the module cannot end a payment that waits (S).
// for a service without the report that allows it, nor write the reports by hand.
#[tokio::test(flavor = "multi_thread")]
async fn no_sql_of_the_role_ends_a_service_without_its_report() {
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(100_000).await;
    let waits = shop.reserved(&alice, 30_000).await;
    let id = uuid(waits.movement_id);
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let by_hand = |change: &str| {
        let role = "SET ROLE movement_write";
        world
            .db
            .psql("engine", &["BEGIN", cause, role, change, "COMMIT"])
    };
    for to in ["completed", "cancelled", "failed", "expired", "dispatched"] {
        let change = format!("SELECT movement.step('{id}', 'authorised', '{to}', NULL, 1)");
        let change = if to == "failed" {
            change.replace("NULL", "'WLT-1112'")
        } else {
            change
        };
        assert!(by_hand(&change).is_err(), "{to}");
    }
    for table in ["service", "report", "booked"] {
        let change = format!("DELETE FROM movement.{table}");
        assert!(
            by_hand(&change).unwrap_err().contains("permission"),
            "{table}"
        );
    }
    let note = |module: &str, units: i64| {
        format!(
            "SELECT movement.note_report('{id}', '{module}', gen_random_uuid(), false, \
             {units}, false)"
        )
    };
    assert!(by_hand(&note("cards", 1)).unwrap().contains("foreign"));
    assert!(
        by_hand(&note("savings", 30_001))
            .unwrap()
            .contains("amount")
    );
    let early = format!("SELECT movement.book_report('{id}', 1)");
    assert!(by_hand(&early).unwrap().contains('f'));
    assert_eq!(world.state_of(&waits), "authorised");
}

// Verifies: MOV-105, IDN-054. The person has done their part when the money is reserved: the (F).
// report of the module books it also after their access has ended.
#[tokio::test(flavor = "multi_thread")]
async fn a_capture_is_booked_after_the_payer_has_ended() {
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(100_000).await;
    let waits = shop.reserved(&alice, 30_000).await;
    world.outside.end_of(movement::Gone::Person(alice.party));
    world.outside.end_of(movement::Gone::Session(alice.session));
    shop.report(&waits, MovementResult::Captured, 30_000, true)
        .await
        .unwrap();
    world.work().await;
    assert_eq!(world.state_of(&waits), "completed");
    assert_eq!(shop.credited(&waits, "2420"), 30_000);
}

// Verifies: CRD-080, CRD-084, CRD-085, MOV-105. Cash with a code: only `cards` asks for it, the
// person confirms its end, and its report books the cash at the processor or frees the money.
#[tokio::test(flavor = "multi_thread")]
async fn cash_with_a_code_is_reserved_and_booked_on_the_word_of_the_cards_alone() {
    use MovementResult::{Captured, Released};
    let shop = shop().await;
    let world = &shop.world;
    let alice = world.person(100_000).await;
    let cards = world
        .engine
        .service(Module::Cards, shop.desk.clone())
        .unwrap();
    let asked = || request(&alice, "card_withdrawal", 30_000, true);
    for handle in [None, Some(&shop.savings)] {
        let of_key = key(world.next());
        let admitted = world.admitted::<op::Quote>(&alice, None, of_key).unwrap();
        let mut context = world.context();
        let refused = match handle {
            Some(handle) => handle.quote(&mut context, &admitted, asked()).await,
            None => world.engine.quote(&mut context, &admitted, asked()).await,
        };
        let none = MovementError::TypeNotAvailable;
        assert!(matches!(refused, Err(Fault::Refused(why)) if why == none));
    }
    let mut waiting = Vec::new();
    for _ in 0..2 {
        let of_key = key(world.next());
        let admitted = world.admitted::<op::Quote>(&alice, None, of_key).unwrap();
        let mut context = world.context();
        let quote = cards.quote(&mut context, &admitted, asked()).await.unwrap();
        let quote = quote.quote;
        let shown = quote.content.as_ref().unwrap();
        assert_eq!(shown.act.as_str(), "cash_out");
        let ends = shown.rows.iter().find(|row| row.key.as_str() == "ends");
        let ends = ends.unwrap();
        let end = world.clock.now().unix_millis() + 4_000 * 24 * 3_600_000;
        assert_eq!(ends.r#type.as_str(), "instant");
        let ends = Instant::parse(ends.value.reveal_for(&Shown)).unwrap();
        assert!((end - 60_000..=end).contains(&ends.unix_millis()), "{ends}");
        let of_key = key(world.next());
        let waits = world.submit(&alice, &quote, of_key, true).await.unwrap();
        assert_eq!(waits.state, MovementState::Authorised);
        waiting.push((waits, quote.total.minor_units()));
    }
    let [(given, total), (kept, _)] = waiting.as_slice() else {
        unreachable!("two orders")
    };
    assert_eq!(world.available(alice.wallet).await, 100_000 - 2 * total);
    for (of, result, of_key) in [(given, Captured, 950), (kept, Released, 951)] {
        let what = (result, 30_000, true);
        for _ in 0..2 {
            shop.says(&cards, (Module::Cards, of), what, of_key)
                .await
                .unwrap();
        }
    }
    world.work().await;
    world.work().await;
    assert_eq!(world.state_of(given), "completed");
    assert_eq!(world.state_of(kept), "cancelled");
    assert_eq!(shop.credited(given, "1110"), 30_000);
    assert_eq!(shop.credited(kept, "1110"), 0);
    assert_eq!(world.available(alice.wallet).await, 100_000 - total);
}

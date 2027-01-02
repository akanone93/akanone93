// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Receipts and credit notes that the authority registers (MER-100).

use kit_contract::Base64;
use merchants::{Moved, PaperRule, Stand};
use serde_json::{Value, json};

use crate::help::refund;
use crate::seed::{CASHIER, ME, MERCHANT, PAID, movement, quote};
use crate::stage::receipt;
use crate::world::World;

const PAYER: &str = "pty_01jv000000e00800000000000z";

/// A shop whose place asks for papers in this way.
async fn opened(receipts: PaperRule, credit_notes: PaperRule) -> World {
    let world = crate::stage::stage("shop+funds".to_owned()).await;
    world.asks_for(receipts, credit_notes).await;
    world
}

impl World {
    async fn asks_for(&self, receipts: PaperRule, credit_notes: PaperRule) {
        {
            let mut state = self.outside.state();
            state.values.receipts = receipts;
            state.values.credit_notes = credit_notes;
        }
        let taken = self.module.take_paper_rules(&mut self.context()).await;
        taken.unwrap();
    }

    fn pays(&self) {
        self.paid(1, None, 1000);
        self.named("payment", PAID);
        self.settle();
    }

    async fn paper(&self, who: &str, number: u32) -> Result<Value, String> {
        let request = json!({"movementId": movement(number).to_string()});
        self.customer(who, "GetPaper", request).await
    }

    async fn receipt_shown(&self) -> Value {
        let request = json!({"merchantId": MERCHANT, "paymentId": self.db.ask(
            "SELECT id FROM merchants.payment")});
        let found = self.does(ME, "GetPayment", 1, request).await.unwrap();
        found["payment"]["receiptCode"].clone()
    }

    /// The work of the module, this long after the payment.
    async fn works(&self, seconds: i64) {
        self.later(seconds);
        let mut ctx = self.context();
        self.module.take_paper_rules(&mut ctx).await.unwrap();
        self.module.tend(&mut self.context()).await.unwrap();
    }
}

// Verifies: MER-100 (E, C).
#[tokio::test(flavor = "multi_thread")]
async fn a_receipt_waits_for_the_number_of_the_authority_and_gets_it_once() {
    let world = opened(PaperRule::Before(None), PaperRule::After(24)).await;
    world.pays();
    world.outside.state().silent.insert("register_paper");
    world.works(1).await;
    assert_eq!(world.receipt_shown().await, Value::Null);
    let held = world.paper(PAYER, 1).await.unwrap();
    assert_eq!(
        held,
        json!({"paper": {"state": "MERCHANT_PAPER_STATE_WAITING"}})
    );

    world.outside.state().silent.remove("register_paper");
    world.works(90).await;
    world.works(7200).await;
    assert_eq!(world.asked("register_paper"), 1);
    assert_eq!(world.receipt_shown().await, json!(receipt(1)));
    let given = world.paper(PAYER, 1).await.unwrap();
    let text = |name: &str| {
        let carried = given["paper"][name].as_str().unwrap();
        String::from_utf8(Base64::parse(carried).unwrap().bytes()).unwrap()
    };
    assert_eq!(text("authorityNumber"), format!("RA/{}", receipt(1)));
    assert_eq!(text("signature"), "signed");
    // Nobody but the payer learns of it, not even the shop.
    for other in [ME, CASHIER] {
        assert_eq!(world.paper(other, 1).await, Err("WLT-0004".to_owned()));
    }
    assert_eq!(world.paper(PAYER, 2).await, Err("WLT-0004".to_owned()));
}

// Verifies: MER-100 (E).
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_has_a_paper_that_names_the_registered_receipt() {
    let world = opened(PaperRule::After(24), PaperRule::Before(Some(48))).await;
    world.pays();
    world
        .does(ME, "PrepareRefund", 1, refund(400))
        .await
        .unwrap();
    let moved = Moved::Refund {
        quote: Some(quote()),
        refund: None,
        stand: Stand::Completed,
    };
    let id = movement(9);
    world.outside.state().moved.insert(id.to_string(), moved);
    for _ in 0..2 {
        let done = world.module.movement_ended(&mut world.context(), id).await;
        crate::help::told(done).unwrap();
    }
    let count = "SELECT string_agg(kind || ' ' || state, ',' ORDER BY row_id) FROM merchants.paper";
    assert_eq!(world.db.ask(count), "receipt waiting,credit_note waiting");
    // The receipt goes first; the credit note needs its number.
    world.works(1).await;
    assert_eq!(
        world.db.ask(count),
        "receipt registered,credit_note waiting"
    );
    world.works(2).await;
    assert_eq!(
        world.db.ask(count),
        "receipt registered,credit_note registered"
    );
    let calls = world.outside.state().calls.clone();
    let named = format!("Some(\"RA/{}\")", receipt(1));
    let notes = calls.iter().filter(|call| call.contains("credit_note"));
    assert!(notes.clone().all(|call| call.contains(&named)), "{calls:?}");
    assert_eq!(notes.count(), 1);
    let back = world.paper(PAYER, 9).await.unwrap();
    assert_eq!(back["paper"]["state"], "MERCHANT_PAPER_STATE_REGISTERED");
}

// Verifies: MER-100 (E, C).
#[tokio::test(flavor = "multi_thread")]
async fn after_a_failure_the_period_of_the_pack_lets_the_receipt_go_and_staff_see_a_late_one() {
    let world = opened(PaperRule::Before(Some(1)), PaperRule::Free).await;
    world.pays();
    assert_eq!(world.receipt_shown().await, Value::Null);
    world.outside.state().silent.insert("register_paper");
    world.works(1).await;
    assert_eq!(world.receipt_shown().await, json!(receipt(1)));
    let late =
        "SELECT count(*) FROM merchants.errand WHERE task = 'review' AND name LIKE 'paper_late/%'";
    assert_eq!(world.db.ask(late), "0");
    world.works(4000).await;
    world.works(8000).await;
    assert_eq!(world.db.ask(late), "1");
    let as_module = |statement: &str| world.db.psql("merchants", &[statement]);
    let forged = "UPDATE merchants.paper SET number = 'ZZZZZZZZZZ'";
    assert!(as_module(forged).is_err());
    assert!(as_module("DELETE FROM merchants.paper").is_err());
}

// Verifies: MER-100 (C).
#[tokio::test(flavor = "multi_thread")]
async fn a_rule_that_is_not_known_yet_holds_back_and_none_asks_for_nothing() {
    let world = opened(PaperRule::Free, PaperRule::Free).await;
    let forget = [
        "ALTER TABLE merchants.paper_rule DISABLE TRIGGER USER",
        "DELETE FROM merchants.paper_rule",
        "ALTER TABLE merchants.paper_rule ENABLE TRIGGER USER",
    ];
    world.db.psql("postgres", &forget).unwrap();
    world.pays();
    assert_eq!(world.receipt_shown().await, Value::Null);
    world.works(1).await;
    assert_eq!(world.receipt_shown().await, json!(receipt(1)));
    assert_eq!(world.paper(PAYER, 1).await.unwrap(), json!({}));
    assert_eq!(world.asked("register_paper"), 0);
}

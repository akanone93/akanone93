// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Accounts confirmed as used for fraud, and the register that learns of them.

use kit_contract::{Approval, Caller, Declared, Value, Wire};
use kit_db::{Cause, DbError};
use risk::{RiskApi, op};
use serde_json::json;

use crate::world::{World, admitted};

const TWO: [Approval; 2] = [Approval::FourEyes, Approval::Reason];

fn request<O: Declared>(value: Value) -> O::Request {
    O::Request::accept(value).unwrap()
}

macro_rules! write {
    ($world:expr, $method:ident, $op:ty, $key:expr, $approval:expr, $body:expr) => {{
        let asked = admitted::<$op>(Caller::Staff, $key, $approval);
        let body = request::<$op>($body);
        let mut ctx = $world.context();
        ctx.transaction_boxed(Cause::operation("risk.Test"), |tx| {
            let (world, asked, body) = (&$world, &asked, body.clone());
            Box::pin(async move { Ok::<_, DbError>(world.module.$method(tx, asked, body).await) })
        })
        .await
        .unwrap()
    }};
}

fn block(list: &str, institution: &str) -> Value {
    let until = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis() + 86_400_000;
    let until = kit_money::Instant::from_unix_millis(until).unwrap();
    json!({"list": list, "subjectKind": "RISK_SUBJECT_KIND_ACCOUNT", "account": "xb 00-1a",
        "institution": institution, "reasonCode": "mule", "expiresAt": until.to_string()})
}

impl World {
    /// Accounts are reported within this time.
    fn registers(&self, minutes: Option<u32>) {
        self.around.settings.lock().unwrap().fraud_register_minutes = minutes;
    }

    /// A block that another person has set.
    async fn blocked(&self, key: u32) -> String {
        let body = block("RISK_LIST_BLOCK", "XB01");
        let made = write!(self, put_list_entry, op::PutListEntry, key, &[], body);
        let id = made.unwrap().entry.entry_id.as_str().to_owned();
        self.tamper("UPDATE risk.list_entry SET owner = 'stf_01m8qedc00e008000000000077'");
        id
    }

    async fn confirmed(&self, key: u32, entry: &str) {
        let body = json!({"entryId": entry, "confirm": true, "reasonCode": "seen"});
        let done = write!(
            self,
            confirm_list_entry,
            op::ConfirmListEntry,
            key,
            &[],
            body
        );
        done.unwrap();
    }

    async fn ended(&self, key: u32, entry: &str) {
        let body = json!({"entryId": entry, "reasonCode": "wrong"});
        let done = write!(self, end_list_entry, op::EndListEntry, key, &TWO, body);
        done.unwrap();
    }

    /// One run of the work, with a register that answers or not. What it heard, and whether
    /// staff learned of something late.
    async fn told(&self, up: bool) -> (Vec<String>, usize) {
        self.tamper("UPDATE risk.reported_account SET next_at = transaction_timestamp()");
        self.around.register.lock().unwrap().up = up;
        self.module.keep_up(&mut self.context()).await.unwrap();
        let mut register = self.around.register.lock().unwrap();
        let late = core::mem::take(&mut register.late);
        (core::mem::take(&mut register.heard), late)
    }

    fn standing(&self) -> String {
        let of = "SELECT state || ' ' || (number_sealed IS NOT NULL) FROM risk.reported_account";
        self.db.psql("postgres", &[of]).unwrap().trim().to_owned()
    }
}

// Verifies: RSK-111 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn an_account_is_reported_after_the_second_person_and_until_the_register_has_it() {
    let world = World::new(&[]).await;
    world.registers(Some(90));
    let entry = world.blocked(1).await;
    // One person alone reports nobody.
    assert_eq!(world.told(true).await, (vec![], 0));
    world.confirmed(2, &entry).await;
    let (first, late) = world.told(false).await;
    assert_eq!((first.len(), late), (1, 0));
    assert!(
        first[0].starts_with("enter XB01 XB001A mule cas_"),
        "{first:?}"
    );
    world.tamper("UPDATE risk.reported_account SET due_at = transaction_timestamp()");
    // The same question again, and staff see that the time is over.
    assert_eq!(world.told(true).await, (first, 1));
    assert_eq!(world.standing(), "entered true");
    assert_eq!(world.told(true).await, (vec![], 0));
}

// Verifies: RSK-111 (I, S).
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_report_is_taken_back_and_its_number_goes() {
    let world = World::new(&[]).await;
    world.registers(Some(90));
    let entry = world.blocked(1).await;
    world.confirmed(2, &entry).await;
    // No answer: the register can have it all the same, so the end waits for one.
    world.told(false).await;
    world.ended(3, &entry).await;
    assert_eq!(world.told(true).await.0.len(), 1);
    assert_eq!(
        world.told(false).await,
        (vec!["withdraw XB001A".to_owned()], 0)
    );
    world.tamper("UPDATE risk.reported_account SET withdraw_by = transaction_timestamp()");
    assert_eq!(
        world.told(true).await,
        (vec!["withdraw XB001A".to_owned()], 1)
    );
    assert_eq!(world.standing(), "withdrawn false");
    world.told(true).await;
    world.told(true).await;
    assert_eq!(world.around.register.lock().unwrap().taken_back, 1);
    let kept = "SELECT (entered_at IS NOT NULL AND withdrawn_at IS NOT NULL AND told_at IS NOT NULL
        AND entry_ref = 'R/1')::text FROM risk.reported_account";
    assert_eq!(world.db.psql("postgres", &[kept]).unwrap().trim(), "true");
}

// Verifies: RSK-111 (S).
#[tokio::test(flavor = "multi_thread")]
async fn what_was_never_sent_leaves_no_number() {
    let world = World::new(&[]).await;
    world.registers(Some(90));
    let entry = world.blocked(1).await;
    world.confirmed(2, &entry).await;
    world.ended(3, &entry).await;
    assert_eq!(world.standing(), "dropped false");
    assert_eq!(world.told(true).await, (vec![], 0));
}

// Verifies: RSK-111 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_block_that_runs_out_or_finds_no_second_person_leaves_no_number() {
    let world = World::new(&[]).await;
    world.registers(Some(90));
    let entry = world.blocked(4).await;
    world.confirmed(5, &entry).await;
    world.told(true).await;
    world.tamper(
        "UPDATE risk.list_entry SET starts_at = starts_at - interval '9 days',
            expires_at = transaction_timestamp() - interval '1 second'",
    );
    assert_eq!(world.told(true).await, (vec![], 0));
    assert_eq!(world.standing(), "lapsed false");

    let world = World::new(&[]).await;
    world.registers(Some(90));
    world.blocked(1).await;
    world.tamper("UPDATE risk.list_entry SET confirm_by = transaction_timestamp()");
    assert_eq!(world.told(true).await, (vec![], 0));
    assert_eq!(world.standing(), "dropped false");
}

// Verifies: RSK-111 (S).
#[tokio::test(flavor = "multi_thread")]
async fn only_a_block_of_an_account_is_reported_and_only_where_a_register_is_kept() {
    let world = World::new(&[]).await;
    let refused = |made: String| assert!(made.contains("WLT-1704"), "{made}");
    let body = block("RISK_LIST_BLOCK", "XB01");
    let none = write!(world, put_list_entry, op::PutListEntry, 1, &[], body);
    refused(format!("{none:?}"));
    world.registers(Some(90));
    let long = "X".repeat(36);
    for (key, body) in [
        (2, block("RISK_LIST_WATCH", "XB01")),
        (3, block("RISK_LIST_BLOCK", &long)),
    ] {
        let made = write!(world, put_list_entry, op::PutListEntry, key, &[], body);
        refused(format!("{made:?}"));
    }
    // The role of the module alone skips no person and no step.
    world.blocked(4).await;
    for forged in [
        "UPDATE risk.reported_account SET state = 'due', due_at = now()",
        "UPDATE risk.reported_account SET institution = 'XB02'",
        "DELETE FROM risk.reported_account",
    ] {
        assert!(world.db.psql("risk", &[forged]).is_err(), "{forged}");
    }
    assert_eq!(world.standing(), "proposed true");
}

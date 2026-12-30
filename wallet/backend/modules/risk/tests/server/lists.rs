// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lists with two persons and an end, and what the role of the module cannot do.

use kit_contract::{Approval, Caller, Declared, Value, Wire};
use risk::{RiskApi, RiskListState, RiskOutcome, op};

use crate::world::{OTHER, PARTY, World, admitted, payment, rule};

fn request<O: Declared>(value: Value) -> O::Request {
    O::Request::accept(value).unwrap()
}

macro_rules! write {
    ($world:expr, $method:ident, $op:ty, $asked:expr, $body:expr) => {{
        let (asked, body) = ($asked, request::<$op>($body));
        let mut ctx = $world.context();
        let cause = kit_db::Cause::operation("risk.Test");
        ctx.transaction_boxed(cause, |tx| {
            let (world, asked, body) = (&$world, &asked, body.clone());
            Box::pin(async move {
                Ok::<_, kit_db::DbError>(world.module.$method(tx, asked, body).await)
            })
        })
        .await
        .unwrap()
    }};
}

fn staff<O: Declared>(key: u32, approval: &[Approval]) -> kit_contract::Admitted<O> {
    admitted::<O>(Caller::Staff, key, approval)
}

/// An entry on a party that ends in a day.
fn entry(list: &str, party: &str) -> Value {
    let until = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis() + 86_400_000;
    let until = kit_money::Instant::from_unix_millis(until).unwrap();
    let mut value = serde_json::json!({
        "list": list, "subjectKind": "RISK_SUBJECT_KIND_PARTY", "subject": party,
        "reasonCode": "fraud", "expiresAt": until.to_string()
    });
    if list == "RISK_LIST_ALLOW" {
        value["exempts"] = serde_json::json!(["test"]);
        value["amountMax"] = serde_json::json!({"currencyCode": "XAF", "minorUnits": "1000"});
    }
    value
}

// Verifies: RSK-040, RSK-041, RSK-042.
// Example: RSK-042/a.
#[tokio::test]
async fn one_person_blocks_at_once_and_never_confirms_their_own() {
    let world = World::new(&[]).await;
    let put = staff::<op::PutListEntry>(1, &[]);
    let block = entry("RISK_LIST_BLOCK", OTHER);
    let made = write!(world, put_list_entry, op::PutListEntry, put, block)
        .unwrap()
        .entry;
    assert_eq!(made.state, RiskListState::Provisional);
    // Every payment to the subject is refused.
    assert_eq!(
        world.outcome(2, &payment(1, 9, OTHER)).await,
        RiskOutcome::Refuse
    );

    let body = serde_json::json!(
        {"entryId": made.entry_id.as_str(), "confirm": true, "reasonCode": "seen"});
    let confirm = staff::<op::ConfirmListEntry>(3, &[]);
    let own = write!(
        world,
        confirm_list_entry,
        op::ConfirmListEntry,
        confirm,
        body.clone()
    );
    assert!(format!("{own:?}").contains("1705"), "{own:?}");
    // Ending a block takes two persons.
    let end = staff::<op::EndListEntry>(4, &[]);
    let body = serde_json::json!({"entryId": made.entry_id.as_str(), "reasonCode": "x"});
    let alone = write!(world, end_list_entry, op::EndListEntry, end, body.clone());
    assert!(format!("{alone:?}").contains("WLT-0012"), "{alone:?}");

    // Unconfirmed after its time it has no effect.
    world
        .tamper("UPDATE risk.list_entry SET confirm_by = transaction_timestamp() - interval '1 s'");
    assert_eq!(
        world.outcome(5, &payment(2, 9, OTHER)).await,
        RiskOutcome::Allow
    );
}

// Verifies: RSK-040.
#[tokio::test]
async fn an_entry_without_an_end_or_with_too_far_an_end_is_refused() {
    let world = World::new(&[]).await;
    let mut none = entry("RISK_LIST_BLOCK", OTHER);
    none.as_object_mut().unwrap().remove("expiresAt");
    let mut far = entry("RISK_LIST_BLOCK", OTHER);
    far["expiresAt"] = "2099-01-01T00:00:00.000Z".into();
    let mut open_allow = entry("RISK_LIST_ALLOW", OTHER);
    open_allow["exempts"] = serde_json::json!([]);
    for (key, body) in [(1, none), (2, far), (3, open_allow)] {
        let put = staff::<op::PutListEntry>(key, &[]);
        let end = write!(world, put_list_entry, op::PutListEntry, put, body);
        assert!(format!("{end:?}").contains("WLT-1704"), "{end:?}");
    }
}

// Verifies: RSK-042, RSK-043.
#[tokio::test]
async fn an_allow_entry_acts_only_after_a_second_person() {
    let big = r#"{"field":"amount","operator":"above","value":10}"#;
    let world = World::new(&[rule("big", big, r#""decision":"hold""#, 1)]).await;
    let put = staff::<op::PutListEntry>(1, &[]);
    let allow = entry("RISK_LIST_ALLOW", PARTY);
    let made = write!(world, put_list_entry, op::PutListEntry, put, allow)
        .unwrap()
        .entry;
    assert_eq!(made.state, RiskListState::Proposed);
    assert_eq!(
        world.outcome(2, &payment(1, 100, OTHER)).await,
        RiskOutcome::Hold
    );
    // The one who made it cannot make it active, also not by a plain statement.
    let owner = made.owner.to_string();
    let refused = |statement: &str| {
        let all = [
            "BEGIN",
            crate::world::CAUSE,
            "SET LOCAL ROLE risk_write",
            statement,
            "COMMIT",
        ];
        world.db.psql("risk", &all).unwrap_err()
    };
    refused(&format!(
        "UPDATE risk.list_entry SET state = 'active', confirmed_by = '{owner}'"
    ));
    refused("UPDATE risk.list_entry SET expires_at = expires_at + interval '1 day'");
    refused("DELETE FROM risk.list_entry");
    refused(
        "INSERT INTO risk.list_entry (id, list, subject_kind, subject, state, reason_code, \
         owner, confirmed_by, confirm_by, starts_at, expires_at) VALUES (gen_random_uuid(), \
         'block', 'party', 'p', 'active', 'r', 'a', 'b', now(), now(), now() + interval '1 d')",
    );
    // A stored decision stays as it is.
    refused("UPDATE risk.decision SET decision = 'allow'");
    refused("DELETE FROM risk.decision");
    refused("DELETE FROM risk.signal_entry");

    world.tamper(&format!(
        "UPDATE risk.list_entry \
         SET state = 'active', confirmed_by = 'stf_other' WHERE owner = '{owner}'"
    ));
    assert_eq!(
        world.outcome(3, &payment(2, 100, OTHER)).await,
        RiskOutcome::Allow
    );
    // Above its amount it exempts nothing.
    assert_eq!(
        world.outcome(4, &payment(3, 2_000, OTHER)).await,
        RiskOutcome::Hold
    );
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database refuses an approval by whoever took part in the preparation.

use kit_contract::{Approval, Caller};
use serde_json::json;

use crate::world::{ME, World};

impl World {
    /// The statement as the role of the module; gives what the database answered.
    pub(crate) fn as_module(&self, statement: &str) -> Result<(), String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'agent.Test', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE agents_write";
        let all = ["BEGIN", cause, role, statement, "COMMIT"];
        let done = self.db.psql("postgres", &all);
        done.map(|_| ()).map_err(|refused| format!("{refused:?}"))
    }
}

/// A record that waits for approval, with the parts of its preparation by these persons.
fn waiting(world: &World) {
    world.by_hand(&[
        format!(
            "INSERT INTO agents.agent (party_id, application_id, class_code, state, exclusive, \
             payout_rhythm) VALUES ('{ME}', '{}', 'retail', 'applied', true, 'daily')",
            ME.replace("pty_", "app_")
        ),
        "UPDATE agents.agent SET state = 'checking', suitability_passed = true, \
         contract_version = 'v1', contract_accepted_at = now(), prepared_by = '{signer}'"
            .to_owned(),
        "INSERT INTO agents.visit (agent_row, kind, result, planned_date, staff_id, photographs, \
         located) SELECT row_id, 'approval', 'passed', current_date, 'visitor', '{p}', true \
         FROM agents.agent"
            .to_owned(),
        "INSERT INTO agents.suitability_check (agent_row, check_code, passed, staff_id) \
         SELECT row_id, 'identity', true, 'checker' FROM agents.agent"
            .to_owned(),
    ]);
}

fn approve(who: &str) -> String {
    format!("UPDATE agents.agent SET state = 'approved', contract_approved_by = '{who}'")
}

// Verifies: AGT-003.
#[tokio::test]
async fn the_database_refuses_an_approval_of_the_own_preparation() {
    let world = World::new().await;
    waiting(&world);
    let refused = [
        approve("{signer,b}"),
        approve("{a,signer}"),
        approve("{visitor,b}"),
        approve("{a,visitor}"),
        approve("{checker,b}"),
        approve("{a,checker}"),
        approve("{a,a}"),
        approve("{a}"),
        // Who prepared cannot be taken out of the record first.
        "UPDATE agents.agent SET prepared_by = '{}'".to_owned(),
    ];
    for statement in refused {
        assert!(world.as_module(&statement).is_err(), "{statement}");
    }
    world.as_module(&approve("{a,b}")).unwrap();
    let later = "UPDATE agents.agent SET contract_approved_by = '{c,d}'";
    assert!(world.as_module(later).is_err());
}

// Verifies: AGT-003.
#[tokio::test(flavor = "multi_thread")]
async fn who_signed_the_suitability_record_approves_no_contract() {
    let world = World::new().await;
    world.by_hand(&[
        format!(
            "INSERT INTO agents.agent (party_id, application_id, class_code, state, exclusive, \
             payout_rhythm) VALUES ('{ME}', '{}', 'retail', 'applied', true, 'daily')",
            ME.replace("pty_", "app_")
        ),
        "UPDATE agents.agent SET state = 'checking', contract_version = 'v1', \
         contract_accepted_at = now()"
            .to_owned(),
    ]);
    let two = |name| World::ask(name, Caller::Staff, &[Approval::FourEyes, Approval::Reason]);
    let decide = json!({"agentId": ME, "decision": "AGENT_DECISION_APPROVE",
        "reasonCode": "checked", "checks": [{"checkCode": "identity", "passed": true}]});
    world
        .send(two("DecideApplication"), "DecideApplication", 1, decide)
        .await
        .unwrap();
    let signers = world.db.ask("SELECT prepared_by::text FROM agents.agent");
    assert_eq!(signers.matches("stf_").count(), 2, "{signers}");
    world.by_hand(&[
        "INSERT INTO agents.visit (agent_row, kind, result, planned_date, staff_id, photographs, \
         located) SELECT row_id, 'approval', 'passed', current_date, 'visitor', '{p}', true \
         FROM agents.agent"
            .to_owned(),
    ]);
    let approve = json!({"agentId": ME, "contractVersion": "v1", "reasonCode": "checked"});
    for (key, ask) in [
        (2, two("ApproveContract")),
        (3, two("ApproveContract").another()),
    ] {
        let refused = world
            .send(ask, "ApproveContract", key, approve.clone())
            .await;
        assert_eq!(refused.unwrap_err(), "WLT-0005");
    }
}

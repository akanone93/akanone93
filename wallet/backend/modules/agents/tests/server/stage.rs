// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples.

use agents::Application;
use kit_ids::PartyId;

use crate::seed;
use crate::world::{ME, World};

/// The agent whose suitability record waits for a decision.
const WAITING: &str = "pty_01jv000000e00800000000000q";
/// A customer who is nobody of an outlet.
pub(crate) const CUSTOMER: &str = "pty_01jv000000e00800000000000t";
/// The agent whose contract waits for approval.
const PREPARED: &str = "pty_01jv000000e00800000000000r";

pub(crate) async fn stage(given: String) -> World {
    let world = World::new().await;
    {
        let mut outside = world.outside.state();
        outside.application = Some(Application {
            party: PartyId::parse(ME).unwrap(),
            open_agent_application: true,
        });
        outside.score = 90;
        outside.customer = match given.as_str() {
            "WLT-2058" => None,
            "WLT-2060" => Some(PartyId::parse(ME).unwrap()),
            _ => Some(PartyId::parse(CUSTOMER).unwrap()),
        };
        if given == "WLT-2069" {
            let mut values = seed::values();
            values.cash_step_minor = 3000;
            outside.values = Some(values);
        }
        for number in 1..=2 {
            let balance = if given == "WLT-2056" { 0 } else { 1_000_000 };
            outside
                .balances
                .insert(seed::wallet(number).to_string(), balance);
        }
    }
    match given.as_str() {
        "new" => {}
        "shift" => {
            world.network();
            world.by_hand(&[seed::shift_row(1, ME)]);
        }
        "checking" => world.agent(ME, "checking"),
        _ => {
            world.network();
            match given.as_str() {
                "suspended" => world.by_hand(&[format!(
                    "UPDATE agents.agent SET state = 'suspended' WHERE party_id = '{ME}'"
                )]),
                "WLT-2051" => world.by_hand(&[format!(
                    "UPDATE agents.agent SET suitability_passed = false \
                     WHERE party_id = '{PREPARED}'"
                )]),
                "WLT-2052" => world.by_hand(&[format!(
                    "UPDATE agents.agent SET training_due_at = now() - interval '1 day' \
                     WHERE party_id = '{ME}'"
                )]),
                "WLT-2053" => world
                    .by_hand(&["UPDATE agents.outlet_device SET unbound_at = now()".to_owned()]),
                "WLT-2062" => world.by_hand(&[format!(
                    "INSERT INTO agents.assistant (outlet_id, party_id, rights, \
                     limit_per_service, limit_per_day, currency, working_hours, active) \
                     VALUES ('{}', '{ME}', '{{cash}}', 100, 200, 'ETB', '[]', true)",
                    seed::outlet(2)
                )]),
                "WLT-2058" | "WLT-2060" | "WLT-2069" => {
                    world.by_hand(&[seed::shift_row(1, ME)]);
                }
                "WLT-2059" => world.by_hand(&[
                    seed::shift_row(1, ME),
                    format!(
                        "INSERT INTO agents.stranger_deposit (party_id, allowed) VALUES \
                             ('{CUSTOMER}', false)"
                    ),
                ]),
                "WLT-2063" => world.by_hand(&[seed::shift_row(3, ME)]),
                _ => {}
            }
        }
    }
    world
}

impl World {
    /// The signed-in agent with an open outlet, an assistant and a suspended outlet; another
    /// agent with an outlet; one record that waits for a decision and one for approval.
    pub(crate) fn network(&self) {
        let mut rows = Vec::new();
        for (party, state) in [
            (ME, "active"),
            (seed::OTHER_AGENT, "active"),
            (WAITING, "checking"),
            (PREPARED, "checking"),
        ] {
            rows.extend(seed::agent_rows(party, state));
        }
        rows.push(seed::outlet_row(1, ME));
        rows.push(seed::outlet_row(2, seed::OTHER_AGENT));
        rows.push(seed::outlet_row(3, ME));
        rows.extend(seed::equip_rows(1));
        let outlet = seed::outlet(1);
        rows.extend([
            format!(
                "UPDATE agents.outlet SET state = 'open' WHERE outlet_id = '{outlet}'"
            ),
            format!(
                "UPDATE agents.outlet SET move_address = 'Road 9', move_location = location \
                 WHERE outlet_id = '{outlet}'"
            ),
            format!(
                "INSERT INTO agents.assistant (outlet_id, party_id, rights, limit_per_service, limit_per_day, \
                 currency, working_hours, active) VALUES ('{outlet}', '{}', \
                 '{{cash}}', 100, 200, 'ETB', '[]', true)",
                kit_contract::testing::OTHER_PERSON
            ),
            format!(
                "UPDATE agents.outlet SET state = 'suspended' WHERE outlet_id = '{}'",
                seed::outlet(3)
            ),
            format!(
                "UPDATE agents.outlet SET float_wallet_id = '{}' WHERE outlet_id = '{}'",
                seed::wallet(2),
                seed::outlet(2)
            ),
            format!(
                "UPDATE agents.agent SET suitability_passed = true, contract_version = 'v1', \
                 contract_accepted_at = now() WHERE party_id = '{PREPARED}'"
            ),
            format!(
                "INSERT INTO agents.visit (agent_row, kind, result, planned_date, staff_id, \
                 photographs, located) SELECT row_id, 'approval', 'passed', current_date, \
                 'stf_x', '{{p}}', true FROM agents.agent WHERE party_id = '{PREPARED}'"
            ),
        ]);
        self.by_hand(&rows);
    }
}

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

#[expect(clippy::too_many_lines, reason = "one situation for each sample")]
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
        "serving" => crate::served::serving(&world),
        "cashout" => {
            world.network();
            world.by_hand(&cash_out_rows());
        }
        "handover" | "handed" => {
            world.network();
            world.by_hand(&[seed::shift_row(1, ME)]);
            let customer = if given == "handed" { ME } else { CUSTOMER };
            world.by_hand(&completed_cash_out(customer));
            if given == "handed" {
                let second: Vec<String> = completed_cash_out(customer)
                    .into_iter()
                    .map(|row| {
                        row.replace("0000000000aa", "0000000000ab").replace(
                            "mov_01m8qedc00e008000000000001",
                            "mov_01m8qedc00e008000000000002",
                        )
                    })
                    .collect();
                world.by_hand(&second);
            }
        }
        "disputed" => {
            world.network();
            world.by_hand(&completed_cash_out(CUSTOMER));
            world.by_hand(&[format!(
                "SELECT agents.report_no_cash('mov_01m8qedc00e008000000000001', '{CUSTOMER}', now())"
            )]);
        }
        "asked" | "taken" | "own" => {
            world.network();
            let (outlet, helper) = match given.as_str() {
                "asked" => (2, None),
                "taken" => (2, Some(1)),
                _ => (1, None),
            };
            let rows = crate::rebalance::request_rows(outlet, helper);
            world.by_hand(&rows);
            // A second request of the same kind, for the samples with another one.
            let second: Vec<String> = rows
                .iter()
                .map(|row| {
                    if row.starts_with("UPDATE") {
                        format!("{row} WHERE state = 'open'")
                    } else {
                        row.replacen("000000000001'", "000000000002'", 1)
                    }
                })
                .collect();
            world.by_hand(&second);
        }
        "WLT-2065" => {
            world.network();
            world.by_hand(&["UPDATE agents.outlet_code SET voided_at = now()".to_owned()]);
        }
        "counter" => {
            world.network();
            world.by_hand(&["UPDATE agents.outlet SET services = \
                             '{cash_in,card_handout,balance_print}'"
                .to_owned()]);
        }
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
                "WLT-2057" => world.by_hand(&crate::rebalance::request_rows(2, Some(1))),
                "WLT-2068" => {
                    let mut rows = crate::rebalance::request_rows(1, None);
                    let second = rows[0].replacen("000000000001'", "000000000002'", 1);
                    rows.push(second);
                    world.by_hand(&rows);
                }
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

/// The outlet of the other agent, open for cash-out.
fn cash_out_rows() -> Vec<String> {
    let outlet = seed::outlet(2);
    let mut rows = seed::equip_rows(2);
    rows.retain(|r| !r.contains("float_wallet"));
    rows[0] = rows[0].replace(seed::DEVICE, "dev_01jv000000e00800000000000e");
    rows.push(format!(
        "UPDATE agents.outlet SET state = 'open', services = '{{cash_in,cash_out}}' \
         WHERE outlet_id = '{outlet}'"
    ));
    rows
}

/// A completed cash-out of the first outlet whose cash is awaited.
pub(crate) fn completed_cash_out(customer: &str) -> Vec<String> {
    let service = crate::cash_in::service_row("cash_out").replace(CUSTOMER, customer);
    let quote = crate::cash_in::QUOTE_ROW;
    let movement = "mov_01m8qedc00e008000000000001";
    vec![
        service,
        format!(
            "SELECT agents.movement_ended('{quote}', '{movement}', true, \
             '2026-12-01T09:15:04.120Z', 600)"
        ),
    ]
}

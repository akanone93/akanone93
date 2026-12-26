// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fixed values and rows of the situations.

use agents::{AgentPayoutRhythm, Class, Kind, Values};
use kit_ids::{Instant, WalletId};

use crate::world::World;

pub(crate) const NOW: i64 = 1_796_116_504_120;

pub(crate) fn now() -> Instant {
    Instant::from_unix_millis(NOW).unwrap()
}

pub(crate) fn wallet(number: usize) -> WalletId {
    WalletId::parse(&format!("wal_01m8qedc00e0080000000001{number:02}")).unwrap()
}

/// The other agent of a situation.
pub(crate) const OTHER_AGENT: &str = "pty_01jv000000e00800000000000s";
/// The device of the calls of the tests.
pub(crate) const DEVICE: &str = "dev_01jv000000e00800000000000d";

pub(crate) fn outlet(number: usize) -> String {
    format!("agt_01m8qedc00e0080000000000{number:02}")
}

pub(crate) fn values() -> Values {
    Values {
        classes: vec![Class {
            code: "retail".to_owned(),
            services: vec![
                Kind::CashIn,
                Kind::CashOut,
                Kind::CardHandout,
                Kind::BalancePrint,
                Kind::Registration,
            ],
            checks: vec!["identity".to_owned()],
            deposit_minor: None,
            payout: AgentPayoutRhythm::Daily,
            area: None,
            max_outlets: 3,
            max_assistants: 2,
        }],
        one_institution: true,
        contract_version: "v1".to_owned(),
        pass_mark: 80,
        test_attempts: 3,
        test_wait_seconds: 86_400,
        training_validity_seconds: 31_536_000,
        activation_deadline_seconds: 5_184_000,
        max_distance_metres: 50,
        max_location_age_seconds: 300,
        max_accuracy_metres: 100,
        ussd_cash_services: false,
        pause_max_seconds: 14_400,
        float_history_days: 14,
        float_low_tenths: 5,
        float_low_minimum: 100_000,
        float_rearm_percent: 20,
        currency: "ETB".to_owned(),
        training_reminder_seconds: 2_592_000,
        class_notice_seconds: 604_800,
        narrowings: Vec::new(),
        float_loans: false,
        difference_alert: 500,
        shift_max_seconds: 64_800,
        utc_offset_seconds: 0,
        cash_step_minor: 100,
        payer_id_threshold: 1_000_000,
        cash_out_id_threshold: 1_000_000,
        lookups_per_hour: 60,
        self_dealing_limit: 0,
        handover_timeout_seconds: 600,
        handover_answer_seconds: 86_400,
        rebalance_radius_metres: 3000,
        rebalance_lifetime_seconds: 14_400,
        rebalance_open_max: 2,
        cash_class_thresholds: (1000, 5000),
        finder_max: 50,
        closed_reports: 3,
        visit_interval_seconds: 15_552_000,
        ussd_history: 5,
        supervision: agents::Supervision {
            inactive_days: 30,
            failed_code_percent: 30,
            failed_code_minimum: 5,
            complaints: 3,
            distance_refusals: 3,
            outside_hours: 3,
            round_trips: 2,
        },
    }
}

impl World {
    /// Writes rows as the administrator, with a cause.
    pub(crate) fn by_hand(&self, statements: &[String]) {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'agent.Seed', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let mut all = vec!["BEGIN", cause];
        all.extend(statements.iter().map(String::as_str));
        all.push("COMMIT");
        self.db.psql("postgres", &all).unwrap();
    }

    /// An agent record that was approved and trained, for the given party.
    pub(crate) fn agent(&self, party: &str, state: &str) {
        self.by_hand(&agent_rows(party, state));
    }
}

pub(crate) fn agent_rows(party: &str, state: &str) -> Vec<String> {
    let application = party.replace("pty_", "app_");
    let mut rows = vec![
        format!(
            "INSERT INTO agents.agent (party_id, application_id, class_code, state, exclusive, \
                 payout_rhythm, payout_account_ref) VALUES ('{party}', '{application}', 'retail', 'applied', true, \
                 'daily', 'xac_01m8qedc00e008000000000001')"
        ),
        format!(
            "UPDATE agents.agent SET state = 'checking', suitability_passed = true, \
                 contract_version = 'v1', contract_accepted_at = now(), \
                 contract_approved_by = '{{stf_01m8qedc00e008000000000001,stf_01m8qedc00e008000000000002}}' WHERE party_id = '{party}'"
        ),
    ];
    let path = ["approved", "training", "active", "suspended"];
    for step in path
        .iter()
        .take(path.iter().position(|s| *s == state).map_or(0, |at| at + 1))
    {
        rows.push(format!(
            "UPDATE agents.agent SET state = '{step}', training_passed_at = now(), \
                 training_due_at = now() + interval '1 year' WHERE party_id = '{party}'"
        ));
    }
    rows
}

/// An outlet of the agent in `setup`, at the place of the samples.
pub(crate) fn outlet_row(number: usize, party: &str) -> String {
    let outlet = outlet(number);
    let place = r#"{"latitude":"9.0100","longitude":"38.7600","accuracyMetres":10,
            "measuredAt":"2026-12-01T09:15:04.120Z"}"#;
    format!(
        "INSERT INTO agents.outlet (outlet_id, agent_row, agent_id, number, public_name, \
             address_text, location, services, hours, accessible, languages, state) \
             SELECT '{outlet}', row_id, party_id, agents.next_number(), 'sample text', \
             'sample text', '{place}', '{{cash_in}}', '[]', true, '{{en}}', 'setup' \
             FROM agents.agent WHERE party_id = '{party}'"
    )
}

/// A bound device, a sticker, a passed visit and the float wallet of this number.
pub(crate) fn equip_rows(number: usize) -> Vec<String> {
    let (outlet, float) = (outlet(number), wallet(number));
    vec![
        format!(
            "INSERT INTO agents.outlet_device (device_id, outlet_id, bound_by) \
                 VALUES ('{DEVICE}', '{outlet}', 'seed')"
        ),
        format!(
            "INSERT INTO agents.outlet_code (code_id, outlet_id) \
                 VALUES ('qrc_01m8qedc00e0080000000000{number:02}', '{outlet}')"
        ),
        format!(
            "INSERT INTO agents.visit (agent_row, outlet_id, kind, result, planned_date, \
                 staff_id, photographs, located) SELECT agent_row, outlet_id, 'approval', \
                 'passed', current_date, 'stf_x', '{{p}}', true FROM agents.outlet \
                 WHERE outlet_id = '{outlet}'"
        ),
        format!(
            "UPDATE agents.outlet SET float_wallet_id = '{float}' WHERE outlet_id = '{outlet}'"
        ),
    ]
}

/// An open shift of the party at this outlet, with the ID of the samples.
pub(crate) fn shift_row(number: usize, party: &str) -> String {
    let outlet = outlet(number);
    format!(
        "INSERT INTO agents.shift (shift_id, outlet_id, party_id, device_id, opened_at, \
             business_date, currency, opening_minor) \
             VALUES ('00000000-0000-4000-8000-000000000001', '{outlet}', '{party}', '{DEVICE}', \
             '2026-12-01T09:15:04.120Z', '2026-12-01', 'ETB', 2000)"
    )
}

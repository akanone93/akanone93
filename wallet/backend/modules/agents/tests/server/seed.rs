// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fixed values and rows of the situations.

use agents::{Class, Kind, Values};
use kit_ids::{Instant, WalletId};

use crate::world::World;

pub(crate) const NOW: i64 = 1_796_116_504_120;

pub(crate) fn now() -> Instant {
    Instant::from_unix_millis(NOW).unwrap()
}

pub(crate) fn wallet(number: usize) -> WalletId {
    WalletId::parse(&format!("wal_01m8qedc00e0080000000001{number:02}")).unwrap()
}

pub(crate) fn values() -> Values {
    Values {
        classes: vec![Class {
            code: "retail".to_owned(),
            services: vec![Kind::CashIn, Kind::CashOut],
            checks: vec!["identity".to_owned()],
            deposit_minor: None,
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
        let application = party.replace("pty_", "app_");
        self.by_hand(&[
            format!(
                "INSERT INTO agents.agent (party_id, application_id, class_code, state, exclusive, \
                 payout_account_ref) VALUES ('{party}', '{application}', 'retail', 'applied', true, \
                 'xac_01m8qedc00e008000000000001')"
            ),
            format!(
                "UPDATE agents.agent SET state = 'checking', suitability_passed = true, \
                 contract_version = 'v1', contract_accepted_at = now(), \
                 contract_approved_by = '{{a,b}}' WHERE party_id = '{party}'"
            ),
        ]);
        let path = ["approved", "training", "active", "suspended"];
        for step in path
            .iter()
            .take(path.iter().position(|s| *s == state).map_or(0, |at| at + 1))
        {
            self.by_hand(&[format!(
                "UPDATE agents.agent SET state = '{step}', training_passed_at = now(), \
                 training_due_at = now() + interval '1 year' WHERE party_id = '{party}'"
            )]);
        }
    }
}

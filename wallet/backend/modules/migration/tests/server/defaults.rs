// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of the institution as the tests have them.

use std::sync::atomic::{AtomicU32, Ordering};

use aws_lc_rs::agreement::{PrivateKey, X25519};
use kit_ids::CellId;
use kit_money::Instant;
use migration::Settings;

/// The private key that only the institution holds.
pub(crate) const INSTITUTION_KEY: [u8; 32] = [9; 32];

pub(crate) fn public_key(private: &[u8; 32]) -> [u8; 32] {
    let key = PrivateKey::from_private_key(&X25519, private).unwrap();
    key.compute_public_key()
        .unwrap()
        .as_ref()
        .try_into()
        .unwrap()
}

pub(crate) struct Defaults {
    pub(crate) retention: AtomicU32,
    pub(crate) end: std::sync::Mutex<Option<Instant>>,
    pub(crate) busy: std::sync::atomic::AtomicBool,
    pub(crate) institution: std::sync::Mutex<Option<CellId>>,
    /// The roles of every member of staff; all of the checklist unless a test says other.
    pub(crate) roles: std::sync::Mutex<Vec<String>>,
    /// The key of the institution for an export.
    pub(crate) recipient: std::sync::Mutex<Option<[u8; 32]>>,
}

pub(crate) const HOME: &str = "cel_01jv000000e00800000000000c";
pub(crate) const ROLES: [&str; 14] = [
    "compliance_officer",
    "finance_controller",
    "finance_operator",
    "product_manager",
    "aml_officer",
    "fraud_analyst",
    "institution_admin",
    "auditor",
    "engineer",
    "support_lead",
    "merchant_manager",
    "card_operator",
    "agent_manager",
    "marketing",
];

impl Settings for Defaults {
    fn old_code_lifetime_days(&self) -> u32 {
        730
    }
    fn file_retention_days(&self) -> u32 {
        self.retention.load(Ordering::SeqCst)
    }
    fn max_file_bytes(&self) -> u64 {
        1_000_000
    }
    fn batch(&self) -> u32 {
        2
    }
    fn batch_attempts(&self) -> u32 {
        3
    }
    fn batches_per_pass(&self) -> u32 {
        1_000
    }
    fn room(&self) -> bool {
        !self.busy.load(Ordering::SeqCst)
    }
    fn way_back_days(&self) -> u32 {
        14
    }
    fn end_notice_days(&self) -> u32 {
        60
    }
    fn old_app_end(&self) -> Option<Instant> {
        *self.end.lock().unwrap()
    }
    fn history_months(&self) -> u32 {
        13
    }
    fn export_recipient(&self) -> Option<[u8; 32]> {
        *self.recipient.lock().unwrap()
    }
    fn institution(&self) -> Option<CellId> {
        *self.institution.lock().unwrap()
    }
    fn roles(&self, _: &str) -> Vec<String> {
        self.roles.lock().unwrap().clone()
    }
}

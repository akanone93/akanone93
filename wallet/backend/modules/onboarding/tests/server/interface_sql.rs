// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The statements with which the situations of the samples are written.

use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_contract::Value;
use kit_contract::testing::STAFF;
use kit_ids::{ApplicationId, CaseId};

use crate::world::{DEVICE, hex_of};

pub(crate) const DAY: i64 = 86_400_000;

/// The keyed hash as the module makes it, with the key of the test.
pub(crate) fn hash(label: &str, value: &[u8]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, &[1; 32]);
    let mut context = hmac::Context::with_key(&key);
    for part in [label.as_bytes(), value] {
        context.update(&u64::try_from(part.len()).unwrap().to_be_bytes());
        context.update(part);
    }
    hex_of(context.sign().as_ref())
}

/// A value sealed as the module seals it.
pub(crate) fn seal(bound: &str, plain: &[u8]) -> Vec<u8> {
    let key = RandomizedNonceKey::new(&AES_256_GCM, &[2; 32]).unwrap();
    let mut sealed = plain.to_vec();
    let nonce = key
        .seal_in_place_append_tag(Aad::from(bound.as_bytes()), &mut sealed)
        .unwrap();
    [nonce.as_ref().as_slice(), &sealed].concat()
}

/// The statements of one situation.
pub(crate) struct Rows {
    pub(crate) sql: String,
    pub(crate) at: i64,
}

impl Rows {
    pub(crate) fn add(&mut self, statement: &str) {
        self.sql.push_str(statement);
    }

    pub(crate) fn time(&self, after: i64) -> String {
        format!("to_timestamp({}::numeric / 1000)", self.at + after)
    }

    pub(crate) fn journey(&mut self, code: &str, kind: &str, level: &str, steps: &[&str]) {
        let steps: Vec<Value> = steps
            .iter()
            .map(|s| serde_json::json!({"code": s, "optional": *s == "language"}))
            .collect();
        let steps = Value::from(steps);
        self.add(&format!(
            "INSERT INTO onboarding.journey (cause_id, code, version, country, kind, target_level,
                 steps, effective_from, created_by)
             VALUES (gen_random_uuid(), '{code}', 1, 'ET', '{kind}', '{level}', '{steps}',
                 '2026-12-01', '{STAFF}');"
        ));
    }

    pub(crate) fn application(
        &mut self,
        id: &str,
        kind: &str,
        state: &str,
        more: &[(&str, String)],
    ) {
        let id = hex_of(&ApplicationId::parse(id).unwrap().to_bytes());
        let (journey, level) = match kind {
            "upgrade" => ("upgrade", "level2"),
            "link_customer" => ("link", "level2"),
            _ => ("basic", "level1"),
        };
        let mut columns = vec![
            ("cause_id", "gen_random_uuid()".to_owned()),
            ("id", format!("'{id}'")),
            ("kind", format!("'{kind}'")),
            ("state", format!("'{state}'")),
            ("country", "'ET'".to_owned()),
            ("target_level", format!("'{level}'")),
            ("journey_code", format!("'{journey}'")),
            ("journey_version", "1".to_owned()),
            ("channel", "'app'".to_owned()),
            ("phone_masked", "'+251 91* *** *34'".to_owned()),
            ("device", format!("'{DEVICE}'")),
            ("created_at", self.time(0)),
            ("updated_at", self.time(0)),
            ("expires_at", self.time(30 * DAY)),
            ("version", "2".to_owned()),
        ];
        for (name, value) in more {
            columns.retain(|column| column.0 != *name);
            columns.push((name, value.clone()));
        }
        let names: Vec<&str> = columns.iter().map(|c| c.0).collect();
        let values: Vec<String> = columns.into_iter().map(|c| c.1).collect();
        self.add(&format!(
            "INSERT INTO onboarding.application ({}) VALUES ({});",
            names.join(", "),
            values.join(", ")
        ));
    }

    pub(crate) fn steps(&mut self, id: &str, done: &[&str], open: &[&str]) {
        let id = hex_of(&ApplicationId::parse(id).unwrap().to_bytes());
        let done = done.iter().map(|c| (c, "done", self.time(0)));
        let open = open.iter().map(|c| (c, "open", "NULL".to_owned()));
        let all: Vec<_> = done.chain(open).collect();
        for (code, status, at) in all {
            self.add(&format!(
                "INSERT INTO onboarding.step (cause_id, application_id, code, status, done_at)
                 VALUES (gen_random_uuid(), '{id}', '{code}', '{status}', {at});"
            ));
        }
    }

    pub(crate) fn attempt(&mut self, key: &str, kind: &str, count: u32) {
        self.add(&format!(
            "INSERT INTO onboarding.attempt (cause_id, key, day, kind, count)
             VALUES (gen_random_uuid(), '\\x{key}', '2026-12-01', '{kind}', {count});"
        ));
    }

    pub(crate) fn closure(&mut self, id: &str, party: &str, state: &str) {
        let id = hex_of(&CaseId::parse(id).unwrap().to_bytes());
        let (version, finished) = match state {
            "cancelled" => (2, true),
            _ => (1, false),
        };
        let (created, effective) = (self.time(0), self.time(14 * DAY));
        self.add(&format!(
            "INSERT INTO onboarding.closure (cause_id, id, party_id, initiator, reason_class,
                 state, requested_by, notice_ms, effective_at, created_at, version, finished)
             VALUES (gen_random_uuid(), '{id}', '{party}', 'customer', 'moved', '{state}',
                 '{party}', {notice}, {effective}, {created}, {version}, {finished});",
            notice = 14 * DAY
        ));
    }
}

// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rows written with the rights of the module, where no operation writes them.

use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_contract::testing::PERSON;

use crate::world::*;

impl World {
    /// A bank account of the samples, linked for the person. No operation links one (the
    /// approval cannot be compared with the request), so it is written as the module's role.
    pub(crate) fn bank(&self, which: u8) {
        let number = if which == 1 { NUMBER } else { SECOND_NUMBER };
        let id = if which == 1 { BANK } else { SECOND_BANK };
        let reference = hex(&keyed("core_ref", &format!("core-{which}")));
        let core = sealed(&format!("ref:{id}"), &format!("core-{which}"));
        let numbered = sealed(&format!("number:{id}"), number);
        let row = format!("00000000-0000-4000-8000-0000000000{which:02}");
        let written = self.as_role(&format!(
            "INSERT INTO accounts.link (row_id, party_id, id, kind, ref, ref_sealed, held_as, \
             currency, number_sealed, position, complete_to) VALUES ('{row}', '{PERSON}', \
             '{id}', 'bank_account', '{reference}', '\\x{core}', 'owner', 'XAF', \
             '\\x{numbered}', (SELECT count(*) FROM accounts.link WHERE party_id = '{PERSON}'), \
             'epoch')"
        ));
        written.unwrap();
    }

    /// One statement with the rights of the module, in a transaction with a cause.
    pub(crate) fn as_role(&self, statement: &str) -> Result<String, String> {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'account.Test', \
            '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE accounts_write";
        self.db
            .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"])
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The keyed hash of the module, with the key of the test.
fn keyed(label: &str, value: &str) -> Vec<u8> {
    let mut context = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, &[1; 32]));
    for part in [label.as_bytes(), value.as_bytes()] {
        context.update(&u64::try_from(part.len()).unwrap().to_be_bytes());
        context.update(part);
    }
    context.sign().as_ref().to_vec()
}

/// A text sealed as the module seals, with the key of the test.
fn sealed(place: &str, text: &str) -> String {
    let key = RandomizedNonceKey::new(&AES_256_GCM, &[2; 32]).unwrap();
    let mut body = text.as_bytes().to_vec();
    let nonce = key
        .seal_in_place_append_tag(Aad::from(place.as_bytes()), &mut body)
        .unwrap();
    hex(nonce.as_ref()) + &hex(&body)
}

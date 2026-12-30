// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Samples of the list that a key ceremony makes.

use proofs::{Hash, StaffKey, StaffKeys};

use super::samples::Visitor;
use super::{OTHER_P256, P256, TestKey, unhex, w};

pub const LIST_ID: &str = "skl_01jv0000000000000000000000";

pub fn staff_key(last: char, credential: &[u8], key: &TestKey) -> StaffKey {
    StaffKey::new(
        w(&format!("stf_01jv000000000000000000000{last}")),
        credential,
        &unhex(key.public),
        (w("2026-12-22"), w("2027-12-22")),
    )
    .unwrap()
}

/// The first list of a cell.
pub fn staff_keys() -> StaffKeys {
    StaffKeys {
        n: 1,
        before: None,
        keys: vec![
            staff_key('0', b"credential 0", &P256),
            staff_key('1', b"credential 1", &OTHER_P256),
        ],
    }
}

/// The list after a list with this payload.
pub fn next_keys(before: Hash) -> StaffKeys {
    StaffKeys {
        n: 2,
        before: Some(before),
        ..staff_keys()
    }
}

pub fn every_list(visitor: &mut impl Visitor) {
    visitor.visit("first list of staff keys", LIST_ID, staff_keys());
    let next = next_keys(Hash::of(b"the first list"));
    visitor.visit("next list of staff keys", LIST_ID, next);
}

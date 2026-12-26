// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The own table of the rights of staff, written as the role of a module: nothing comes back,
//! grows, goes back or is removed (STF-020, STF-021).

use kit_testdb::TestDb;

use crate::attack::Cell;

const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'message.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const ID: &str = "00000000-0000-7000-8000-000000000001";

fn as_module(db: &TestDb, statement: &str) -> Result<String, String> {
    db.psql(
        "postgres",
        &[
            "BEGIN",
            CAUSE,
            "SET ROLE permits_write",
            statement,
            "COMMIT",
        ],
    )
}

// Verifies: STF-020, STF-021.
#[tokio::test]
async fn the_own_table_of_rights_only_narrows() {
    let cell = Cell::new("staffed").await;
    let db = &cell.db;
    let right = format!(
        "INSERT INTO permits.kit_staff_right (assignment, person, rights, from_day, until_day, \
         scoped, ended) VALUES ('{ID}', '{ID}', '{{a.b}}', '2026-01-01', '2026-02-01', false, \
         true)"
    );
    as_module(db, &right).unwrap();
    let state = "INSERT INTO permits.kit_staff_state (one, version, ceremony_n, as_of_ms) \
                 VALUES (true, 5, 1, 1)";
    as_module(db, state).unwrap();
    for refused in [
        "UPDATE permits.kit_staff_right SET ended = false",
        "UPDATE permits.kit_staff_right SET rights = '{a.b,c.d}'",
        "UPDATE permits.kit_staff_right SET until_day = '2027-01-01'",
        "DELETE FROM permits.kit_staff_right",
        "UPDATE permits.kit_staff_state SET version = 4",
        "UPDATE permits.kit_staff_state SET ceremony_n = 0",
        "DELETE FROM permits.kit_staff_state",
    ] {
        assert!(as_module(db, refused).is_err(), "{refused}");
    }
}

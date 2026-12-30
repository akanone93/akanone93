// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The watch's books of the same history, as the watch would have written them, and staff keys.

use wallet_recovery::Fault;
use wallet_recovery::ports::Staff;

use crate::cell::{A, B, HOUSE, PAYEE, PAYER, movement_id};
use crate::support::{BOOKS, database, uuid};

/// A movement as the watch has judged it: number, from, to, amount, verdict.
pub(crate) type Judged = (u32, u32, u32, u64, &'static str);

const GRANT: &str = "GRANT USAGE ON SCHEMA watch TO wallet_recovery; \
                     GRANT SELECT ON ALL TABLES IN SCHEMA watch TO wallet_recovery";

/// The database of the watch with these movements; returns its name.
pub(crate) async fn books(judged: &[Judged]) -> String {
    let mut sql = format!(
        "INSERT INTO watch.account VALUES ('{}', '{PAYER}', 'ETB'), ('{}', '{PAYEE}', 'ETB'), \
         ('{}', NULL, 'ETB'), ('{}', '{PAYEE}', 'ETB');",
        uuid(A),
        uuid(B),
        uuid(HOUSE),
        uuid(4)
    );
    for (n, from, to, amount, verdict) in judged {
        let (movement, journal) = (movement_id(*n), uuid(200_000 + n));
        let (from, to) = (uuid(*from), uuid(*to));
        sql += &format!(
            "INSERT INTO watch.movement (id, type, party, source, destination, destination_party, \
             currency, amount, total, created_ms, verdict) VALUES ('{movement}', 'p2p_transfer', \
             '{PAYER}', '{from}', '{to}', '', 'ETB', {amount}, {amount}, {n}, '{verdict}');\
             INSERT INTO watch.journal VALUES ('{journal}', '{movement}', NULL);\
             INSERT INTO watch.line VALUES ('{journal}', 1, '{from}', 'debit', {amount}, 'ETB', NULL), \
             ('{journal}', 2, '{to}', 'credit', {amount}, 'ETB', NULL);"
        );
    }
    let mut scripts = BOOKS.to_vec();
    scripts.extend([sql.as_str(), GRANT]);
    database(&scripts).await
}

/// A signature is the name and the content.
pub(crate) struct Keys;

pub(crate) fn signature(who: &str, content: &[u8]) -> Vec<u8> {
    [who.as_bytes(), content].concat()
}

impl Staff for Keys {
    fn signed(&self, staff: &str, content: &[u8], given: &[u8]) -> Result<bool, Fault> {
        Ok(given == signature(staff, content))
    }
}

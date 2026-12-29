// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What must hold in the database after every case.

use crate::world::World;

/// Completed movements whose booking the provider has not answered under their own ID.
const UNPROVIDED: &str = "movement.movement AS m WHERE m.state = 'completed' \
    AND m.movement_type <> 'bulk_payment' AND NOT EXISTS (SELECT FROM wallet.kit_requests AS r WHERE r.key = m.id AND r.principal = 'movement' \
    AND r.op = 'wallet.Post')";

impl World {
    /// What must hold after every case: the ledger sums to zero, no hold stays, and every
    /// movement, its journal, limits and event fit together (MOV-015).
    pub(crate) fn consistent(&self) {
        let checks = [
            "SELECT coalesce(sum(CASE WHEN side = 'debit' THEN amount ELSE -amount END), 0) \
             FROM ledger.line",
            "SELECT count(*) FROM ledger.hold WHERE amount <> captured + released",
            "SELECT count(*) FROM movement.movement AS m WHERE (m.state = 'completed') <> \
             ((SELECT count(*) FROM ledger.journal AS j WHERE j.movement_id = m.id) = 1) \
             AND m.movement_type <> 'bulk_payment'",
            "SELECT count(*) FROM movement.movement AS m WHERE (m.state = 'completed') <> \
             EXISTS (SELECT FROM pricing.reservations AS r WHERE r.movement_id = m.id \
             AND r.state = 'confirmed') AND m.movement_type <> 'bulk_payment'",
            "SELECT count(*) FROM pricing.reservations WHERE state = 'reserved'",
            // One event for every end, and one for every wait for a second person.
            "SELECT (SELECT count(*) FROM movement.kit_outbox WHERE subject::text NOT LIKE 'mnd%') \
             - (SELECT count(*) FROM \
             movement.movement WHERE state IN ('completed', 'refused', 'cancelled', 'expired') \
             AND movement_type <> 'bulk_payment') \
             - (SELECT count(*) FROM movement.transition WHERE to_state = 'awaiting_approval')",
            "SELECT (SELECT count(*) - count(DISTINCT subject) FROM movement.kit_outbox \
             WHERE subject::text NOT LIKE 'mnd%') \
             - (SELECT count(*) FROM movement.transition WHERE from_state = 'awaiting_approval')",
            // A container pays nobody itself: its items do, each taken one once (MOV-081).
            "SELECT count(*) FROM ledger.journal AS j JOIN movement.movement AS m \
             ON m.id = j.movement_id WHERE m.movement_type = 'bulk_payment'",
            "SELECT count(*) FROM movement.container_item AS i LEFT JOIN movement.item_run AS r \
             ON r.container_id = i.container_id AND r.n = i.n \
             WHERE (i.state = 'taken') <> (r.movement_id IS NOT NULL) AND EXISTS (SELECT FROM \
             movement.container_order AS o WHERE o.container_id = i.container_id)",
        ];
        assert_eq!(self.count(UNPROVIDED), "0", "a booking past the provider");
        for check in checks {
            assert_eq!(self.db.ask(check).trim(), "0", "{check}");
        }
    }

    pub(crate) fn count(&self, what: &str) -> String {
        self.db
            .ask(&format!("SELECT count(*) FROM {what}"))
            .trim()
            .to_owned()
    }
}

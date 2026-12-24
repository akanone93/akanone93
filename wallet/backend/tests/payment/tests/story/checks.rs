// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What must hold after every fault: no money made or lost, each payment booked once or not at
//! all, nothing left over, and the movements agree with the ledger.

use crate::customer::Customer;
use crate::world::World;

/// Questions whose answer is zero in a sound database.
const BROKEN: [(&str, &str); 9] = [
    (
        "the ledger does not add to zero in a currency",
        "SELECT count(*) FROM (SELECT currency FROM ledger.line GROUP BY currency \
         HAVING sum(CASE side WHEN 'debit' THEN amount ELSE -amount END) <> 0) AS x",
    ),
    (
        "a balance differs from the sum of its entries",
        "SELECT count(*) FROM ledger.balance AS b LEFT JOIN (SELECT account_id, \
         coalesce(sum(amount) FILTER (WHERE side = 'debit'), 0) AS debit, \
         coalesce(sum(amount) FILTER (WHERE side = 'credit'), 0) AS credit \
         FROM ledger.line GROUP BY account_id) AS l USING (account_id) \
         WHERE b.booked_debit <> coalesce(l.debit, 0) OR b.booked_credit <> coalesce(l.credit, 0)",
    ),
    (
        "a movement is booked twice",
        "SELECT count(*) FROM (SELECT movement_id FROM ledger.journal GROUP BY movement_id \
         HAVING count(*) > 1) AS x",
    ),
    (
        "the state of a movement does not agree with the ledger",
        "SELECT count(*) FROM movement.movement AS m WHERE (m.state = 'completed') <> \
         EXISTS (SELECT 1 FROM ledger.journal AS j WHERE j.movement_id = m.id)",
    ),
    (
        "a journal books another total than the movement says",
        "SELECT count(*) FROM movement.movement AS m WHERE m.state = 'completed' AND m.total <> \
         (SELECT coalesce(sum(l.amount), 0) FROM ledger.journal AS j JOIN ledger.line AS l \
         ON l.journal_id = j.id AND l.business_date = j.business_date \
         WHERE j.movement_id = m.id AND l.side = 'debit')",
    ),
    (
        "a movement is left open",
        "SELECT count(*) FROM movement.movement WHERE state NOT IN ('completed', 'refused')",
    ),
    (
        "a hold is left over",
        "SELECT (SELECT count(*) FROM ledger.hold WHERE state = 'active') \
         + (SELECT count(*) FROM ledger.balance WHERE held <> 0)",
    ),
    (
        "a reservation of a limit is left over",
        "SELECT count(*) FROM pricing.reservations WHERE state = 'reserved'",
    ),
    (
        "a limit counter differs from what was sent",
        "SELECT count(*) FROM pricing.counters AS c WHERE c.measure = 'amount' AND c.used <> \
         (SELECT coalesce(sum(m.amount), 0) FROM movement.movement AS m \
         WHERE m.state = 'completed' AND m.party = c.scope_value)",
    ),
];

impl World {
    /// Checks the whole database, and that each of these customers has exactly what was given
    /// to them, less what they paid, plus what they received.
    pub(crate) async fn assert_consistent(&self, customers: &[(&Customer, i64)]) {
        for (what, question) in BROKEN {
            assert_eq!(self.db.ask(question), "0", "{what}");
        }
        for (customer, given) in customers {
            let moved = self.db.ask(&format!(
                "SELECT coalesce(sum(received) FILTER (WHERE destination_party = '{0}'), 0) \
                 - coalesce(sum(total) FILTER (WHERE party = '{0}'), 0) \
                 FROM movement.movement WHERE state = 'completed'",
                customer.party
            ));
            let moved: i64 = moved.parse().unwrap();
            assert_eq!(customer.available(self).await, given + moved);
        }
    }
}

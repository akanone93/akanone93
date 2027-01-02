-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.id, c.receiving, c.actor, c.agent, c.outlet_id, c.outlet_number, c.outlet_name
FROM movement.movement AS m JOIN movement.counter AS c ON c.quote_id = m.quote_id
WHERE m.id = ANY ($1)
LIMIT 2 * cardinality($1)

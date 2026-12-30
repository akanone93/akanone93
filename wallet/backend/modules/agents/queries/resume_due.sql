-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE agents.outlet AS o SET state = 'open', state_until = NULL, reason_code = NULL
FROM (SELECT p.outlet_id, p.state FROM agents.outlet AS p
    WHERE p.state IN ('paused', 'closed_temporarily') AND p.state_until <= transaction_timestamp()
    ORDER BY p.state_until LIMIT $1) AS old
WHERE o.outlet_id = old.outlet_id RETURNING o.outlet_id, old.state

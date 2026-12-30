-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT s.kind, s.state, s.currency, s.amount_minor, s.movement_id
FROM agents.cash_service AS s JOIN agents.outlet AS o ON o.outlet_id = s.outlet_id
WHERE s.outlet_id = $1 AND s.state <> 'prepared'
    AND (o.agent_id = $2 OR s.actor_id = $2 AND agents.on_duty($1, $2, $3, $4))
ORDER BY s.created_at DESC, s.quote_id
LIMIT $5

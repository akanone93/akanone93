-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT EXISTS (SELECT FROM agents.cash_service AS s
        JOIN agents.outlet AS o ON o.outlet_id = s.outlet_id
        JOIN agents.agent AS a ON a.row_id = o.agent_row
        WHERE s.quote_id = $1 AND s.state = 'prepared' AND o.state = 'open' AND a.state = 'active')
    OR EXISTS (SELECT FROM agents.float_quote AS q
        JOIN agents.outlet AS o ON o.outlet_id = q.outlet_id
        JOIN agents.agent AS a ON a.row_id = o.agent_row
        WHERE q.quote_id = $1 AND o.state NOT IN ('suspended', 'closed') AND a.state = 'active')
LIMIT 1

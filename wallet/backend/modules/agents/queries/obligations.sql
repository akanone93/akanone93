-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT 'contract', NULL::text FROM agents.agent AS a WHERE a.party_id = $1 AND a.state <> 'terminated'
UNION ALL
SELECT 'commission', NULL FROM (SELECT FROM agents.commission AS c WHERE c.receiver_id = $1
    AND c.payout_id IS NULL AND c.state = 'accrued' HAVING sum(c.net_minor) <> 0) AS owed
UNION ALL
SELECT 'commission', NULL FROM agents.commission_payout AS p WHERE p.agent_id = $1 AND p.movement_id IS NULL
UNION ALL
SELECT 'handover', s.movement_id FROM agents.cash_service AS s
WHERE (s.agent_id = $1 OR s.customer_id = $1) AND s.handover IN ('awaiting', 'unconfirmed', 'disputed')
UNION ALL
SELECT 'request', NULL FROM agents.agent AS a
JOIN agents.outlet AS o ON o.agent_row = a.row_id
JOIN agents.rebalance AS r ON r.outlet_id = o.outlet_id OR r.helper_outlet_id = o.outlet_id
WHERE a.party_id = $1 AND r.state IN ('open', 'accepted', 'on_the_way')
UNION ALL
SELECT 'assistant', s.outlet_id FROM agents.assistant AS s WHERE s.party_id = $1 AND s.active
LIMIT 200
